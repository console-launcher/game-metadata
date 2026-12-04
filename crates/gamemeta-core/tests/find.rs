// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Finding game folders on a disk. The trees are made up: file names only, no file holds game data.

use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};

use gamemeta_core::find::{Hint, Listing, Options, Root, Walk, find};

const VOLUME: &str = "/vol";

/// A tree of empty files: `dir -> (sub-folders, files)`.
#[derive(Default)]
struct Tree {
    dirs: BTreeMap<String, (BTreeSet<String>, BTreeSet<String>)>,
}

impl Tree {
    fn of(paths: &[&str]) -> Tree {
        let mut tree = Tree::default();
        tree.dirs.insert(VOLUME.to_string(), Default::default());
        for path in paths {
            let parts: Vec<&str> = path.split('/').collect();
            let mut dir = VOLUME.to_string();
            for (i, part) in parts.iter().enumerate() {
                let entry = tree.dirs.entry(dir.clone()).or_default();
                if i + 1 == parts.len() {
                    entry.1.insert(part.to_string());
                } else {
                    entry.0.insert(part.to_string());
                    dir = format!("{dir}/{part}");
                }
            }
        }
        tree
    }

    fn list(&self, dir: &str) -> Option<Listing> {
        self.dirs
            .get(dir)
            .map(|(d, f)| Listing { dirs: d.iter().cloned().collect(), files: f.iter().cloned().collect() })
    }
}

fn roots_with(tree: &Tree, options: &Options) -> Vec<Root> {
    find(&[VOLUME], options, &mut |dir| tree.list(dir))
}

fn roots(paths: &[&str]) -> Vec<Root> {
    roots_with(&Tree::of(paths), &Options::default())
}

fn rel(path: &str) -> &str {
    path.strip_prefix(VOLUME).map_or(path, |p| p.trim_start_matches('/'))
}

fn found(paths: &[&str]) -> Vec<String> {
    roots(paths).iter().map(|r| rel(&r.path).to_string()).collect()
}

fn nums(range: std::ops::Range<u32>, dir: &str) -> Vec<String> {
    range.map(|i| format!("{dir}/{i:08x}.app")).collect()
}

#[test]
fn a_wii_nand_folder_of_numbered_content_files_is_not_a_3ds_library() {
    let mut paths = nums(0..6, "dolphin-emu/Wii/shared1");
    paths.push("dolphin-emu/Wii/shared1/content.map".into());
    let refs: Vec<&str> = paths.iter().map(String::as_str).collect();
    assert!(found(&refs).is_empty());
}

#[test]
fn numbered_content_files_do_not_count_beside_real_roms_and_named_app_roms_still_do() {
    let r = found(&["3DS/Game One.app", "3DS/Game Two.app", "Wii/shared1/00000000.app", "Wii/shared1/00000001.app"]);
    assert_eq!(r, ["3DS"]);
}

#[test]
fn a_3ds_folder_with_a_numbered_file_among_real_roms_is_still_found() {
    assert_eq!(found(&["3DS/a.3ds", "3DS/00000000.app"]), ["3DS"]);
}

#[test]
fn an_installed_application_titles_content_folder_is_a_3ds_library() {
    let r = found(&[
        "3DS/title/00040000/000a1b2c/content/00000000.app",
        "3DS/title/00040000/000a1b2c/content/00000000.tmd",
        "3DS/title/00040000/000a1b2c/content/00000001.app",
    ]);
    assert_eq!(r, ["3DS/title/00040000/000a1b2c/content"]);
}

#[test]
fn installed_update_titles_are_not_a_library() {
    assert!(found(&["3DS/title/0004000e/000a1b2c/content/00000000.app"]).is_empty());
}

#[test]
fn a_user_with_one_consoles_folder_is_found() {
    assert_eq!(found(&["GBA/a.gba", "GBA/b.gba"]), ["GBA"]);
}

#[test]
fn a_flat_folder_of_mixed_roms_is_one_root_with_no_one_system() {
    let r = roots(&["Games/a.gba", "Games/b.nds", "Games/c.sfc"]);
    assert_eq!(r.len(), 1);
    assert_eq!(rel(&r[0].path), "Games");
    assert_eq!(r[0].folders.len(), 1);
    assert_eq!(r[0].folders[0].system, None);
    assert!(r[0].systems.is_empty());
}

#[test]
fn a_library_of_platform_folders_is_one_root_holding_them() {
    let r = roots(&["Roms/GBA/a.gba", "Roms/NDS/b.nds", "Roms/SNES/c.sfc", "Roms/Notes/readme.txt"]);
    assert_eq!(r.len(), 1);
    assert_eq!(rel(&r[0].path), "Roms");
    let folders: Vec<(&str, Option<&str>)> = r[0].folders.iter().map(|f| (rel(&f.path), f.system.as_deref())).collect();
    assert_eq!(folders, [("Roms/GBA", Some("gba")), ("Roms/NDS", Some("nds")), ("Roms/SNES", Some("snes"))]);
    assert_eq!(r[0].systems, ["gba", "nds", "snes"]);
}

#[test]
fn a_game_folder_alone_is_offered_itself_not_its_parent() {
    assert_eq!(found(&["Stuff/GBA/a.gba"]), ["Stuff/GBA"]);
}

#[test]
fn games_in_per_game_folders_make_the_platform_folder_the_root() {
    let r = roots(&["PS2/Game One/one.iso", "PS2/Game Two/two.iso"]);
    assert_eq!(r.len(), 1);
    assert_eq!(rel(&r[0].path), "PS2");
    assert_eq!(r[0].systems, ["ps2"]);
    assert_eq!(r[0].folders.len(), 2);
}

#[test]
fn a_folder_of_only_shared_extensions_counts_when_it_or_a_folder_above_is_named_for_a_system() {
    assert_eq!(found(&["GBA/a.zip", "Misc/b.zip"]), ["GBA"]);
    assert_eq!(found(&["Sony - PlayStation 2/Games/a.iso"]), ["Sony - PlayStation 2/Games"]);
}

#[test]
fn a_shared_extension_in_a_folder_named_for_a_system_that_does_not_hold_it_does_not_count() {
    // a .chd is no Game Boy Advance file
    assert!(found(&["GBA/a.chd"]).is_empty());
}

#[test]
fn a_folder_of_only_shared_extensions_with_no_matching_name_does_not_count() {
    assert!(found(&["Downloads/a.zip", "Downloads/b.zip", "Backups/c.bin"]).is_empty());
}

#[test]
fn a_unique_extension_counts_whatever_the_folder_is_called() {
    let r = roots(&["Whatever/a.nes"]);
    assert_eq!(rel(&r[0].path), "Whatever");
    assert_eq!(r[0].folders[0].system.as_deref(), Some("nes"));
}

#[test]
fn an_extension_too_common_outside_games_does_not_count_alone() {
    // .dat, .pak, .jar and .hex belong to one system each, and to thousands of apps
    assert!(found(&["Apps/a.dat", "Apps/b.pak", "Apps/c.jar", "Apps/d.hex", "Apps/e.dat"]).is_empty());
    assert_eq!(found(&["Naomi/a.dat"]), ["Naomi"]);
}

#[test]
fn folders_of_pictures_packages_audio_and_dumps_are_not_game_folders() {
    let r = found(&[
        "Wallpapers/a.png",
        "Wallpapers/b.jpg",
        "Download/app.apk",
        "Download/heap.hprof",
        "Themes/theme.xml",
        "Themes/click.mp3",
        "Themes/bg.png",
        "PICO-8/art.png",
    ]);
    assert!(r.is_empty(), "{r:?}");
}

#[test]
fn cover_art_beside_roms_does_not_stop_a_folder_counting() {
    assert_eq!(found(&["GBA/a.gba", "GBA/a.png", "GBA/b.gba"]), ["GBA"]);
}

#[test]
fn shader_folders_are_not_game_folders_even_when_a_hint_claims_their_extension() {
    let hint = Hint { system: "obscure".into(), extensions: vec!["rt1".into()], folders: vec![] };
    let tree =
        Tree::of(&["RetroArch/shaders/crt.rt1", "RetroArch/shaders-extra/y.rt1", "RetroArch/x.cfg", "Odd/z.rt1"]);
    let r = roots_with(&tree, &Options { hints: vec![hint], ..Options::default() });
    assert_eq!(r.iter().map(|r| rel(&r.path)).collect::<Vec<_>>(), ["Odd"]);
    // shader files are data, never ROMs, whatever claims them
    assert!(found(&["Pack/crt.slang", "Pack/crt.glsl", "Pack/a.nes"]).len() == 1);
    assert!(found(&["Pack/crt.slang", "Pack/crt.glsl", "Pack/x.cfg", "Pack/a.nes"]).is_empty());
}

#[test]
fn emulator_system_bios_saves_and_states_folders_are_not_game_folders() {
    let r = found(&[
        "Emu/system/boot.gba",
        "Emu/BIOS/gba_bios.gba",
        "Emu/saves/a.srm",
        "Emu/states/a.state",
        "Emu/cheats/a.cht",
        "Emu/cores/x.so",
        "Emu/overlays/o.cfg",
        "Emu/config/retroarch.cfg",
    ]);
    assert!(r.is_empty());
}

#[test]
fn a_folder_dominated_by_non_rom_files_is_not_a_game_folder() {
    let mut paths = vec!["Emu/data/stray.gba".to_string()];
    paths.extend((1..=5).map(|i| format!("Emu/data/slot{i}.srm")));
    let refs: Vec<&str> = paths.iter().map(String::as_str).collect();
    assert!(found(&refs).is_empty());
}

#[test]
fn roms_beside_a_few_saves_are_still_a_game_folder() {
    assert_eq!(found(&["GBA/a.gba", "GBA/b.gba", "GBA/a.srm"]), ["GBA"]);
}

#[test]
fn android_data_hidden_and_media_folders_are_skipped() {
    assert!(
        found(&["Android/data/emu/files/a.gba", ".hidden/a.gba", "DCIM/a.gba", "Music/b.gba", "lost+found/c.gba"])
            .is_empty()
    );
}

#[test]
fn the_walk_stops_at_depth_six() {
    assert_eq!(found(&["a/b/c/d/e/f/ok.gba", "a/b/c/d/e/f/g/too-deep.nds"]), ["a/b/c/d/e/f"]);
    let tree = Tree::of(&["a/b/c/ok.gba", "a/b/c/d/too-deep.nds"]);
    let r = roots_with(&tree, &Options { max_depth: 3, ..Options::default() });
    assert_eq!(r.iter().map(|r| rel(&r.path)).collect::<Vec<_>>(), ["a/b/c"]);
}

#[test]
fn two_game_folders_straight_under_the_volume_are_offered_one_by_one_never_the_volume() {
    assert_eq!(found(&["GBA/a.gba", "NDS/b.nds"]), ["GBA", "NDS"]);
}

#[test]
fn a_game_folder_directly_in_the_volume_is_not_a_root() {
    assert!(found(&["a.gba", "b.gba"]).is_empty());
}

#[test]
fn a_nested_game_folder_is_covered_by_the_root_that_holds_it() {
    assert_eq!(found(&["Roms/GBA/a.gba", "Roms/GBA/Hacks/h.gba", "Roms/NDS/b.nds"]), ["Roms"]);
}

#[test]
fn a_root_lists_only_its_direct_children_as_platform_folders_never_the_content_nested_deeper() {
    let r = roots(&[
        "ROMs/GBA/a.gba",
        "ROMs/GBA/b.gba",
        "ROMs/NDS/c.nds",
        "ROMs/SNES/x.sfc",
        "ROMs/SNES/SNES/SNES/GAME/game1/g.sfc",
        "ROMs/SNES/SNES/SNES/GAME/game2/h.sfc",
    ]);
    assert_eq!(r.len(), 1);
    let folders: Vec<&str> = r[0].folders.iter().map(|f| rel(&f.path)).collect();
    assert_eq!(folders, ["ROMs/GBA", "ROMs/NDS", "ROMs/SNES"]);
}

#[test]
fn a_single_game_folder_is_its_own_and_only_folder() {
    let r = roots(&["GBA/a.gba"]);
    assert_eq!((rel(&r[0].path), r[0].folders.len(), rel(&r[0].folders[0].path)), ("GBA", 1, "GBA"));
}

#[test]
fn an_empty_missing_or_unreadable_volume_finds_nothing() {
    let tree = Tree::of(&[]);
    assert!(find(&[VOLUME, "/gone", ""], &Options::default(), &mut |d| tree.list(d)).is_empty());
    assert!(find(&[], &Options::default(), &mut |_| panic!("nothing to list")).is_empty());
}

#[test]
fn a_folder_that_cannot_be_listed_is_skipped_and_the_rest_are_still_found() {
    let tree = Tree::of(&["locked/a.gba", "GBA/a.gba"]);
    let r = find(&[VOLUME], &Options::default(), &mut |d| if d.ends_with("locked") { None } else { tree.list(d) });
    assert_eq!(r.iter().map(|r| rel(&r.path)).collect::<Vec<_>>(), ["GBA"]);
}

#[test]
fn the_search_only_lists_folders_it_found_and_each_once() {
    let tree = Tree::of(&["Roms/GBA/a.gba", "Roms/NDS/b.nds", "Emu/system/boot.gba", "Android/data/x.gba"]);
    let listed = RefCell::new(Vec::new());
    find(&[VOLUME], &Options::default(), &mut |d| {
        listed.borrow_mut().push(d.to_string());
        tree.list(d)
    });
    let listed = listed.into_inner();
    let unique: BTreeSet<&String> = listed.iter().collect();
    assert_eq!(unique.len(), listed.len());
    assert!(listed.iter().all(|d| !d.contains("system") && !d.contains("Android")), "{listed:?}");
}

/// Roots from a walk whose requests are answered in the order `pick` chooses (an index into the waiting requests).
fn walked(tree: &Tree, mut pick: impl FnMut(usize) -> usize) -> Vec<Root> {
    let mut walk = Walk::new(&[VOLUME], &Options::default());
    let mut waiting: Vec<String> = Vec::new();
    loop {
        waiting.extend(walk.take_requests());
        if waiting.is_empty() {
            break;
        }
        let i = pick(waiting.len()) % waiting.len();
        let dir = waiting.remove(i);
        walk.feed(&dir, tree.list(&dir));
    }
    assert!(walk.done());
    walk.finish()
}

#[test]
fn the_same_tree_gives_the_same_roots_however_the_listings_come_in() {
    let mut paths = Vec::new();
    for (platform, ext) in [("GBA", "gba"), ("NDS", "nds"), ("SNES", "sfc")] {
        for i in 1..=4 {
            paths.push(format!("Roms/{platform}/Game {i}/g.{ext}"));
        }
    }
    paths.extend(["Roms/Notes/readme.txt", "Other/Deep/er/est/x.nes", "Android/data/x/y.gba"].map(String::from));
    let refs: Vec<&str> = paths.iter().map(String::as_str).collect();
    let tree = Tree::of(&refs);
    let first = walked(&tree, |_| 0);
    let last = walked(&tree, |n| n - 1);
    let mut seed = 7u32;
    let shuffled = walked(&tree, |n| {
        seed = seed.wrapping_mul(1_103_515_245).wrapping_add(12_345);
        (seed >> 16) as usize % n
    });
    assert_eq!(first, last);
    assert_eq!(first, shuffled);
    let paths: Vec<&str> = first.iter().map(|r| rel(&r.path)).collect();
    assert_eq!(paths, ["Other/Deep/er/est", "Roms/GBA", "Roms/NDS", "Roms/SNES"]);
}

#[test]
fn a_folder_is_requested_as_soon_as_its_parent_is_answered() {
    let tree = Tree::of(&["slow/a.gba", "chain/b/c/GBA/a.gba"]);
    let mut walk = Walk::new(&[VOLUME], &Options::default());
    assert_eq!(walk.take_requests(), [VOLUME]);
    walk.feed(VOLUME, tree.list(VOLUME));
    let mut waiting = walk.take_requests();
    waiting.sort();
    assert_eq!(waiting, ["/vol/chain", "/vol/slow"]);
    // `slow` stays unanswered; the chain still advances and ends
    walk.feed("/vol/chain", tree.list("/vol/chain"));
    assert_eq!(walk.take_requests(), ["/vol/chain/b"]);
    assert!(!walk.done());
    // an answer for a path that was never asked, or twice, is ignored
    walk.feed("/vol/elsewhere", tree.list("/vol"));
    walk.feed("/vol/chain", tree.list("/vol/chain"));
    assert!(walk.take_requests().is_empty());
}

#[test]
fn the_count_cap_stops_a_volume_of_endless_folders() {
    let mut listed = 0usize;
    let r = find(&[VOLUME], &Options { max_dirs: 50, ..Options::default() }, &mut |_| {
        listed += 1;
        Some(Listing { dirs: (0..10).map(|i| format!("d{i}")).collect(), files: vec![] })
    });
    assert!(r.is_empty());
    assert_eq!(listed, 50);
}

#[test]
fn hints_add_systems_extensions_and_folder_names() {
    let hints = vec![
        Hint { system: "oddbox".into(), extensions: vec![".XYZ".into()], folders: vec![] },
        Hint {
            system: "retrothing".into(),
            extensions: vec!["rt1".into(), "zip".into()],
            folders: vec!["Retro Thing (EU)".into()],
        },
        // a built-in id: adds an extension to it
        Hint { system: "gba".into(), extensions: vec!["agbx".into()], folders: vec!["Advance Games".into()] },
    ];
    let options = Options { hints, ..Options::default() };
    let tree = Tree::of(&["Lib/a.xyz", "Lib2/b.rt1", "Retro Thing EU/c.zip", "Lib3/d.agbx", "Advance Games/e.zip"]);
    let r = roots_with(&tree, &options);
    let by_path: BTreeMap<&str, Option<&str>> =
        r.iter().flat_map(|r| &r.folders).map(|f| (rel(&f.path), f.system.as_deref())).collect();
    assert_eq!(by_path["Lib"], Some("oddbox"));
    assert_eq!(by_path["Lib2"], Some("retrothing"));
    assert_eq!(by_path["Retro Thing EU"], Some("retrothing"));
    assert_eq!(by_path["Lib3"], Some("gba"));
    assert_eq!(by_path["Advance Games"], Some("gba"));
}

#[test]
fn volumes_are_trimmed_and_listed_once() {
    let tree = Tree::of(&["GBA/a.gba"]);
    let mut listed = Vec::new();
    let r = find(&["/vol/", "/vol"], &Options::default(), &mut |d| {
        listed.push(d.to_string());
        tree.list(d)
    });
    assert_eq!(r[0].path, "/vol/GBA");
    assert_eq!(listed.iter().filter(|d| *d == "/vol").count(), 1);
}

#[test]
fn odd_names_from_a_lister_are_ignored() {
    let r = find(&[VOLUME], &Options::default(), &mut |d| match d {
        VOLUME => Some(Listing { dirs: vec!["..".into(), "".into(), "a/b".into(), "GBA".into()], files: vec![] }),
        "/vol/GBA" => Some(Listing { dirs: vec![], files: vec!["".into(), "x/y.gba".into(), "ok.gba".into()] }),
        other => panic!("listed {other}"),
    });
    assert_eq!(r[0].path, "/vol/GBA");
}
