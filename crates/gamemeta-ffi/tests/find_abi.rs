// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! The folder search of the C ABI, driven as a C caller would: ask, list, feed, read the roots. The tree is made up.

use std::collections::BTreeMap;
use std::ffi::{CStr, CString, c_char};
use std::ptr::null;

use gamemeta::*;

fn text(p: *const c_char) -> Option<String> {
    (!p.is_null()).then(|| unsafe { CStr::from_ptr(p) }.to_str().unwrap().to_owned())
}

fn c(s: &str) -> CString {
    CString::new(s).unwrap()
}

/// `dir -> listing text`, as a host would build it from a real folder.
fn tree() -> BTreeMap<&'static str, &'static str> {
    BTreeMap::from([
        ("/sd", "Roms/\nAndroid/\nreadme.txt"),
        ("/sd/Roms", "GBA/\nNDS/\nNotes/"),
        ("/sd/Roms/GBA", "a.gba\nb.gba\na.srm"),
        ("/sd/Roms/NDS", "c.nds"),
        ("/sd/Roms/Notes", "readme.txt"),
        ("/sd/Android", "data/"),
        ("/sd/Android/data", "x.gba"),
    ])
}

/// Runs the search over `volumes`, answering each request from `tree`.
fn run(volumes: &str, hints: *const c_char, tree: &BTreeMap<&str, &str>) -> (*mut GmFind, usize, Vec<String>) {
    let volumes = c(volumes);
    let find = unsafe { gm_find_new(volumes.as_ptr(), hints, 0, 0) };
    assert!(!find.is_null());
    let mut asked = Vec::new();
    while unsafe { gm_find_done(find) } == 0 {
        let batch = text(unsafe { gm_find_requests(find) }).unwrap();
        assert!(!batch.is_empty(), "not done, yet nothing to list");
        for dir in batch.lines() {
            asked.push(dir.to_string());
            let listing = tree.get(dir).map(|l| c(l));
            let status =
                unsafe { gm_find_feed(find, c(dir).as_ptr(), listing.as_ref().map_or(null(), |l| l.as_ptr())) };
            assert_eq!(status, GmStatus::Ok);
        }
    }
    let count = unsafe { gm_find_finish(find) };
    (find, count, asked)
}

#[test]
fn a_library_is_found_through_the_c_calls() {
    let (find, count, asked) = run("/sd", null(), &tree());
    assert_eq!(count, 1);
    assert_eq!(text(unsafe { gm_find_root_path(find, 0) }).as_deref(), Some("/sd/Roms"));
    assert_eq!(text(unsafe { gm_find_root_systems(find, 0) }).as_deref(), Some("gba,nds"));
    assert_eq!(unsafe { gm_find_folder_count(find, 0) }, 2);
    assert_eq!(text(unsafe { gm_find_folder_path(find, 0, 0) }).as_deref(), Some("/sd/Roms/GBA"));
    assert_eq!(text(unsafe { gm_find_folder_system(find, 0, 0) }).as_deref(), Some("gba"));
    assert_eq!(text(unsafe { gm_find_folder_path(find, 0, 1) }).as_deref(), Some("/sd/Roms/NDS"));
    assert!(!asked.iter().any(|d| d.contains("Android")), "{asked:?}");
    // out of range answers are null or zero, never a crash
    assert!(unsafe { gm_find_root_path(find, 1) }.is_null());
    assert!(unsafe { gm_find_folder_path(find, 0, 2) }.is_null());
    assert_eq!(unsafe { gm_find_folder_count(find, 5) }, 0);
    // finishing again changes nothing
    assert_eq!(unsafe { gm_find_finish(find) }, 1);
    unsafe { gm_find_free(find) };
}

#[test]
fn hints_come_in_as_tab_separated_lines() {
    let tree = BTreeMap::from([("/sd", "Lib/\nThing/"), ("/sd/Lib", "a.xyz"), ("/sd/Thing", "b.zip")]);
    let hints = c("oddbox\t.xyz\nretro\t\tThing");
    let (find, count, _) = run("/sd", hints.as_ptr(), &tree);
    assert_eq!(count, 2);
    let systems: Vec<String> = (0..count).map(|i| text(unsafe { gm_find_root_systems(find, i) }).unwrap()).collect();
    assert_eq!(systems, ["oddbox", "retro"]);
    unsafe { gm_find_free(find) };
}

#[test]
fn an_unreadable_folder_is_a_null_listing_and_an_unasked_path_is_ignored() {
    let tree = BTreeMap::from([("/sd", "GBA/\nlocked/"), ("/sd/GBA", "a.gba")]);
    let (find, count, _) = run("/sd", null(), &tree);
    assert_eq!(count, 1);
    let nothing = c("/sd/never-asked");
    assert_eq!(unsafe { gm_find_feed(find, nothing.as_ptr(), null()) }, GmStatus::Ok);
    unsafe { gm_find_free(find) };
}

#[test]
fn bad_arguments_are_refused_not_crashed_on() {
    assert!(unsafe { gm_find_new(null(), null(), 0, 0) }.is_null());
    assert!(unsafe { gm_find_requests(std::ptr::null_mut()) }.is_null());
    assert_eq!(unsafe { gm_find_feed(std::ptr::null_mut(), c("x").as_ptr(), null()) }, GmStatus::ErrArgument);
    assert_eq!(unsafe { gm_find_done(null()) }, 1);
    assert_eq!(unsafe { gm_find_finish(std::ptr::null_mut()) }, 0);
    unsafe { gm_find_free(std::ptr::null_mut()) };
    let find = unsafe { gm_find_new(c("/sd").as_ptr(), null(), 0, 0) };
    assert_eq!(unsafe { gm_find_feed(find, null(), null()) }, GmStatus::ErrArgument);
    // answered before asked: the volume is still outstanding, and nothing is lost by asking late
    assert_eq!(text(unsafe { gm_find_requests(find) }).as_deref(), Some("/sd"));
    assert_eq!(text(unsafe { gm_find_requests(find) }).as_deref(), Some(""));
    unsafe { gm_find_free(find) };
}
