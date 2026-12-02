// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Which system a game file belongs to: the header first, then the folder names, then the extension. Every image is built in
//! code (made-up ids and titles).

use std::collections::{HashMap, HashSet};

use gamemeta_core::ids::NoFiles;
use gamemeta_core::system::{Confidence, Identity, Reason, System, identify, identify_path};
use gamemeta_core::{ByteSource, ReadError, SliceSource};
use gamemeta_fixtures::carts;
use gamemeta_fixtures::ids as fx;

fn of(path: &str, bytes: &[u8]) -> Identity {
    identify(&mut SliceSource::new(bytes), path, &mut NoFiles)
}

fn by(path: &str, bytes: &[u8]) -> (Option<System>, Reason, Confidence) {
    let id = of(path, bytes);
    (id.system, id.reason, id.confidence)
}

fn xbox_disc() -> Vec<u8> {
    let xbe = fx::xbe_titled(0x4D53_0004, 1, "Made Up Title", 1);
    fx::xiso(&[("media", b"x"), ("default.xbe", &xbe)])
}

fn ps1() -> Vec<u8> {
    fx::iso9660(&[("SYSTEM.CNF;1", &fx::system_cnf("BOOT = cdrom:\\SLUS_000.01;1"))])
}

fn ps2() -> Vec<u8> {
    fx::iso9660(&[("SYSTEM.CNF;1", &fx::system_cnf("BOOT2 = cdrom0:\\SLES_000.02;1"))])
}

fn psp() -> Vec<u8> {
    fx::psp_iso(&fx::sfo(&[("DISC_ID", "ULUS00001"), ("TITLE", "Made Up")]), "PARAM.SFO;1")
}

struct Owned(Vec<u8>);

impl ByteSource for Owned {
    fn size(&self) -> u64 {
        self.0.len() as u64
    }
    fn read_at(&mut self, o: u64, b: &mut [u8]) -> Result<(), ReadError> {
        SliceSource::new(&self.0).read_at(o, b)
    }
}

/// A source whose reads all fail.
struct Broken(u64);

impl ByteSource for Broken {
    fn size(&self) -> u64 {
        self.0
    }
    fn read_at(&mut self, _: u64, _: &mut [u8]) -> Result<(), ReadError> {
        Err(ReadError::Io)
    }
}

/// A huge file of zeros that counts what is asked of it.
struct Huge {
    size: u64,
    read: u64,
    largest: u64,
}

impl ByteSource for Huge {
    fn size(&self) -> u64 {
        self.size
    }
    fn read_at(&mut self, offset: u64, buf: &mut [u8]) -> Result<(), ReadError> {
        if offset + buf.len() as u64 > self.size {
            return Err(ReadError::OutOfRange);
        }
        self.read += buf.len() as u64;
        self.largest = self.largest.max(buf.len() as u64);
        buf.fill(0);
        Ok(())
    }
}

// ---- headers

#[test]
fn an_xbox_iso_in_an_xbox_folder_is_xbox_by_its_header() {
    assert_eq!(
        by("/storage/0000-0000/ROMs/XBOX/game.iso", &xbox_disc()),
        (Some(System::Xbox), Reason::Header, Confidence::High)
    );
}

#[test]
fn an_xbox_iso_in_a_psx_folder_is_still_xbox_because_the_header_wins() {
    assert_eq!(by("/roms/PSX/game.iso", &xbox_disc()), (Some(System::Xbox), Reason::Header, Confidence::High));
    assert_eq!(by("game.iso", &xbox_disc()).0, Some(System::Xbox));
}

#[test]
fn an_unreadable_iso_in_an_xbox_folder_is_xbox_by_its_folder() {
    let want = (Some(System::Xbox), Reason::Folder, Confidence::Medium);
    assert_eq!(by("/roms/XBOX/game.iso", &[]), want);
    assert_eq!(by("/roms/XBOX/game.iso", &[0u8; 5000]), want);
    let id = identify(&mut Broken(4 << 20), "/roms/XBOX/game.iso", &mut NoFiles);
    assert_eq!((id.system, id.reason), (Some(System::Xbox), Reason::Folder));
}

#[test]
fn a_bare_default_xbe_is_xbox() {
    assert_eq!(
        by("default.xbe", &fx::xbe_titled(1, 1, "T", 1)),
        (Some(System::Xbox), Reason::Header, Confidence::High)
    );
}

#[test]
fn boot_is_a_playstation_and_boot2_a_playstation_2_whatever_folder_holds_them() {
    for folder in ["PSX", "PS2", "XBOX", "Roms"] {
        assert_eq!(by(&format!("/{folder}/g.iso"), &ps1()), (Some(System::Psx), Reason::Header, Confidence::High));
        assert_eq!(by(&format!("/{folder}/g.iso"), &ps2()), (Some(System::Ps2), Reason::Header, Confidence::High));
    }
}

#[test]
fn a_raw_2352_byte_bin_is_read_through_its_sectors() {
    assert_eq!(by("g.bin", &fx::raw2352(&ps1(), 1)).0, Some(System::Psx));
    assert_eq!(by("g.bin", &fx::raw2352(&ps2(), 2)).0, Some(System::Ps2));
    assert_eq!(by("g.img", &ps2()).0, Some(System::Ps2));
}

#[test]
fn a_cue_sheet_takes_its_system_from_the_first_data_track() {
    let cue = b"FILE \"game (Track 1).bin\" BINARY\r\n  TRACK 01 MODE2/2352\r\n    INDEX 01 00:00:00\r\nFILE \"game (Track 2).bin\" BINARY\r\n  TRACK 02 AUDIO\r\n";
    let files: HashMap<String, Vec<u8>> =
        [("game (Track 1).bin".to_owned(), fx::raw2352(&ps2(), 2))].into_iter().collect();
    let mut open = move |name: &str| files.get(name).map(|b| Box::new(Owned(b.clone())) as Box<dyn ByteSource>);
    let id = identify(&mut SliceSource::new(cue), "/roms/PSX/game.cue", &mut open);
    assert_eq!((id.system, id.reason), (Some(System::Ps2), Reason::Header));
    // A track that is not there: the folder decides.
    let id = identify(&mut SliceSource::new(cue), "/roms/PSX/game.cue", &mut NoFiles);
    assert_eq!((id.system, id.reason), (Some(System::Psx), Reason::Folder));
}

#[test]
fn a_psp_iso_is_psp_and_a_ps3_iso_is_ps3() {
    assert_eq!(by("g.iso", &psp()), (Some(System::Psp), Reason::Header, Confidence::High));
    let ps3 = fx::psp_iso(&fx::sfo(&[("TITLE_ID", "BLUS00001")]), "PARAM.SFO;1");
    assert_ne!(by("g.iso", &ps3).0, Some(System::Ps3)); // PSP_GAME is not PS3_GAME
    let ps3 = fx::iso9660(&[("PS3_GAME/PARAM.SFO;1", &fx::sfo(&[("TITLE_ID", "BLUS00001")]))]);
    assert_eq!(by("g.iso", &ps3), (Some(System::Ps3), Reason::Header, Confidence::High));
}

#[test]
fn a_game_cube_and_a_wii_disc_are_told_by_their_magic() {
    assert_eq!(by("g.iso", &fx::game_cube("GZZE01")).0, Some(System::GameCube));
    assert_eq!(by("g.iso", &fx::wii("RZZE01")).0, Some(System::Wii));
    assert_eq!(
        by("/roms/PSX/g.gcm", &fx::game_cube("GZZE01")),
        (Some(System::GameCube), Reason::Header, Confidence::High)
    );
}

#[test]
fn a_sega_disc_is_told_by_the_name_in_its_first_sector() {
    let at = |magic: &[u8], head: usize| {
        let mut sector = vec![0u8; 2048 * 20];
        sector[head..head + magic.len()].copy_from_slice(magic);
        sector
    };
    assert_eq!(by("g.iso", &at(b"SEGA SEGASATURN ", 0)).0, Some(System::Saturn));
    assert_eq!(by("g.bin", &at(b"SEGADISCSYSTEM  ", 0)).0, Some(System::SegaCd));
    assert_eq!(by("g.iso", &at(b"SEGA SEGAKATANA ", 0)).0, Some(System::Dreamcast));
    // The same in a raw 2352-byte track.
    let raw = fx::raw2352(&at(b"SEGA SEGASATURN ", 0), 1);
    assert_eq!(by("g.bin", &raw), (Some(System::Saturn), Reason::Header, Confidence::High));
}

#[test]
fn a_cartridge_is_told_by_its_header_not_its_extension() {
    let gb = carts::gb::Spec::default().build();
    assert_eq!(by("/roms/GBC/game.gb", &gb), (Some(System::Gb), Reason::Header, Confidence::High));
    let gbc = carts::gb::Spec { cgb: 0xC0, ..Default::default() }.build();
    assert_eq!(by("game.gb", &gbc).0, Some(System::Gbc));
    let sms = carts::sms::Spec::default().build();
    assert_eq!(by("game.sms", &sms).0, Some(System::MasterSystem));
}

#[test]
fn a_3ds_file_is_3ds_even_in_another_systems_folder() {
    assert_eq!(
        by("/roms/GBA/game.3ds", &gamemeta_fixtures::sample_3ds()),
        (Some(System::ThreeDs), Reason::Header, Confidence::High)
    );
}

#[test]
fn a_ds_rom_with_a_dsi_unit_code_is_dsi() {
    let mut header = fx::ds_header("ABCE");
    assert_eq!(by("g.nds", &header).0, Some(System::Nds));
    header[0x12] = 3;
    assert_eq!(by("g.nds", &header).0, Some(System::Ndsi));
}

// ---- folders

#[test]
fn folder_names_stand_for_systems_with_case_and_punctuation_ignored() {
    let cases = [
        ("XBOX", System::Xbox),
        ("xbox", System::Xbox),
        ("Xbox 360", System::Xbox360),
        ("PSX", System::Psx),
        ("PS1", System::Psx),
        ("psone", System::Psx),
        ("Sony - PlayStation", System::Psx),
        ("ps2", System::Ps2),
        ("Sony - PlayStation 2", System::Ps2),
        ("PS-2", System::Ps2),
        ("n3ds", System::ThreeDs),
        ("3DS", System::ThreeDs),
        ("Nintendo 3DS", System::ThreeDs),
        ("GBA", System::Gba),
        ("Game Boy Advance", System::Gba),
        ("Mega_Drive", System::MegaDrive),
        ("Genesis", System::MegaDrive),
        ("SNES", System::Snes),
        ("Super Famicom", System::Snes),
        ("NDS", System::Nds),
        ("gc", System::GameCube),
        ("Wii U", System::WiiU),
        ("Dreamcast", System::Dreamcast),
        ("PSP", System::Psp),
    ];
    for (folder, want) in cases {
        let got = identify_path(&format!("/storage/ROMs/{folder}/game.zip"));
        assert_eq!((got.system, got.reason), (Some(want), Reason::Folder), "{folder}");
    }
    let got = identify_path("C:\\Games\\PSX\\game.cue");
    assert_eq!((got.system, got.reason), (Some(System::Psx), Reason::Folder));
}

#[test]
fn the_nearest_named_folder_wins() {
    let got = identify_path("/roms/PSX/XBOX/game.iso");
    assert_eq!(got.system, Some(System::Xbox));
    let got = identify_path("/roms/Xbox/some rips/game.iso");
    assert_eq!(got.system, Some(System::Xbox));
    // The file name is not a folder: `ps2.iso` in a plain folder names nothing.
    assert_eq!(identify_path("/roms/ps2.iso").system, None);
}

#[test]
fn a_folder_only_counts_for_files_its_system_holds() {
    // `.gba` is a Game Boy Advance file wherever it sits.
    let got = identify_path("/roms/PSX/game.gba");
    assert_eq!((got.system, got.reason), (Some(System::Gba), Reason::ExtensionUnique));
    // A text file or a save is no game of the folder's system.
    for name in ["readme.txt", "cover.pdf", "notes.html", "game.sav", "game"] {
        let got = identify_path(&format!("/roms/XBOX/{name}"));
        assert_eq!((got.system, got.reason, got.confidence), (None, Reason::Unknown, Confidence::None), "{name}");
    }
    // Archives and playlists are held by any system's folder.
    assert_eq!(identify_path("/roms/NES/game.zip").system, Some(System::Nes));
    assert_eq!(identify_path("/roms/PSX/game.m3u").system, Some(System::Psx));
}

// ---- extensions

#[test]
fn an_extension_one_system_uses_gives_that_system() {
    let got = identify_path("/somewhere/Game.GBA");
    assert_eq!((got.system, got.reason, got.confidence), (Some(System::Gba), Reason::ExtensionUnique, Confidence::Low));
    assert_eq!(identify_path("g.nsp").system, Some(System::Switch));
    assert_eq!(identify_path("g.xiso").system, Some(System::Xbox));
    assert_eq!(identify_path("g.vpk").system, Some(System::Vita));
    assert_eq!(identify_path("g.rpx").system, Some(System::WiiU));
}

#[test]
fn a_shared_extension_without_a_folder_or_header_is_ambiguous_with_its_candidates() {
    let got = identify_path("/roms/game.iso");
    assert_eq!((got.system, got.reason, got.confidence), (None, Reason::Ambiguous, Confidence::None));
    for want in [System::Psx, System::Ps2, System::Xbox, System::GameCube, System::Wii, System::Psp] {
        assert!(got.candidates.contains(&want), "{want:?}");
    }
    assert!(!got.candidates.contains(&System::Gba));
    // An unreadable `.iso` the header cannot place stays ambiguous too.
    assert_eq!(of("/roms/game.iso", &[0u8; 100]).reason, Reason::Ambiguous);
    // Candidates only come with an ambiguous answer.
    assert!(identify_path("g.gba").candidates.is_empty());
}

#[test]
fn an_unknown_extension_is_not_a_game_file() {
    for name in ["a.xyz", "noext", ".hidden", "a.txt", "a.docx", "archive.zip"] {
        let got = identify_path(&format!("/roms/{name}"));
        assert_eq!((got.system, got.reason), (None, Reason::Unknown), "{name}");
    }
}

// ---- the table

#[test]
fn ids_are_unique_and_round_trip() {
    let mut seen = HashSet::new();
    for &system in System::ALL {
        assert!(seen.insert(system.id()), "{}", system.id());
        assert_eq!(System::from_id(system.id()), Some(system));
        assert!(!system.name().is_empty());
        assert!(system.id().chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit()), "{}", system.id());
    }
    assert_eq!(System::from_id("PSX"), Some(System::Psx));
    assert_eq!(System::from_id("nope"), None);
    assert_eq!(System::Xbox.id(), "xbox");
    assert_eq!(System::ThreeDs.id(), "3ds");
}

#[test]
fn every_extension_is_lower_case_and_every_folder_name_finds_its_own_system() {
    for &system in System::ALL {
        for ext in system.extensions() {
            assert_eq!(*ext, ext.to_ascii_lowercase());
            assert!(!ext.contains('.'));
        }
        // A folder named for the id or the name gives the system (the folder list holds files of any extension).
        for folder in [system.id(), system.name()] {
            let got = identify_path(&format!("/r/{folder}/g.zip"));
            assert_eq!(got.system, Some(system), "{folder}");
        }
    }
}

// ---- bounds

#[test]
fn a_huge_file_is_never_read_whole() {
    // (name, whether its header is read at all)
    let names = [
        ("g.iso", true),
        ("g.bin", true),
        ("g.img", true),
        ("g.rvz", true),
        ("g.3ds", true),
        ("g.nds", true),
        ("g.gba", true),
        ("g.sfc", true),
        ("g.zip", true),
        ("g.pbp", true),
        ("g.chd", false),
        ("g.cue", true),
    ];
    for (name, reads) in names {
        let mut huge = Huge { size: 8 << 30, read: 0, largest: 0 };
        let _ = identify(&mut huge, &format!("/roms/X/{name}"), &mut NoFiles);
        assert_eq!(huge.read > 0, reads, "{name}: read {} bytes", huge.read);
        assert!(huge.read <= 4 << 20, "{name}: read {} bytes", huge.read);
        assert!(huge.largest <= 2 << 20, "{name}: one read of {} bytes", huge.largest);
    }
}
