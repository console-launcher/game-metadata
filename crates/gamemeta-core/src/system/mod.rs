// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Which system a game file belongs to: its header, then the folders it sits in, then its extension.
//!
//! An extension alone is often not enough (`.iso` is a PlayStation, PlayStation 2, Xbox, GameCube, Wii or PSP disc), and a
//! folder can be named for the wrong system or hold files of another. So [`identify`] takes the strongest evidence first:
//!
//! 1. **Header** ([`Reason::Header`], [`Confidence::High`]): what the file itself proves. An Xbox `default.xbe` or XDVDFS
//!    image, a PlayStation `SYSTEM.CNF` (`BOOT` is a PlayStation, `BOOT2` a PlayStation 2), a PSP or PS3 `PARAM.SFO`, a GameCube
//!    or Wii disc magic, a Saturn, Sega CD or Dreamcast disc, and every cartridge, DS, 3DS, Wii and Vita format the readers know.
//! 2. **Folder** ([`Reason::Folder`], [`Confidence::Medium`]): the nearest folder whose name stands for a system (`XBOX`, `PSX`,
//!    `ps1`, `n3ds`, `Sony - PlayStation 2`; case and punctuation do not matter), when that system holds files of the file's
//!    extension.
//! 3. **Extension** ([`Reason::ExtensionUnique`], [`Confidence::Low`]): an extension only one system uses.
//!
//! Anything else is [`Reason::Ambiguous`] with the [`candidates`](Identity::candidates) that share the extension, or
//! [`Reason::Unknown`] for a file that is not a game file at all (`readme.txt`).
//!
//! Only bounded reads are made (a few KB at the start, the directory of an ISO 9660 or XDVDFS volume, one small file inside it);
//! a source that fails or is empty gives no header, and the folder and extension decide.
//!
//! ```
//! use gamemeta_core::{SliceSource, ids::NoFiles, system::{identify, Reason, System}};
//! let id = identify(&mut SliceSource::new(&[]), "/roms/XBOX/game.iso", &mut NoFiles);
//! assert_eq!((id.system, id.reason), (Some(System::Xbox), Reason::Folder));
//! ```

mod header;
mod table;

use alloc::string::String;
use alloc::vec::Vec;

pub use table::System;

use crate::ByteSource;
use crate::ids::{NoFiles, Opener};

/// How sure [`identify`] is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Confidence {
    /// No system was chosen.
    None,
    /// Only the extension points at it.
    Low,
    /// A folder is named for it.
    Medium,
    /// The file's own header proves it.
    High,
}

/// What decided the system.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Reason {
    /// The file's header.
    Header,
    /// A folder in its path is named for the system.
    Folder,
    /// Only one system uses the extension.
    ExtensionUnique,
    /// Several systems use the extension and nothing else decides: see [`Identity::candidates`].
    Ambiguous,
    /// Not a game file of any system (an unknown or excluded extension).
    Unknown,
}

impl Reason {
    /// A stable name for logs and bindings: `header`, `folder`, `extension_unique`, `ambiguous`, `unknown`.
    pub fn as_str(self) -> &'static str {
        match self {
            Reason::Header => "header",
            Reason::Folder => "folder",
            Reason::ExtensionUnique => "extension_unique",
            Reason::Ambiguous => "ambiguous",
            Reason::Unknown => "unknown",
        }
    }
}

/// The system of a game file, how sure that is and why.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Identity {
    /// The system, or `None` when [`Reason::Ambiguous`] or [`Reason::Unknown`].
    pub system: Option<System>,
    /// How sure.
    pub confidence: Confidence,
    /// What decided it.
    pub reason: Reason,
    /// The systems that share the extension, when [`Reason::Ambiguous`]; otherwise empty.
    pub candidates: Vec<System>,
}

/// Extensions of files that never hold a game, and that a folder named for a system does not make one.
const EXCLUDED: [&str; 5] = ["txt", "pdf", "html", "doc", "docx"];
/// Containers and playlists any system's folder may hold.
const CONTAINERS: [&str; 5] = ["zip", "7z", "rar", "gz", "m3u"];

/// The system of the file `path` (folders separated by `/` or `\`), whose bytes are `source`; `opener` finds the files beside it
/// (the track a `.cue` names).
pub fn identify<S: ByteSource + ?Sized>(source: &mut S, path: &str, opener: &mut dyn Opener) -> Identity {
    let mut parts = path.rsplit(['/', '\\']);
    let file_name = parts.next().unwrap_or("");
    let ext = file_name.rsplit_once('.').map_or(String::new(), |(_, e)| e.to_ascii_lowercase());
    if !is_game_extension(&ext) {
        return decided(None, Reason::Unknown, Vec::new());
    }
    if let Some(system) = header::of(source, file_name, &ext, opener) {
        return decided(Some(system), Reason::Header, Vec::new());
    }
    for folder in parts {
        if let Some(system) = system_named(folder).filter(|s| holds(*s, &ext)) {
            return decided(Some(system), Reason::Folder, Vec::new());
        }
    }
    let sharing: Vec<System> =
        System::ALL.iter().copied().filter(|s| s.row().extensions.contains(&ext.as_str())).collect();
    match sharing.as_slice() {
        [] => decided(None, Reason::Unknown, Vec::new()),
        [only] => decided(Some(*only), Reason::ExtensionUnique, Vec::new()),
        _ => decided(None, Reason::Ambiguous, sharing),
    }
}

/// What a folder search needs of one row of the system table.
#[derive(Debug)]
pub(crate) struct RowView {
    /// The system's id.
    pub id: &'static str,
    /// Every name a folder may carry for it: id, name and aliases (raw, not yet normalized).
    pub folder_names: Vec<&'static str>,
    /// The extensions that point at the system.
    pub extensions: &'static [&'static str],
    /// The extra extensions its folder may hold.
    pub also: &'static [&'static str],
}

/// The table, one view per system in table order.
pub(crate) fn rows() -> Vec<RowView> {
    System::ALL
        .iter()
        .map(|s| {
            let row = s.row();
            RowView {
                id: row.id,
                folder_names: [row.id, row.name].into_iter().chain(row.aliases.iter().copied()).collect(),
                extensions: row.extensions,
                also: row.also,
            }
        })
        .collect()
}

/// Whether `ext` is an archive or a playlist, which any system's folder may hold.
pub(crate) fn is_container(ext: &str) -> bool {
    CONTAINERS.contains(&ext)
}

/// A folder or system name as compared: letters and digits only, lower case.
pub(crate) fn normalize(name: &str) -> String {
    name.chars().filter(|c| c.is_alphanumeric()).flat_map(char::to_lowercase).collect()
}

/// [`identify`] without a header: the folders and the extension only (a listing of names, before any file is opened).
pub fn identify_path(path: &str) -> Identity {
    identify(&mut crate::SliceSource::new(&[]), path, &mut NoFiles)
}

fn decided(system: Option<System>, reason: Reason, candidates: Vec<System>) -> Identity {
    let confidence = match (system, reason) {
        (None, _) => Confidence::None,
        (Some(_), Reason::Header) => Confidence::High,
        (Some(_), Reason::Folder) => Confidence::Medium,
        (Some(_), _) => Confidence::Low,
    };
    Identity { system, confidence, reason, candidates }
}

/// Whether some system uses files with this extension (or it is an archive or a playlist), and it is no document.
fn is_game_extension(ext: &str) -> bool {
    !ext.is_empty()
        && !EXCLUDED.contains(&ext)
        && (CONTAINERS.contains(&ext)
            || System::ALL.iter().any(|s| s.row().extensions.contains(&ext) || s.row().also.contains(&ext)))
}

/// Whether the folder of `system` holds files with this extension.
fn holds(system: System, ext: &str) -> bool {
    let row = system.row();
    row.extensions.is_empty() || row.extensions.contains(&ext) || row.also.contains(&ext) || CONTAINERS.contains(&ext)
}

/// The system a folder name stands for: its id, its name or an alias, with case and punctuation ignored.
fn system_named(folder: &str) -> Option<System> {
    let wanted: String = folder.chars().filter(|c| c.is_alphanumeric()).flat_map(char::to_lowercase).collect();
    if wanted.is_empty() {
        return None;
    }
    System::ALL.iter().copied().find(|s| {
        let row = s.row();
        [row.id, row.name].into_iter().chain(row.aliases.iter().copied()).any(|name| same_name(name, &wanted))
    })
}

/// Whether `name`, with case and punctuation ignored, is `wanted` (already normalized).
fn same_name(name: &str, wanted: &str) -> bool {
    name.chars().filter(|c| c.is_alphanumeric()).flat_map(char::to_lowercase).eq(wanted.chars())
}
