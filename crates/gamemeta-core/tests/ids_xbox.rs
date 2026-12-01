// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! The Xbox title name, region and version from an XBE certificate, for a bare `default.xbe` and for a disc image (XDVDFS, also
//! called an xiso) that holds one. All images are built in code: made-up ids and names.

use gamemeta_core::ids::{self, DiscRegion, Ids, xbox};
use gamemeta_core::{ByteSource, ReadError, SliceSource};
use gamemeta_fixtures::ids as fx;

fn read(name: &str, bytes: &[u8]) -> Option<Ids> {
    ids::read(&mut SliceSource::new(bytes), name)
}

/// The image at `base` inside a larger, zero-filled source (how a full disc dump holds the game partition).
struct At {
    base: u64,
    bytes: Vec<u8>,
}

impl ByteSource for At {
    fn size(&self) -> u64 {
        self.base + self.bytes.len() as u64
    }

    fn read_at(&mut self, offset: u64, buf: &mut [u8]) -> Result<(), ReadError> {
        if offset + buf.len() as u64 > self.size() {
            return Err(ReadError::OutOfRange);
        }
        for (i, out) in buf.iter_mut().enumerate() {
            let at = offset + i as u64;
            *out = at.checked_sub(self.base).map_or(0, |k| self.bytes.get(k as usize).copied().unwrap_or(0));
        }
        Ok(())
    }
}

#[test]
fn a_bare_xbe_gives_its_title_name_and_id() {
    let xbe = fx::xbe_titled(0x4D53_0004, 1, "Test Game: Made Up", 3);
    let ids = read("default.xbe", &xbe).expect("ids");
    assert_eq!(ids.xbox_id.as_deref(), Some("4D530004"));
    assert_eq!(ids.xbox_title.as_deref(), Some("Test Game: Made Up"));
}

#[test]
fn the_certificate_gives_region_and_version() {
    let cert = xbox::xbe_certificate(&fx::xbe_titled(0x4D53_0004, 4, "Pal Game", 0x0102)).expect("certificate");
    assert_eq!(
        (cert.title_id.as_str(), cert.title.as_deref(), cert.region, cert.version),
        ("4D530004", Some("Pal Game"), DiscRegion::Pal, 0x0102)
    );
}

#[test]
fn an_xbe_with_a_blank_title_has_an_id_and_no_title() {
    let ids = read("default.xbe", &fx::sample_xbe()).expect("ids");
    assert_eq!((ids.xbox_id.as_deref(), ids.xbox_title), (Some("4D530004"), None));
}

#[test]
fn a_title_ends_at_its_first_nul_and_is_trimmed() {
    let ids = read("default.xbe", &fx::xbe_titled(1, 1, "  Short\u{0}Hidden", 0)).expect("ids");
    assert_eq!(ids.xbox_title.as_deref(), Some("Short"));
}

#[test]
fn an_xiso_gives_the_title_of_its_default_xbe() {
    let xbe = fx::xbe_titled(0x4D53_0004, 1, "Halo-Shaped Title", 1);
    let image = fx::xiso(&[("media", b"x"), ("Default.xbe", &xbe), ("zzz.bin", &[7u8; 5000])]);
    let ids = read("game.iso", &image).expect("ids");
    assert_eq!(ids.xbox_id.as_deref(), Some("4D530004"));
    assert_eq!(ids.xbox_title.as_deref(), Some("Halo-Shaped Title"));
}

#[test]
fn an_xiso_inside_a_full_dump_is_found_at_the_game_partition() {
    let xbe = fx::xbe_titled(0x4D53_0004, 2, "Full Dump", 1);
    for base in [0u64, 0x0FD9_0000] {
        let mut source = At { base, bytes: fx::xiso(&[("default.xbe", &xbe)]) };
        let cert = xbox::certificate_of(&mut source).expect("certificate");
        assert_eq!((cert.title.as_deref(), cert.region), (Some("Full Dump"), DiscRegion::NtscJ), "base {base:#x}");
    }
}

#[test]
fn an_xiso_without_a_default_xbe_gives_nothing() {
    let image = fx::xiso(&[("readme.txt", b"hello"), ("other.xbe", &fx::sample_xbe())]);
    assert_eq!(read("game.iso", &image), None);
}

#[test]
fn a_truncated_xbe_or_xiso_gives_none() {
    let xbe = fx::xbe_titled(0x4D53_0004, 1, "Cut Short", 1);
    for len in [0, 4, 0x100, 0x178, 0x178 + 0x40] {
        let got = read("default.xbe", &xbe[..len]);
        assert!(got.as_ref().is_none_or(|i| i.xbox_title.is_none()), "xbe cut at {len}");
    }
    let image = fx::xiso(&[("default.xbe", &xbe)]);
    for len in [0, 0x10000, 0x10010, 0x10800, 0x10810, 33 * 2048 + 20, 35 * 2048, 35 * 2048 + 0x100] {
        assert_eq!(read("game.iso", &image[..len.min(image.len())]), None, "iso cut at {len}");
    }
}

#[test]
fn a_hostile_directory_ends_without_a_loop_or_a_huge_read() {
    let xbe = fx::xbe_titled(0x4D53_0004, 1, "Loop", 1);
    let mut image = fx::xiso(&[("a.bin", b"a"), ("default.xbe", &xbe)]);
    // The first entry's right link points at itself; the root size claims 4 GiB.
    image[33 * 2048 + 2..33 * 2048 + 4].copy_from_slice(&0u16.to_le_bytes());
    image[33 * 2048..33 * 2048 + 2].copy_from_slice(&0u16.to_le_bytes());
    image[32 * 2048 + 0x18..32 * 2048 + 0x1C].copy_from_slice(&u32::MAX.to_le_bytes());
    let _ = read("game.iso", &image);
    // A file whose size claims 4 GiB.
    let mut image = fx::xiso(&[("default.xbe", &xbe)]);
    image[33 * 2048 + 8..33 * 2048 + 12].copy_from_slice(&u32::MAX.to_le_bytes());
    let _ = read("game.iso", &image);
}
