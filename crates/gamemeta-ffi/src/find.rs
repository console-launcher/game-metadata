// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Finding game folders on a disk ([`gamemeta_core::find`]) through an opaque [`GmFind`] handle. The caller lists the folders, as
//! everywhere else; the library asks for them in batches, so the caller may list many at once.
//!
//! ```text
//! GmFind *f = gm_find_new("/storage/emulated/0\n/storage/1234-5678", NULL, 0, 0);
//! while (!gm_find_done(f)) {
//!     for each line d of gm_find_requests(f):        // one folder path per line; empty when nothing waits
//!         gm_find_feed(f, d, "GBA/\nsave.srm\n...");   // sub-folder names end in '/'; NULL when it cannot be read
//! }
//! for (i = 0; i < gm_find_root_count(f); i++) ...      // gm_find_root_* and gm_find_folder_*
//! gm_find_free(f);
//! ```
//!
//! Paths and names are UTF-8 and may not hold a newline (a host leaves such a name out of a listing).

use std::ffi::{CStr, CString, c_char, c_int};

use gamemeta_core::find::{Hint, Listing, Options, Root, Walk};

use crate::guard;

/// A folder search: opaque, freed with [`gm_find_free`].
#[derive(Debug)]
pub struct GmFind {
    walk: Option<Walk>,
    requests: CString,
    roots: Vec<FoundRoot>,
}

/// A game folder's path and system.
pub type FoundFolder = (CString, Option<CString>);

#[derive(Debug)]
struct FoundRoot {
    path: CString,
    systems: CString,
    folders: Vec<FoundFolder>,
}

fn text(s: &str) -> CString {
    CString::new(s.replace('\0', "")).unwrap_or_default()
}

impl FoundRoot {
    fn new(root: &Root) -> FoundRoot {
        FoundRoot {
            path: text(&root.path),
            systems: text(&root.systems.join(",")),
            folders: root.folders.iter().map(|f| (text(&f.path), f.system.as_deref().map(text))).collect(),
        }
    }
}

/// Hints, one per line: the system key, then its extensions (space-separated), then each folder name, all separated by tabs.
fn parse_hints(hints: &str) -> Vec<Hint> {
    hints
        .lines()
        .filter_map(|line| {
            let mut fields = line.split('\t');
            let system = fields.next().filter(|s| !s.is_empty())?.to_string();
            let extensions = fields.next().unwrap_or("").split_whitespace().map(str::to_string).collect();
            Some(Hint { system, extensions, folders: fields.filter(|f| !f.is_empty()).map(str::to_string).collect() })
        })
        .collect()
}

/// A listing: names separated by newlines, a folder's name ending in `/`.
pub fn parse_listing(listing: &str) -> Listing {
    let mut out = Listing::default();
    for name in listing.split('\n').filter(|n| !n.is_empty()) {
        match name.strip_suffix('/') {
            Some(dir) => out.dirs.push(dir.to_string()),
            None => out.files.push(name.to_string()),
        }
    }
    out
}

impl GmFind {
    /// A search of `volumes` (one path per line) with `hints` (see [`gm_find_new`]); a depth or a folder cap of 0 is the default.
    pub fn new(volumes: &str, hints: &str, max_depth: u32, max_dirs: u32) -> GmFind {
        let mut options = Options { hints: parse_hints(hints), ..Options::default() };
        if max_depth > 0 {
            options.max_depth = max_depth as usize;
        }
        if max_dirs > 0 {
            options.max_dirs = max_dirs as usize;
        }
        let volumes: Vec<&str> = volumes.lines().filter(|v| !v.is_empty()).collect();
        GmFind { walk: Some(Walk::new(&volumes, &options)), requests: CString::default(), roots: Vec::new() }
    }

    /// The folders to list now, one path per line, owned by the handle until the next call.
    pub fn requests(&mut self) -> &CStr {
        let paths = self.walk.as_mut().map(Walk::take_requests).unwrap_or_default();
        self.requests = text(&paths.join("\n"));
        &self.requests
    }

    /// Answers one request; a no-op once the search is finished.
    pub fn feed(&mut self, dir: &str, listing: Option<&str>) {
        if let Some(walk) = &mut self.walk {
            walk.feed(dir, listing.map(parse_listing));
        }
    }

    /// Whether every request was answered (also after the search finished).
    pub fn done(&self) -> bool {
        self.walk.as_ref().is_none_or(Walk::done)
    }

    /// Ends the search; the roots stay readable on the handle. A second call changes nothing.
    pub fn finish(&mut self) {
        if let Some(walk) = self.walk.take() {
            self.roots = walk.finish().iter().map(FoundRoot::new).collect();
        }
    }

    /// The roots, after [`GmFind::finish`].
    pub fn root_count(&self) -> usize {
        self.roots.len()
    }

    /// The root at `index`: its path, its systems joined by commas and its folders (path and system).
    pub fn root(&self, index: usize) -> Option<(&CStr, &CStr, &[FoundFolder])> {
        self.roots.get(index).map(|r| (&*r.path, &*r.systems, &*r.folders))
    }
}

unsafe fn str_arg<'a>(s: *const c_char) -> Option<&'a str> {
    if s.is_null() {
        return None;
    }
    // SAFETY: the caller promises a NUL-terminated string.
    unsafe { CStr::from_ptr(s) }.to_str().ok()
}

/// Starts a search of the mounted volumes in `volumes` (UTF-8 paths, one per line), `hints` (may be null: one system per line,
/// fields separated by tabs: its key, its extensions separated by spaces, then each folder name that stands for it; adds to the
/// built-in systems), at most `max_depth` levels (0 for 6) and `max_dirs` folders (0 for 100000). Nothing is listed until the
/// caller answers [`gm_find_requests`]. Null for a null or non-UTF-8 argument. Free with [`gm_find_free`].
///
/// Safety: `volumes` and `hints` are NUL-terminated strings (`hints` may be null).
#[unsafe(no_mangle)]
pub unsafe extern "C" fn gm_find_new(
    volumes: *const c_char,
    hints: *const c_char,
    max_depth: u32,
    max_dirs: u32,
) -> *mut GmFind {
    guard(std::ptr::null_mut(), || {
        // SAFETY: forwarded caller contract.
        let Some(volumes) = (unsafe { str_arg(volumes) }) else { return std::ptr::null_mut() };
        let hints = if hints.is_null() {
            ""
        } else {
            // SAFETY: forwarded caller contract.
            let Some(hints) = (unsafe { str_arg(hints) }) else { return std::ptr::null_mut() };
            hints
        };
        Box::into_raw(Box::new(GmFind::new(volumes, hints, max_depth, max_dirs)))
    })
}

/// The folders to list now: paths separated by newlines, each handed out once, owned by the handle and valid until the next
/// call on it. An empty string when none are waiting (the search is over when [`gm_find_done`] is also true). Null for a null
/// handle.
///
/// Safety: `find` is a live handle or null.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn gm_find_requests(find: *mut GmFind) -> *const c_char {
    // SAFETY: handle contract.
    let Some(find) = (unsafe { find.as_mut() }) else { return std::ptr::null() };
    guard(std::ptr::null(), || find.requests().as_ptr())
}

/// Answers the request for `dir` (exactly the path [`gm_find_requests`] gave) with its `listing`: names separated by newlines,
/// each sub-folder's name ending in `/`; null when the folder could not be read. A path never asked for, or answered already, is
/// ignored. [`GmStatus::ErrArgument`](crate::GmStatus) for a null handle or path.
///
/// Safety: `find` is a live handle, `dir` and `listing` NUL-terminated strings (`listing` may be null). One thread at a time.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn gm_find_feed(
    find: *mut GmFind,
    dir: *const c_char,
    listing: *const c_char,
) -> crate::GmStatus {
    // SAFETY: handle contract.
    let (Some(find), Some(dir)) = (unsafe { find.as_mut() }, unsafe { str_arg(dir) }) else {
        return crate::GmStatus::ErrArgument;
    };
    // SAFETY: forwarded caller contract.
    let listing = if listing.is_null() {
        None
    } else {
        match unsafe { str_arg(listing) } {
            Some(l) => Some(l),
            None => return crate::GmStatus::ErrArgument,
        }
    };
    guard(crate::GmStatus::ErrPanic, || {
        find.feed(dir, listing);
        crate::GmStatus::Ok
    })
}

/// 1 when every folder asked for has been answered (so no more will be asked once the waiting ones are listed), else 0.
///
/// Safety: `find` is a live handle or null (answers 1).
#[unsafe(no_mangle)]
pub unsafe extern "C" fn gm_find_done(find: *const GmFind) -> c_int {
    // SAFETY: handle contract.
    unsafe { find.as_ref() }.map_or(1, |f| c_int::from(f.done()))
}

/// Ends the search and returns how many roots it found (read them with the `gm_find_root_*` and `gm_find_folder_*` accessors).
/// Folders still unanswered are left out. 0 for a null handle. Safe to call again.
///
/// Safety: `find` is a live handle or null.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn gm_find_finish(find: *mut GmFind) -> usize {
    // SAFETY: handle contract.
    let Some(find) = (unsafe { find.as_mut() }) else { return 0 };
    guard(0, || {
        find.finish();
        find.root_count()
    })
}

/// The root's path, owned by the handle. Null for a bad handle or index, or before [`gm_find_finish`].
///
/// Safety: `find` is a live handle or null.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn gm_find_root_path(find: *const GmFind, root: usize) -> *const c_char {
    // SAFETY: handle contract.
    unsafe { find.as_ref() }.and_then(|f| f.root(root)).map_or(std::ptr::null(), |r| r.0.as_ptr())
}

/// The ids of the systems of the root's folders, separated by commas (an empty string when none is known). Null for a bad
/// handle or index.
///
/// Safety: `find` is a live handle or null.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn gm_find_root_systems(find: *const GmFind, root: usize) -> *const c_char {
    // SAFETY: handle contract.
    unsafe { find.as_ref() }.and_then(|f| f.root(root)).map_or(std::ptr::null(), |r| r.1.as_ptr())
}

/// How many folders the root has (the root itself or its direct children that hold games). 0 for a bad handle or index.
///
/// Safety: `find` is a live handle or null.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn gm_find_folder_count(find: *const GmFind, root: usize) -> usize {
    // SAFETY: handle contract.
    unsafe { find.as_ref() }.and_then(|f| f.root(root)).map_or(0, |r| r.2.len())
}

/// The path of a root's folder, owned by the handle. Null for a bad handle or index.
///
/// Safety: `find` is a live handle or null.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn gm_find_folder_path(find: *const GmFind, root: usize, folder: usize) -> *const c_char {
    // SAFETY: handle contract.
    unsafe { find.as_ref() }
        .and_then(|f| f.root(root))
        .and_then(|r| r.2.get(folder))
        .map_or(std::ptr::null(), |f| f.0.as_ptr())
}

/// The id of the system a root's folder holds, or null when the evidence names no one system (or for a bad handle or index).
///
/// Safety: `find` is a live handle or null.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn gm_find_folder_system(find: *const GmFind, root: usize, folder: usize) -> *const c_char {
    // SAFETY: handle contract.
    unsafe { find.as_ref() }
        .and_then(|f| f.root(root))
        .and_then(|r| r.2.get(folder))
        .and_then(|f| f.1.as_ref())
        .map_or(std::ptr::null(), |s| s.as_ptr())
}

/// Frees a search handle and everything the accessors returned. Null is ignored.
///
/// Safety: `find` came from [`gm_find_new`] and is not used again.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn gm_find_free(find: *mut GmFind) {
    if !find.is_null() {
        // SAFETY: the caller hands back a pointer from Box::into_raw, once.
        guard((), || drop(unsafe { Box::from_raw(find) }));
    }
}
