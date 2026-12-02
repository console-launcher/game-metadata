// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! The same game listed twice. Titles and ids are made up.

use gamemeta_core::dedupe::{Candidate, clusters, format_rank, same_game, title_of};

fn c(name: &str) -> Candidate {
    Candidate { name: name.into(), ..Candidate::default() }
}

fn with_ids(name: &str, ids: &[&str]) -> Candidate {
    Candidate { name: name.into(), ids: ids.iter().map(|s| s.to_string()).collect(), region: None }
}

#[test]
fn a_title_loses_its_tags_case_and_punctuation() {
    let t = title_of("Made-Up Title: The Sequel! (USA) (Rev 1) [!].cue");
    assert_eq!(t.key, "madeuptitlethesequel");
    assert_eq!(t.region.as_deref(), Some("USA"));
    assert_eq!(t.revision.as_deref(), Some("rev 1"));
    let p = title_of("Made Up Title (Combined Disc Playlist).m3u");
    assert_eq!((p.key.as_str(), p.region, p.revision), ("madeuptitle", None, None));
}

#[test]
fn regions_are_read_from_any_tag_and_lists_compare_as_sets() {
    assert_eq!(title_of("A (Europe, USA).chd").region, title_of("A (USA, Europe).chd").region);
    assert_eq!(title_of("A (Japan).chd").region.as_deref(), Some("Japan"));
    assert_eq!(title_of("A (En,Fr,De).chd").region, None, "languages are not regions");
    assert_eq!(title_of("A (World).chd").region.as_deref(), Some("World"));
    assert_eq!(title_of("A.chd").region, None);
}

#[test]
fn a_trailing_the_moves_to_the_front_and_discs_and_folders_are_ignored() {
    assert_eq!(title_of("Legend of Thing, The (USA).chd").key, title_of("The Legend of Thing (USA).chd").key);
    assert_eq!(title_of("Game (USA) (Disc 2).cue").key, title_of("Game (USA).m3u").key);
    assert_eq!(title_of("PSX/Game (USA).cue").key, "game");
}

#[test]
fn revisions_are_read_in_their_common_spellings() {
    assert_eq!(title_of("A (USA) (v1.1).chd").revision.as_deref(), Some("v1.1"));
    assert_eq!(title_of("A (USA) (Rev A).chd").revision.as_deref(), Some("rev a"));
    assert_eq!(title_of("A (USA) (Rev 2).chd").revision.as_deref(), Some("rev 2"));
}

#[test]
fn the_silent_hill_case_a_cue_and_its_combined_playlist_are_one_game() {
    assert!(same_game(&c("Silent Hill (USA).cue"), &c("Silent Hill (Combined Disc Playlist).m3u")));
}

#[test]
fn different_regions_or_revisions_are_different_games_by_name() {
    assert!(!same_game(&c("A (USA).chd"), &c("A (Europe).chd")));
    assert!(!same_game(&c("A (USA).chd"), &c("A (USA) (Rev 1).chd")));
    assert!(!same_game(&c("A (USA) (Rev 1).chd"), &c("A (USA) (Rev 2).chd")));
    assert!(same_game(&c("A (USA).chd"), &c("A (USA).cue")));
    assert!(!same_game(&c("A.chd"), &c("A 2.chd")));
    assert!(!same_game(&c("A.chd"), &c("B.chd")));
}

#[test]
fn a_shared_id_is_one_game_whatever_the_names_say() {
    assert!(same_game(
        &with_ids("One.chd", &["SLUS00001"]),
        &with_ids("Totally Other Name (Europe).cue", &["SLUS00001"])
    ));
    assert!(same_game(&with_ids("Playlist.m3u", &["SLUS00001", "SLUS00002"]), &with_ids("Disc 2.cue", &["SLUS00002"])));
}

#[test]
fn two_games_with_ids_and_none_shared_are_two_games_whatever_the_names_say() {
    assert!(!same_game(&with_ids("A (USA).chd", &["SLUS00001"]), &with_ids("A (USA).cue", &["SLES00001"])));
}

#[test]
fn an_entry_with_no_id_is_compared_by_title_with_one_that_has_ids() {
    assert!(same_game(&with_ids("A (USA).chd", &["SLUS00001"]), &c("A (USA).cue")));
    assert!(!same_game(&with_ids("A (USA).chd", &["SLUS00001"]), &c("B (USA).cue")));
}

#[test]
fn a_header_region_beats_the_name_s() {
    let a = Candidate { name: "A.chd".into(), ids: vec![], region: Some("USA".into()) };
    let b = Candidate { name: "A (Europe).chd".into(), ids: vec![], region: None };
    assert!(!same_game(&a, &b));
}

#[test]
fn the_form_ranks_playlist_chd_sheet_rom_archive() {
    let ranks: Vec<u8> = ["a.m3u", "a.chd", "a.cue", "a.gdi", "a.ccd", "a.iso", "a.nes", "a.zip", "a.7z"]
        .iter()
        .map(|n| format_rank(n))
        .collect();
    assert!(ranks[0] < ranks[1] && ranks[1] < ranks[2], "{ranks:?}");
    assert_eq!(ranks[2], ranks[3]);
    assert_eq!(ranks[3], ranks[4]);
    assert!(ranks[4] < ranks[5] && ranks[5] <= ranks[6] && ranks[6] < ranks[7], "{ranks:?}");
    assert_eq!(ranks[7], ranks[8]);
    assert_eq!(format_rank("A.CHD"), ranks[1], "case does not matter");
}

#[test]
fn clusters_put_the_best_form_first_and_keep_the_callers_order_otherwise() {
    let list = [
        c("MGS (USA) (Disc 1).cue"), // 0
        c("Other.nes"),              // 1
        c("MGS.m3u"),                // 2
        c("MGS (USA).chd"),          // 3
        c("Other.zip"),              // 4
        c("MGS (Europe).m3u"),       // 5
    ];
    let got = clusters(&list);
    assert_eq!(got, vec![vec![2, 3, 0], vec![1, 4], vec![5]]);
}

#[test]
fn a_region_free_entry_cannot_bridge_two_regions() {
    // the playlist is compatible with both the USA and the Europe disc, but those two are not one game: it joins the first
    let list = [c("G (USA).cue"), c("G (Europe).cue"), c("G.m3u")];
    let got = clusters(&list);
    let flat: usize = got.iter().map(Vec::len).sum();
    assert_eq!(flat, 3, "every entry is in exactly one cluster");
    assert_eq!(got.len(), 2);
    assert!(got.iter().all(|cl| !(cl.contains(&0) && cl.contains(&1))));
}

#[test]
fn ids_decide_the_clusters_when_the_names_do_not() {
    let list = [with_ids("A.chd", &["S1"]), with_ids("B.chd", &["S1"]), with_ids("C.chd", &["S2"])];
    assert_eq!(clusters(&list), vec![vec![0, 1], vec![2]]);
}

#[test]
fn no_candidates_no_clusters() {
    assert!(clusters(&[]).is_empty());
}
