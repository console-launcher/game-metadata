// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Which system a game file belongs to ([`gamemeta_core::system`]) through an opaque [`GmIdentity`] handle. The caller does
//! all I/O, as everywhere else; files beside the game file (a cue sheet's tracks) come through a [`GmOpenFn`].

use std::ffi::{CStr, CString, c_char, c_int, c_void};

use gamemeta_core::system::{self, Identity};
use gamemeta_core::{ByteSource, SliceSource};

use crate::ids::BoundOpener;
use crate::{CallbackSource, GmOpenFn, GmReadFn, GmStatus, fd, guard};

/// The answer of a system identification: opaque, freed with [`gm_identity_free`].
#[derive(Debug)]
pub struct GmIdentity {
    identity: Identity,
    system: Option<CString>,
    reason: CString,
    candidates: CString,
}

impl GmIdentity {
    /// A handle for `identity`.
    pub fn new(identity: Identity) -> Self {
        let text = |s: &str| CString::new(s).unwrap_or_default();
        let candidates: Vec<&str> = identity.candidates.iter().map(|s| s.id()).collect();
        GmIdentity {
            system: identity.system.map(|s| text(s.id())),
            reason: text(identity.reason.as_str()),
            candidates: text(&candidates.join(",")),
            identity,
        }
    }

    /// The identity, for Rust callers of this crate (the JNI binding).
    pub fn identity(&self) -> &Identity {
        &self.identity
    }
}

/// The identity of `source`, the file at `path`: the core of every identify entry point, also used by the JNI binding.
pub fn identify_source<S: ByteSource>(
    mut source: S,
    path: &str,
    opener: &mut dyn gamemeta_core::ids::Opener,
) -> GmIdentity {
    GmIdentity::new(system::identify(&mut source, path, opener))
}

unsafe fn identify_entry(
    path: *const c_char,
    open: Option<GmOpenFn>,
    open_user: *mut c_void,
    out: *mut *mut GmIdentity,
    identify: impl FnOnce(&str, &mut dyn gamemeta_core::ids::Opener) -> Result<GmIdentity, GmStatus>,
) -> GmStatus {
    if out.is_null() {
        return GmStatus::ErrArgument;
    }
    // SAFETY: `out` is non-null and the caller promises it is writable.
    unsafe { *out = std::ptr::null_mut() };
    if path.is_null() {
        return GmStatus::ErrArgument;
    }
    // SAFETY: the caller promises a NUL-terminated string.
    let Ok(path) = unsafe { CStr::from_ptr(path) }.to_str() else { return GmStatus::ErrArgument };
    guard(GmStatus::ErrPanic, || match identify(path, &mut BoundOpener { open, user_data: open_user }) {
        Ok(identity) => {
            // SAFETY: checked non-null above.
            unsafe { *out = Box::into_raw(Box::new(identity)) };
            GmStatus::Ok
        }
        Err(status) => status,
    })
}

/// Identifies the file at `path` (`/` or `\` separators, UTF-8, NUL-terminated: its folders and extension count as well as
/// its bytes), whose contents are the `len` bytes at `data` (pass `len` 0 to go by the path alone). `open` (may be null) opens
/// files beside it, as for `gm_ids_read_bytes`. A file that proves nothing is still answered ([`gm_identity_system`] null);
/// [`GmStatus::Ok`] means `*out` is a handle to free with [`gm_identity_free`].
///
/// Safety: `data` points to `len` readable bytes (may be null when `len` is 0); `path` is a NUL-terminated string; `open`
/// honours the [`GmOpenFn`] contract with `open_user`; `out` is writable.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn gm_identify_bytes(
    data: *const u8,
    len: usize,
    path: *const c_char,
    open: Option<GmOpenFn>,
    open_user: *mut c_void,
    out: *mut *mut GmIdentity,
) -> GmStatus {
    if data.is_null() && len != 0 {
        if !out.is_null() {
            // SAFETY: non-null and writable by contract.
            unsafe { *out = std::ptr::null_mut() };
        }
        return GmStatus::ErrArgument;
    }
    // SAFETY: the caller promises `len` readable bytes at a non-null `data`; an empty slice needs no pointer.
    let bytes = if len == 0 { &[][..] } else { unsafe { std::slice::from_raw_parts(data, len) } };
    // SAFETY: forwarded caller contract.
    unsafe {
        identify_entry(path, open, open_user, out, |path, opener| {
            Ok(identify_source(SliceSource::new(bytes), path, opener))
        })
    }
}

/// Like [`gm_identify_bytes`] for a file of `size` bytes read through `read` (see `gm_read_callback`).
///
/// Safety: as [`gm_identify_bytes`]; `read` honours the [`GmReadFn`] contract.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn gm_identify_callback(
    size: u64,
    read: Option<GmReadFn>,
    user_data: *mut c_void,
    path: *const c_char,
    open: Option<GmOpenFn>,
    open_user: *mut c_void,
    out: *mut *mut GmIdentity,
) -> GmStatus {
    let Some(read) = read else {
        if !out.is_null() {
            // SAFETY: non-null and writable by contract.
            unsafe { *out = std::ptr::null_mut() };
        }
        return GmStatus::ErrArgument;
    };
    // SAFETY: forwarded caller contract.
    unsafe {
        identify_entry(path, open, open_user, out, |path, opener| {
            Ok(identify_source(CallbackSource { size, read, user_data }, path, opener))
        })
    }
}

/// Like [`gm_identify_bytes`] for an open, readable, seekable file descriptor (positioned reads; not moved, not closed).
/// [`GmStatus::ErrUnsupported`] where there are no POSIX descriptors.
///
/// Safety: as [`gm_identify_bytes`]; `fd` stays open for the call.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn gm_identify_fd(
    fd: c_int,
    path: *const c_char,
    open: Option<GmOpenFn>,
    open_user: *mut c_void,
    out: *mut *mut GmIdentity,
) -> GmStatus {
    // SAFETY: forwarded caller contract.
    unsafe {
        identify_entry(path, open, open_user, out, |path, opener| Ok(identify_source(fd::open(fd)?, path, opener)))
    }
}

/// The id of the system (`psx`, `xbox`, `3ds`) as a NUL-terminated string owned by the handle, or null when none was chosen
/// (an ambiguous or unknown file) or the handle is null.
///
/// Safety: `identity` is a live handle or null.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn gm_identity_system(identity: *const GmIdentity) -> *const c_char {
    // SAFETY: accessor contract.
    let Some(identity) = (unsafe { identity.as_ref() }) else { return std::ptr::null() };
    identity.system.as_ref().map_or(std::ptr::null(), |s| s.as_ptr())
}

/// What decided it: `header`, `folder`, `extension_unique`, `ambiguous` or `unknown`; null for a null handle.
///
/// Safety: `identity` is a live handle or null.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn gm_identity_reason(identity: *const GmIdentity) -> *const c_char {
    // SAFETY: accessor contract.
    unsafe { identity.as_ref() }.map_or(std::ptr::null(), |i| i.reason.as_ptr())
}

/// The ids of the systems that share the extension, comma-separated, when the reason is `ambiguous`; an empty string
/// otherwise; null for a null handle.
///
/// Safety: `identity` is a live handle or null.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn gm_identity_candidates(identity: *const GmIdentity) -> *const c_char {
    // SAFETY: accessor contract.
    unsafe { identity.as_ref() }.map_or(std::ptr::null(), |i| i.candidates.as_ptr())
}

/// How sure: 0 none, 1 the extension, 2 a folder name, 3 the file's header. 0 for a null handle.
///
/// Safety: `identity` is a live handle or null.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn gm_identity_confidence(identity: *const GmIdentity) -> u32 {
    // SAFETY: accessor contract.
    unsafe { identity.as_ref() }.map_or(0, |i| i.identity.confidence as u32)
}

/// Frees an identity handle. Null is ignored.
///
/// Safety: `identity` came from an identify entry point and is not used again.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn gm_identity_free(identity: *mut GmIdentity) {
    if !identity.is_null() {
        // SAFETY: the caller hands back a pointer from Box::into_raw, once.
        guard((), || drop(unsafe { Box::from_raw(identity) }));
    }
}
