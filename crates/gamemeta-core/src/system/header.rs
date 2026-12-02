// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! The system a file's own bytes prove. Every read is small: the first sectors, the directory of the disc volume and one small
//! file in it, or whatever the format's reader takes (a header, a zip's central directory).

use super::System;
use crate::ids::iso9660::{self, Layout};
use crate::ids::playstation::{self, Console};
use crate::ids::{DiscIdResult, DiscSystem, Opener, disc_id_of, psp, xbox};
use crate::{ByteSource, Platform};

/// How far into a sector the Sega disc names sit.
const SEGA_NAME: usize = 16;

/// The system `source`, a file with the extension `ext` (lower case) called `file_name`, proves it belongs to.
pub(super) fn of<S: ByteSource + ?Sized>(
    source: &mut S,
    file_name: &str,
    ext: &str,
    opener: &mut dyn Opener,
) -> Option<System> {
    match ext {
        // A sheet names its tracks; the first data track is the disc's volume.
        "cue" => disc(&mut *playstation::first_data_track(source, opener)?.0),
        "xbe" => xbox::certificate_of(source).map(|_| System::Xbox),
        // A CHD holds only a hash in its header.
        "chd" => None,
        "iso" | "xiso" | "img" | "mdf" => disc(source),
        // A `.bin` is a disc track, or a Genesis (or other cartridge) ROM.
        "bin" => disc(source).or_else(|| format(source, file_name)),
        _ => format(source, file_name),
    }
}

/// The system of a disc image, a plain one (`.iso`) or raw 2352-byte sectors (`.bin`).
fn disc<S: ByteSource + ?Sized>(source: &mut S) -> Option<System> {
    if let DiscIdResult::Ok { system, .. } = disc_id_of(source) {
        return Some(match system {
            DiscSystem::GameCube => System::GameCube,
            DiscSystem::Wii => System::Wii,
            DiscSystem::Xbox => System::Xbox,
        });
    }
    if xbox::certificate_of(source).is_some() {
        return Some(System::Xbox);
    }
    let layout = iso9660::layout_of(source);
    if let Some(console) = playstation::console(source, layout) {
        return Some(if console == Console::Two { System::Ps2 } else { System::Psx });
    }
    if psp::sfo_file(source, layout).is_some() {
        return Some(System::Psp);
    }
    if iso9660::locate(source, layout, "PS3_GAME/PARAM.SFO").is_some() {
        return Some(System::Ps3);
    }
    sega_disc(source, layout)
}

/// A Saturn, Sega CD or Dreamcast disc: its first sector of data starts with the system name.
fn sega_disc<S: ByteSource + ?Sized>(source: &mut S, layout: Layout) -> Option<System> {
    let start = match layout {
        Layout::Plain => 0,
        Layout::Raw { head } => head,
    };
    if source.size() < start + SEGA_NAME as u64 {
        return None;
    }
    let mut name = [0u8; SEGA_NAME];
    source.read_at(start, &mut name).ok()?;
    match &name {
        b"SEGA SEGASATURN " => Some(System::Saturn),
        b"SEGADISCSYSTEM  " => Some(System::SegaCd),
        b"SEGA SEGAKATANA " => Some(System::Dreamcast),
        _ => None,
    }
}

/// The system of a file the format readers open (a cartridge, a DS or 3DS file, a Wii or Vita package, a zip of a ROM), by the
/// platform they report.
fn format<S: ByteSource + ?Sized>(source: &mut S, file_name: &str) -> Option<System> {
    system_of(crate::read(source, file_name)?.platform)
}

fn system_of(platform: Platform) -> Option<System> {
    Some(match platform {
        Platform::Ds => System::Nds,
        Platform::Dsi => System::Ndsi,
        Platform::ThreeDs => System::ThreeDs,
        Platform::GameCube => System::GameCube,
        Platform::Wii => System::Wii,
        Platform::WiiU => System::WiiU,
        Platform::GameBoy => System::Gb,
        Platform::GameBoyColor => System::Gbc,
        Platform::GameBoyAdvance => System::Gba,
        Platform::Nintendo64 => System::N64,
        Platform::Snes => System::Snes,
        Platform::Nes => System::Nes,
        Platform::MegaDrive => System::MegaDrive,
        Platform::Sega32x => System::Sega32x,
        Platform::MasterSystem => System::MasterSystem,
        Platform::GameGear => System::GameGear,
        Platform::Psp => System::Psp,
        Platform::Ps3 => System::Ps3,
        Platform::Vita => System::Vita,
    })
}
