// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! The system identification entry points of the C ABI, as a C caller would use them.

use std::ffi::{CStr, CString, c_char};
use std::ptr::{null, null_mut};

use gamemeta::*;
use gamemeta_fixtures::ids as fx;

fn text(p: *const c_char) -> Option<String> {
    (!p.is_null()).then(|| unsafe { CStr::from_ptr(p) }.to_str().unwrap().to_owned())
}

fn identify(bytes: &[u8], path: &str) -> (GmStatus, *mut GmIdentity) {
    let path = CString::new(path).unwrap();
    let mut out = null_mut();
    let status = unsafe { gm_identify_bytes(bytes.as_ptr(), bytes.len(), path.as_ptr(), None, null_mut(), &mut out) };
    (status, out)
}

#[test]
fn an_xbox_iso_in_a_psx_folder_is_xbox_by_its_header() {
    let xbe = fx::xbe_titled(0x4D53_0004, 1, "Made Up", 1);
    let (status, id) = identify(&fx::xiso(&[("default.xbe", &xbe)]), "/roms/PSX/game.iso");
    assert_eq!(status, GmStatus::Ok);
    assert_eq!(text(unsafe { gm_identity_system(id) }).as_deref(), Some("xbox"));
    assert_eq!(text(unsafe { gm_identity_reason(id) }).as_deref(), Some("header"));
    assert_eq!(unsafe { gm_identity_confidence(id) }, 3);
    assert_eq!(text(unsafe { gm_identity_candidates(id) }).as_deref(), Some(""));
    unsafe { gm_identity_free(id) };
}

#[test]
fn an_empty_file_in_an_xbox_folder_is_xbox_by_its_folder() {
    let (status, id) = identify(&[], "/roms/XBOX/game.iso");
    assert_eq!(status, GmStatus::Ok);
    assert_eq!(text(unsafe { gm_identity_system(id) }).as_deref(), Some("xbox"));
    assert_eq!(text(unsafe { gm_identity_reason(id) }).as_deref(), Some("folder"));
    assert_eq!(unsafe { gm_identity_confidence(id) }, 2);
    unsafe { gm_identity_free(id) };
}

#[test]
fn an_ambiguous_extension_has_no_system_and_lists_its_candidates() {
    let (_, id) = identify(&[], "game.iso");
    assert_eq!(text(unsafe { gm_identity_system(id) }), None);
    assert_eq!(text(unsafe { gm_identity_reason(id) }).as_deref(), Some("ambiguous"));
    assert_eq!(unsafe { gm_identity_confidence(id) }, 0);
    let candidates = text(unsafe { gm_identity_candidates(id) }).unwrap();
    let list: Vec<&str> = candidates.split(',').collect();
    for want in ["psx", "ps2", "xbox", "gc", "wii", "psp"] {
        assert!(list.contains(&want), "{candidates}");
    }
    unsafe { gm_identity_free(id) };
}

#[test]
fn the_extension_alone_names_a_unique_system() {
    let (_, id) = identify(&[], "game.gba");
    assert_eq!(text(unsafe { gm_identity_system(id) }).as_deref(), Some("gba"));
    assert_eq!(text(unsafe { gm_identity_reason(id) }).as_deref(), Some("extension_unique"));
    assert_eq!(unsafe { gm_identity_confidence(id) }, 1);
    unsafe { gm_identity_free(id) };
}

#[test]
fn a_null_argument_is_refused_and_a_null_handle_reads_as_nothing() {
    let mut out = null_mut();
    let path = CString::new("g.iso").unwrap();
    assert_eq!(
        unsafe { gm_identify_bytes(null(), 4, path.as_ptr(), None, null_mut(), &mut out) },
        GmStatus::ErrArgument
    );
    assert_eq!(unsafe { gm_identify_bytes(null(), 0, null(), None, null_mut(), &mut out) }, GmStatus::ErrArgument);
    assert_eq!(
        unsafe { gm_identify_bytes(null(), 0, path.as_ptr(), None, null_mut(), null_mut()) },
        GmStatus::ErrArgument
    );
    assert!(out.is_null());
    assert!(unsafe { gm_identity_system(null()) }.is_null());
    assert!(unsafe { gm_identity_reason(null()) }.is_null());
    assert_eq!(unsafe { gm_identity_confidence(null()) }, 0);
    unsafe { gm_identity_free(null_mut()) };
}
