// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Which files make one game. Names and sheets are made up; no file holds game data.

use std::collections::HashMap;

use gamemeta_core::group::{Entry, Kind, group};

/// Groups `names`, reading the sheets in `texts` (name, text).
fn run(names: &[&str], texts: &[(&str, &str)]) -> Vec<Entry> {
    let map: HashMap<&str, &str> = texts.iter().copied().collect();
    group(names, &mut |n| map.get(n).map(|t| t.as_bytes().to_vec()))
}

fn launches(entries: &[Entry]) -> Vec<&str> {
    entries.iter().map(|e| e.launch.as_str()).collect()
}

fn of<'a>(entries: &'a [Entry], launch: &str) -> &'a Entry {
    entries.iter().find(|e| e.launch == launch).unwrap_or_else(|| panic!("no entry {launch}: {entries:#?}"))
}

const CUE2: &str = "FILE \"Game (Track 1).bin\" BINARY\n  TRACK 01 MODE2/2352\n    INDEX 01 00:00:00\nFILE \"Game (Track 2).bin\" BINARY\n  TRACK 02 AUDIO\n    INDEX 01 00:00:00\n";

#[test]
fn a_cue_is_one_game_with_its_tracks_as_members() {
    let e = run(&["Game.cue", "Game (Track 1).bin", "Game (Track 2).bin", "Other.nes"], &[("Game.cue", CUE2)]);
    assert_eq!(launches(&e), ["Game.cue", "Other.nes"]);
    let cue = of(&e, "Game.cue");
    assert_eq!(cue.kind, Kind::Cue);
    assert_eq!(cue.members, ["Game (Track 1).bin", "Game (Track 2).bin"]);
    assert!(cue.discs.is_empty());
    assert_eq!(of(&e, "Other.nes").kind, Kind::Single);
}

#[test]
fn a_bin_a_sheet_names_is_never_a_game_and_matching_ignores_case() {
    let e = run(&["GAME.CUE", "game (track 1).BIN", "Game (Track 2).bin"], &[("GAME.CUE", CUE2)]);
    assert_eq!(launches(&e), ["GAME.CUE"]);
    assert_eq!(of(&e, "GAME.CUE").members.len(), 2);
}

#[test]
fn a_bin_no_sheet_names_is_a_game_of_its_own() {
    let e =
        run(&["Alone.bin", "Game.cue", "Game (Track 1).bin"], &[("Game.cue", "FILE \"Game (Track 1).bin\" BINARY\n")]);
    assert_eq!(launches(&e), ["Alone.bin", "Game.cue"]);
}

#[test]
fn a_sheet_that_cannot_be_read_names_nothing() {
    let e = run(&["Game.cue", "Game.bin"], &[]);
    assert_eq!(launches(&e), ["Game.cue", "Game.bin"]);
}

#[test]
fn a_gdi_names_its_tracks() {
    let gdi = "3\n1 0 4 2352 track01.bin 0\n2 600 0 2352 \"track 02.raw\" 0\n3 45000 4 2352 track03.bin 0\n";
    let e = run(&["Game.gdi", "track01.bin", "track 02.raw", "track03.bin", "Next.chd"], &[("Game.gdi", gdi)]);
    assert_eq!(launches(&e), ["Game.gdi", "Next.chd"]);
    let g = of(&e, "Game.gdi");
    assert_eq!(g.kind, Kind::Gdi);
    assert_eq!(g.members, ["track01.bin", "track 02.raw", "track03.bin"]);
}

#[test]
fn a_playlist_is_the_game_and_its_discs_are_members() {
    let m3u = "# playlist\nGame (Disc 1).cue\nGame (Disc 2).cue\n";
    let e = run(
        &["Game.m3u", "Game (Disc 1).cue", "Game (Disc 1).bin", "Game (Disc 2).cue", "Game (Disc 2).bin"],
        &[
            ("Game.m3u", m3u),
            ("Game (Disc 1).cue", "FILE \"Game (Disc 1).bin\" BINARY\n"),
            ("Game (Disc 2).cue", "FILE \"Game (Disc 2).bin\" BINARY\n"),
        ],
    );
    assert_eq!(launches(&e), ["Game.m3u"]);
    let p = of(&e, "Game.m3u");
    assert_eq!(p.kind, Kind::Playlist);
    assert_eq!(p.discs, ["Game (Disc 1).cue", "Game (Disc 2).cue"]);
    assert_eq!(p.members.len(), 4);
}

#[test]
fn a_playlist_skips_lines_that_name_nothing_in_the_folder() {
    let e = run(&["Game.m3u", "d1.chd"], &[("Game.m3u", "d1.chd\nmissing.chd\n\n  \n")]);
    let p = of(&e, "Game.m3u");
    assert_eq!(p.discs, ["d1.chd"]);
    assert_eq!(launches(&e), ["Game.m3u"]);
}

#[test]
fn discs_with_no_playlist_are_one_game_launched_by_disc_one() {
    let names = [
        "Metal Thing (USA) (Disc 2).cue",
        "Metal Thing (USA) (Disc 2).bin",
        "Metal Thing (USA) (Disc 1).cue",
        "Metal Thing (USA) (Disc 1).bin",
    ];
    let e = run(
        &names,
        &[
            ("Metal Thing (USA) (Disc 1).cue", "FILE \"Metal Thing (USA) (Disc 1).bin\" BINARY\n"),
            ("Metal Thing (USA) (Disc 2).cue", "FILE \"Metal Thing (USA) (Disc 2).bin\" BINARY\n"),
        ],
    );
    assert_eq!(launches(&e), ["Metal Thing (USA) (Disc 1).cue"]);
    let s = &e[0];
    assert_eq!(s.kind, Kind::DiscSet);
    assert_eq!(s.discs, ["Metal Thing (USA) (Disc 1).cue", "Metal Thing (USA) (Disc 2).cue"]);
    assert_eq!(s.members.len(), 3, "its own bin and the whole of disc two");
}

#[test]
fn the_ways_a_disc_number_is_written_all_group() {
    for (a, b) in [
        ("T (Disc 1 of 2).chd", "T (Disc 2 of 2).chd"),
        ("T (CD1).chd", "T (CD2).chd"),
        ("T [Disk 1].chd", "T [Disk 2].chd"),
        ("T - Disc 1.chd", "T - Disc 2.chd"),
        ("T Disc1.chd", "T Disc2.chd"),
    ] {
        let e = run(&[b, a], &[]);
        assert_eq!(launches(&e), [a], "{a} {b}");
        assert_eq!(e[0].discs, [a, b]);
    }
}

#[test]
fn a_lone_disc_or_discs_of_different_titles_are_not_a_set() {
    assert_eq!(run(&["T (Disc 1).chd"], &[])[0].kind, Kind::Single);
    let e = run(&["A (Disc 1).chd", "B (Disc 2).chd", "A (Disc 1).iso"], &[]);
    assert_eq!(e.len(), 3, "{e:#?}");
    // two copies of disc one are not disc one and disc two
    let e = run(&["A (USA) (Disc 1).chd", "A (Europe) (Disc 1).chd"], &[]);
    assert_eq!(e.len(), 2);
}

#[test]
fn disc_sets_of_different_regions_stay_apart() {
    let e = run(
        &["T (USA) (Disc 1).chd", "T (USA) (Disc 2).chd", "T (Europe) (Disc 1).chd", "T (Europe) (Disc 2).chd"],
        &[],
    );
    assert_eq!(launches(&e), ["T (USA) (Disc 1).chd", "T (Europe) (Disc 1).chd"]);
}

#[test]
fn a_clonecd_and_an_alcohol_image_are_one_game_each() {
    let e = run(&["A.ccd", "A.img", "A.sub", "B.mds", "B.mdf", "C.img"], &[]);
    assert_eq!(launches(&e), ["A.ccd", "B.mds", "C.img"]);
    assert_eq!(of(&e, "A.ccd").kind, Kind::Image);
    assert_eq!(of(&e, "A.ccd").members, ["A.img", "A.sub"]);
    assert_eq!(of(&e, "B.mds").members, ["B.mdf"]);
}

#[test]
fn sidecars_are_dropped_and_every_other_file_is_somewhere() {
    let names = ["._Game.cue", "Game.cue", "Game.bin", "._Game.bin", "X.nes"];
    let e = run(&names, &[("Game.cue", "FILE \"Game.bin\" BINARY\n")]);
    let mut all: Vec<&str> =
        e.iter().flat_map(|e| std::iter::once(e.launch.as_str()).chain(e.members.iter().map(String::as_str))).collect();
    all.sort_unstable();
    assert_eq!(all, ["Game.bin", "Game.cue", "X.nes"]);
}

#[test]
fn an_extracted_xbox_game_is_one_entry_launched_by_its_default_xbe() {
    let names = ["Halo/default.xbe", "Halo/media/a.xbe", "Halo/media/b.xwb", "Other/default.xbe", "Loose.iso"];
    let e = run(&names, &[]);
    assert_eq!(launches(&e), ["Halo/default.xbe", "Other/default.xbe", "Loose.iso"].map(|s| s));
    let h = of(&e, "Halo/default.xbe");
    assert_eq!(h.kind, Kind::Folder);
    assert_eq!(h.members, ["Halo/media/a.xbe", "Halo/media/b.xwb"]);
}

#[test]
fn a_wii_u_game_is_its_rpx_with_meta_and_content_beside_it() {
    let names = ["Game/code/app.rpx", "Game/code/cos.xml", "Game/meta/meta.xml", "Game/content/a.bfres", "Other.wua"];
    let e = run(&names, &[]);
    assert_eq!(launches(&e), ["Game/code/app.rpx", "Other.wua"]);
    assert_eq!(of(&e, "Game/code/app.rpx").members.len(), 3);
}

#[test]
fn a_ps3_folder_game_is_its_eboot() {
    let names = ["Game/PS3_GAME/USRDIR/EBOOT.BIN", "Game/PS3_GAME/PARAM.SFO", "Game/PS3_GAME/USRDIR/data.pkg"];
    let e = run(&names, &[]);
    assert_eq!(launches(&e), ["Game/PS3_GAME/USRDIR/EBOOT.BIN"]);
    assert_eq!(e[0].members.len(), 2);
}

#[test]
fn a_sheet_in_a_folder_names_its_tracks_in_that_folder() {
    let e = run(&["A/Game.cue", "A/Game.bin", "B/Game.bin"], &[("A/Game.cue", "FILE \"Game.bin\" BINARY\n")]);
    assert_eq!(launches(&e), ["A/Game.cue", "B/Game.bin"]);
}

#[test]
fn a_playlist_that_lists_itself_or_loops_ends() {
    let e = run(&["a.m3u", "b.m3u", "d.chd"], &[("a.m3u", "b.m3u\na.m3u\n"), ("b.m3u", "a.m3u\nd.chd\n")]);
    assert!(!e.is_empty());
    let all: usize = e.iter().map(|e| 1 + e.members.len()).sum();
    assert_eq!(all, 3);
}

#[test]
fn nothing_gives_nothing() {
    assert!(run(&[], &[]).is_empty());
}
