// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! The certificate of an Xbox `default.xbe`: title id, title name, region and version. It is read from a bare `.xbe` header, or
//! from the `default.xbe` inside a disc image in the Xbox's own file system (XDVDFS, the "xiso"), found by walking the root
//! directory. A trimmed image starts the file system at 0; a full dump keeps it at the game partition (`0x0FD90000`).
//! Only the volume descriptor, the root directory (at most 64 KiB) and the first [`HEADER_BYTES`] of the executable are read.

use alloc::collections::BTreeSet;
use alloc::string::String;
use alloc::vec::Vec;

use super::disc_id::{DiscIdRefusal, DiscRegion, HEADER_BYTES};
use super::{get, get_upto};
use crate::ByteSource;

const XBE_BASE_AT: usize = 0x104;
const XBE_CERT_AT: usize = 0x118;
const CERT_TITLE_ID: usize = 0x08;
const CERT_TITLE_NAME: usize = 0x0C;
const CERT_TITLE_UNITS: usize = 40;
const CERT_REGION: usize = 0xA0;
const CERT_VERSION: usize = 0xAC;
/// What the certificate needs, from its start.
const CERT_LEN: usize = CERT_VERSION + 4;

const SECTOR: u64 = 2048;
const VOLUME_AT: u64 = 32 * SECTOR;
const MAGIC: &[u8; 20] = b"MICROSOFT*XBOX*MEDIA";
/// Where an image keeps the file system: at 0 (trimmed) or at the game partition of a full dump.
const PARTITIONS: [u64; 2] = [0, 0x0FD9_0000];
const MAX_DIR_BYTES: u64 = 64 * 1024;
const MAX_ENTRIES: usize = 4096;
const DEFAULT_XBE: &str = "default.xbe";
const DIRECTORY: u8 = 0x10;

/// What the certificate of a `default.xbe` says.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Certificate {
    /// The title id, eight upper-case hex digits.
    pub title_id: String,
    /// The title name (UTF-16 in the file), up to its first NUL and trimmed; `None` when blank.
    pub title: Option<String>,
    /// The sales region of the game-region word (NTSC-U, NTSC-J or PAL); `Unknown` for anything else.
    pub region: DiscRegion,
    /// The certificate's version word.
    pub version: u32,
}

fn u32le(h: &[u8], at: usize) -> Option<u32> {
    h.get(at..at + 4).map(|s| u32::from_le_bytes([s[0], s[1], s[2], s[3]]))
}

fn u16le(h: &[u8], at: usize) -> Option<u16> {
    h.get(at..at + 2).map(|s| u16::from_le_bytes([s[0], s[1]]))
}

/// The certificate in the header of an XBE (`XBEH`; 2048 bytes are enough), or why there is none.
pub(super) fn parse(h: &[u8]) -> Result<Certificate, DiscIdRefusal> {
    if h.len() < XBE_CERT_AT + 4 {
        return Err(DiscIdRefusal::TooShort);
    }
    let (Some(cert_va), Some(base)) = (u32le(h, XBE_CERT_AT), u32le(h, XBE_BASE_AT)) else {
        return Err(DiscIdRefusal::TooShort);
    };
    let cert = i64::from(cert_va) - i64::from(base);
    if cert < 0 {
        return Err(DiscIdRefusal::Unreadable);
    }
    let cert = cert as usize;
    if cert + CERT_LEN > h.len() {
        return Err(DiscIdRefusal::TooShort);
    }
    let title_id = u32le(h, cert + CERT_TITLE_ID).unwrap_or(0);
    let region = match u32le(h, cert + CERT_REGION).unwrap_or(0) & 7 {
        1 => DiscRegion::NtscU,
        2 => DiscRegion::NtscJ,
        4 => DiscRegion::Pal,
        _ => DiscRegion::Unknown,
    };
    Ok(Certificate {
        title_id: alloc::format!("{title_id:08X}"),
        title: title_name(&h[cert + CERT_TITLE_NAME..cert + CERT_TITLE_NAME + 2 * CERT_TITLE_UNITS]),
        region,
        version: u32le(h, cert + CERT_VERSION).unwrap_or(0),
    })
}

fn title_name(utf16le: &[u8]) -> Option<String> {
    let units = utf16le.chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).take_while(|&u| u != 0);
    let text: String = char::decode_utf16(units).map(|c| c.unwrap_or(char::REPLACEMENT_CHARACTER)).collect();
    let text = text.trim();
    (!text.is_empty()).then(|| String::from(text))
}

/// The certificate in an XBE header (the first [`HEADER_BYTES`] of a `default.xbe`); `None` for anything else, or a header too
/// short to hold the certificate.
pub fn xbe_certificate(header: &[u8]) -> Option<Certificate> {
    if !header.starts_with(b"XBEH") {
        return None;
    }
    parse(header).ok()
}

/// The certificate of `source`: a bare `default.xbe`, or an Xbox disc image (XDVDFS) holding one in its root directory.
pub fn certificate_of<S: ByteSource + ?Sized>(source: &mut S) -> Option<Certificate> {
    let head = get_upto(source, 0, HEADER_BYTES as u64)?;
    if head.starts_with(b"XBEH") {
        return xbe_certificate(&head);
    }
    PARTITIONS.iter().find_map(|&base| xiso_certificate(source, base))
}

fn xiso_certificate<S: ByteSource + ?Sized>(source: &mut S, base: u64) -> Option<Certificate> {
    let volume = get(source, base + VOLUME_AT, 0x20)?;
    if !volume.starts_with(MAGIC) {
        return None;
    }
    let root = u64::from(u32le(&volume, 0x14)?);
    let root_size = u64::from(u32le(&volume, 0x18)?).min(MAX_DIR_BYTES);
    let dir = get_upto(source, base.checked_add(root.checked_mul(SECTOR)?)?, root_size)?;
    let (sector, size) = find_default_xbe(&dir)?;
    let at = base.checked_add(u64::from(sector).checked_mul(SECTOR)?)?;
    let header = get_upto(source, at, u64::from(size).min(HEADER_BYTES as u64))?;
    xbe_certificate(&header)
}

/// The start sector and size of `default.xbe` in a root directory: its entries form a binary tree (left and right links in
/// 4-byte units); the whole tree is walked, bounded, so a file that is mis-ordered or loops still ends.
fn find_default_xbe(dir: &[u8]) -> Option<(u32, u32)> {
    let mut todo: Vec<usize> = alloc::vec![0];
    let mut seen = BTreeSet::new();
    while let Some(at) = todo.pop() {
        if seen.len() >= MAX_ENTRIES || !seen.insert(at) {
            continue;
        }
        let (left, right) = (u16le(dir, at)?, u16le(dir, at + 2)?);
        let (sector, size) = (u32le(dir, at + 4)?, u32le(dir, at + 8)?);
        if left == 0xFFFF && right == 0xFFFF && sector == u32::MAX {
            continue; // padding up to the end of the sector
        }
        let (attributes, name_len) = (*dir.get(at + 12)?, usize::from(*dir.get(at + 13)?));
        let name = dir.get(at + 14..at + 14 + name_len)?;
        if attributes & DIRECTORY == 0 && name.eq_ignore_ascii_case(DEFAULT_XBE.as_bytes()) {
            return Some((sector, size));
        }
        for link in [left, right] {
            if link != 0 && link != 0xFFFF {
                todo.push(usize::from(link) * 4);
            }
        }
    }
    None
}
