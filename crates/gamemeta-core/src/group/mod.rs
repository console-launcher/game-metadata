// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Which files of a library make one game, and which one a player opens.
//!
//! A disc is several files (a `.cue` and its `.bin` tracks, a `.gdi` and its tracks, a CloneCD `.ccd`/`.img`/`.sub`), a game of
//! several discs is a playlist (`.m3u`) or just `Disc 1`, `Disc 2` files, and some games are a folder (an Xbox `default.xbe` with
//! its media, a Wii U `code/*.rpx` beside `meta` and `content`). [`group`] turns a list of file names into one [`Entry`] per game:
//! the file to launch, the files that are only parts of it (never entries of their own), and for a game of several discs the
//! launch file of each, in order.
//!
//! The caller owns all I/O: it passes the names and a reader for the small text files (`.cue`, `.gdi`, `.m3u`), which are read
//! only when a name asks for it.

use alloc::collections::BTreeMap;
use alloc::string::{String, ToString};
use alloc::vec::Vec;

/// How an [`Entry`] is made of files.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Kind {
    /// One file (a ROM, a `.chd`, an `.iso`, a `.bin` no sheet names).
    Single,
    /// A `.cue` sheet and the tracks it names.
    Cue,
    /// A `.gdi` sheet and the tracks it names.
    Gdi,
    /// A CloneCD `.ccd` with its `.img` and `.sub`, or an Alcohol `.mds` with its `.mdf`.
    Image,
    /// A playlist (`.m3u`) and the discs it lists.
    Playlist,
    /// `Disc 1`, `Disc 2` ... files of one title that no playlist ties together.
    DiscSet,
    /// A game kept as a folder (Xbox `default.xbe`, Wii U `code/*.rpx`, PS3 `USRDIR/EBOOT.BIN`).
    Folder,
}

/// One game: what to open and what belongs to it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    /// The name (as given, with its folders) of the file a player opens: the sheet, the playlist, disc 1, the executable.
    pub launch: String,
    /// How the entry is made.
    pub kind: Kind,
    /// The other files of the game: tracks, later discs, a folder's contents. Never listed as games of their own.
    pub members: Vec<String>,
    /// For a game of several discs, the launch file of each in play order (the playlist's lines, or the disc files); empty otherwise.
    pub discs: Vec<String>,
}

/// Groups `names` (file names, or paths relative to the library with `/`) into games. Every name appears exactly once, as an
/// entry's launch file or one of its members, except the macOS `._name` sidecars, which appear nowhere. Entries come in the order
/// of their launch files in `names`. `read` returns the bytes of a small text file by name (`None` when unreadable: its sheet then
/// names nothing).
pub fn group(names: &[&str], read: &mut dyn FnMut(&str) -> Option<Vec<u8>>) -> Vec<Entry> {
    Grouper::new(names).run(read)
}

/// One game under construction, by index into the names.
struct Unit {
    launch: usize,
    kind: Kind,
    members: Vec<usize>,
    discs: Vec<usize>,
}

struct Grouper<'a> {
    names: &'a [&'a str],
    /// Lower-case name to its index (the first of that spelling).
    by_lower: BTreeMap<String, usize>,
    units: Vec<Unit>,
    /// The unit a name is a member of or the launch file of.
    owner: Vec<Option<usize>>,
    /// Sidecars: in no unit at all.
    skipped: Vec<bool>,
}

impl<'a> Grouper<'a> {
    fn new(names: &'a [&'a str]) -> Self {
        let skipped: Vec<bool> = names.iter().map(|n| base(n).starts_with("._")).collect();
        let mut by_lower = BTreeMap::new();
        for (i, n) in names.iter().enumerate() {
            if !skipped[i] {
                by_lower.entry(n.to_lowercase()).or_insert(i);
            }
        }
        Grouper { names, by_lower, units: Vec::new(), owner: alloc::vec![None; names.len()], skipped }
    }

    fn free(&self, i: usize) -> bool {
        !self.skipped[i] && self.owner[i].is_none()
    }

    fn lookup(&self, dir: &str, reference: &str) -> Option<usize> {
        let path = join(dir, reference)?;
        self.by_lower.get(&path.to_lowercase()).copied()
    }

    fn new_unit(&mut self, launch: usize, kind: Kind) -> usize {
        let u = self.units.len();
        self.units.push(Unit { launch, kind, members: Vec::new(), discs: Vec::new() });
        self.owner[launch] = Some(u);
        u
    }

    fn adopt(&mut self, unit: usize, member: usize) {
        if self.free(member) {
            self.owner[member] = Some(unit);
            self.units[unit].members.push(member);
        }
    }

    fn run(mut self, read: &mut dyn FnMut(&str) -> Option<Vec<u8>>) -> Vec<Entry> {
        self.folders();
        self.sheets(read);
        self.images();
        self.playlists(read);
        // every name left over is a game of its own
        for i in 0..self.names.len() {
            if self.free(i) {
                self.new_unit(i, Kind::Single);
            }
        }
        self.disc_sets();
        // a unit another took over (a playlist's disc) no longer owns its launch file
        let mut live: Vec<&Unit> =
            self.units.iter().enumerate().filter(|(i, u)| self.owner[u.launch] == Some(*i)).map(|(_, u)| u).collect();
        live.sort_by_key(|u| u.launch);
        live.into_iter()
            .map(|u| Entry {
                launch: self.names[u.launch].into(),
                kind: u.kind,
                members: u.members.iter().map(|&m| self.names[m].into()).collect(),
                discs: u.discs.iter().map(|&d| self.names[d].into()).collect(),
            })
            .collect()
    }

    /// Games kept as folders: everything under the folder that holds the marker file is that game's.
    fn folders(&mut self) {
        for i in 0..self.names.len() {
            if !self.free(i) {
                continue;
            }
            let Some(root) = folder_root(self.names[i]) else { continue };
            let prefix = alloc::format!("{}/", root.to_lowercase());
            let u = self.new_unit(i, Kind::Folder);
            for j in 0..self.names.len() {
                if j != i && self.names[j].to_lowercase().starts_with(&prefix) {
                    self.adopt(u, j);
                }
            }
        }
    }

    /// `.cue` and `.gdi` sheets and the tracks they name, in the sheet's folder.
    fn sheets(&mut self, read: &mut dyn FnMut(&str) -> Option<Vec<u8>>) {
        for i in 0..self.names.len() {
            let kind = match ext(self.names[i]).as_str() {
                "cue" => Kind::Cue,
                "gdi" => Kind::Gdi,
                _ => continue,
            };
            if !self.free(i) {
                continue;
            }
            let u = self.new_unit(i, kind);
            let text = read(self.names[i]).map(|b| String::from_utf8_lossy(&b).into_owned()).unwrap_or_default();
            let refs = if kind == Kind::Cue { cue_files(&text) } else { gdi_files(&text) };
            let dir = dir_of(self.names[i]);
            for r in refs {
                if let Some(t) = self.lookup(dir, &r) {
                    self.adopt(u, t);
                }
            }
        }
    }

    /// CloneCD and Alcohol images: the descriptor with the files of its stem.
    fn images(&mut self) {
        for i in 0..self.names.len() {
            let parts: &[&str] = match ext(self.names[i]).as_str() {
                "ccd" => &["img", "sub"],
                "mds" => &["mdf"],
                _ => continue,
            };
            if !self.free(i) {
                continue;
            }
            let u = self.new_unit(i, Kind::Image);
            let stem = &self.names[i][..self.names[i].len() - 4];
            for part in parts {
                if let Some(&t) = self.by_lower.get(&alloc::format!("{}.{part}", stem.to_lowercase())) {
                    self.adopt(u, t);
                }
            }
        }
    }

    fn playlists(&mut self, read: &mut dyn FnMut(&str) -> Option<Vec<u8>>) {
        for i in 0..self.names.len() {
            if !matches!(ext(self.names[i]).as_str(), "m3u" | "m3u8") || !self.free(i) {
                continue;
            }
            let u = self.new_unit(i, Kind::Playlist);
            let mut seen = alloc::vec![i];
            self.fill_playlist(u, i, read, &mut seen);
        }
    }

    fn fill_playlist(
        &mut self,
        u: usize,
        file: usize,
        read: &mut dyn FnMut(&str) -> Option<Vec<u8>>,
        seen: &mut Vec<usize>,
    ) {
        let text = read(self.names[file]).map(|b| String::from_utf8_lossy(&b).into_owned()).unwrap_or_default();
        let dir = dir_of(self.names[file]).to_string();
        for line in text.lines() {
            let line = line.trim_start_matches('\u{feff}').trim();
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            let Some(t) = self.lookup(&dir, line) else { continue };
            if seen.contains(&t) {
                continue;
            }
            seen.push(t);
            if matches!(ext(self.names[t]).as_str(), "m3u" | "m3u8") {
                // a playlist of playlists lists the discs of both
                self.take(u, t);
                self.fill_playlist(u, t, read, seen);
                continue;
            }
            self.take(u, t);
            self.units[u].discs.push(t);
        }
    }

    /// Makes file `t` (and the unit it launched, if any) part of unit `u`.
    fn take(&mut self, u: usize, t: usize) {
        if self.skipped[t] || self.owner[t] == Some(u) && self.units[u].launch == t {
            return;
        }
        let previous = self.owner[t];
        if let Some(p) = previous.filter(|&p| p != u && self.units[p].launch == t) {
            let members = core::mem::take(&mut self.units[p].members);
            for m in members {
                self.owner[m] = Some(u);
                self.units[u].members.push(m);
            }
            self.owner[t] = Some(u);
            self.units[u].members.push(t);
        } else if previous.is_none() {
            self.owner[t] = Some(u);
            self.units[u].members.push(t);
        }
    }

    /// `Disc 1`, `Disc 2` files of one title that no playlist ties together.
    fn disc_sets(&mut self) {
        let mut sets: BTreeMap<(String, String), Vec<(u32, usize)>> = BTreeMap::new();
        for (u, unit) in self.units.iter().enumerate() {
            if self.owner[unit.launch] != Some(u) || matches!(unit.kind, Kind::Playlist | Kind::Folder | Kind::DiscSet)
            {
                continue;
            }
            let name = self.names[unit.launch];
            if let Some((number, key)) = disc_of(base(name)) {
                sets.entry((dir_of(name).to_lowercase(), key)).or_default().push((number, u));
            }
        }
        for (_, mut discs) in sets {
            discs.sort_unstable();
            if discs.len() < 2 || discs.windows(2).any(|w| w[0].0 == w[1].0) {
                continue;
            }
            let first = discs[0].1;
            let mut taken_members = Vec::new();
            let mut launches = Vec::new();
            for &(_, u) in &discs {
                launches.push(self.units[u].launch);
                if u != first {
                    taken_members.push(self.units[u].launch);
                    taken_members.extend(core::mem::take(&mut self.units[u].members));
                }
            }
            for &m in &taken_members {
                self.owner[m] = Some(first);
            }
            let unit = &mut self.units[first];
            unit.members.extend(taken_members);
            unit.discs = launches;
            unit.kind = Kind::DiscSet;
        }
    }
}

fn ext(name: &str) -> String {
    base(name).rsplit_once('.').map_or(String::new(), |(_, e)| e.to_ascii_lowercase())
}

fn base(name: &str) -> &str {
    name.rsplit_once('/').map_or(name, |(_, b)| b)
}

fn dir_of(name: &str) -> &str {
    name.rsplit_once('/').map_or("", |(d, _)| d)
}

/// `dir` and a path a sheet wrote (`\` or `/`, `./` and `../` allowed), as a name of the list.
fn join(dir: &str, reference: &str) -> Option<String> {
    let mut parts: Vec<&str> = dir.split('/').filter(|p| !p.is_empty()).collect();
    for step in reference.split(['/', '\\']) {
        match step {
            "" | "." => {}
            ".." => {
                parts.pop()?;
            }
            s => parts.push(s),
        }
    }
    Some(parts.join("/"))
}

/// The folder a marker file makes a game of: `Game/default.xbe` (Xbox), `Game/code/app.rpx` (Wii U), `Game/PS3_GAME/USRDIR/EBOOT.BIN`
/// (PlayStation 3). A marker with no folder above it is only a file.
fn folder_root(name: &str) -> Option<&str> {
    let lower = name.to_lowercase();
    let cut = |suffix: &str| lower.strip_suffix(suffix).map(|rest| &name[..rest.len()]).filter(|r| !r.is_empty());
    if let Some(root) = cut("/default.xbe") {
        return Some(root);
    }
    if lower.ends_with(".rpx") {
        let dir = dir_of(name);
        if base(dir).eq_ignore_ascii_case("code") {
            return Some(dir_of(dir)).filter(|r| !r.is_empty());
        }
    }
    cut("/ps3_game/usrdir/eboot.bin")
}

/// The files a cue sheet names (`FILE "a b.bin" BINARY`, `FILE a.bin BINARY`).
fn cue_files(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    for line in text.lines() {
        let t = line.trim_start_matches('\u{feff}').trim();
        let Some(head) = t.get(..4) else { continue };
        if !head.eq_ignore_ascii_case("file") {
            continue;
        }
        let rest = t[4..].trim_start();
        let name = match rest.strip_prefix('"') {
            Some(q) => q.split('"').next().unwrap_or(""),
            None => rest.split_whitespace().next().unwrap_or(""),
        };
        if !name.is_empty() && !out.iter().any(|o| o == name) {
            out.push(name.to_string());
        }
    }
    out
}

/// The files a GD-ROM sheet names: after the first line (the track count), `track lba type sector file offset`, the file quoted when it has spaces.
fn gdi_files(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    for line in text.lines().skip(1) {
        let t = line.trim();
        let mut fields = Vec::new();
        let mut rest = t;
        while !rest.is_empty() && fields.len() < 5 {
            rest = rest.trim_start();
            if let Some(q) = rest.strip_prefix('"') {
                let end = q.find('"').unwrap_or(q.len());
                fields.push(&q[..end]);
                rest = q.get(end + 1..).unwrap_or("");
            } else {
                let end = rest.find(char::is_whitespace).unwrap_or(rest.len());
                fields.push(&rest[..end]);
                rest = &rest[end..];
            }
        }
        if let Some(name) = fields.get(4).filter(|n| !n.is_empty()) {
            if !out.iter().any(|o| o == name) {
                out.push((*name).to_string());
            }
        }
    }
    out
}

/// The disc number in a file name (`Game (Disc 2 of 3).cue`, `Game CD2.chd`, `Game - Disk 1`) and the rest of the name, lower case and alphanumeric
/// only, as the key the discs of one title share. `None` when the name has no disc number.
fn disc_of(file: &str) -> Option<(u32, String)> {
    let stem = file.rsplit_once('.').map_or(file, |(s, _)| s);
    let lower = stem.to_lowercase();
    let bytes = lower.as_bytes();
    let mut at = 0;
    while at < bytes.len() {
        for word in ["disc", "disk", "cd"] {
            if !lower[at..].starts_with(word) || (at > 0 && bytes[at - 1].is_ascii_alphanumeric()) {
                continue;
            }
            let mut end = at + word.len();
            while end < bytes.len() && (bytes[end] == b' ' || bytes[end] == b'_') {
                end += 1;
            }
            let digits = bytes[end..].iter().take_while(|b| b.is_ascii_digit()).count();
            if digits == 0 || digits > 3 || bytes.get(end + digits).is_some_and(u8::is_ascii_alphanumeric) {
                continue;
            }
            let number: u32 = lower[end..end + digits].parse().ok()?;
            let mut stop = end + digits;
            // ` of 2`
            let tail = lower[stop..].trim_start();
            if let Some(after) = tail.strip_prefix("of") {
                let n = after.trim_start().bytes().take_while(u8::is_ascii_digit).count();
                if n > 0 && after.starts_with(' ') {
                    stop = lower.len() - after.trim_start().len() + n;
                }
            }
            let key: String =
                lower[..at].chars().chain(lower[stop..].chars()).filter(|c| c.is_alphanumeric()).collect();
            return Some((number, key));
        }
        at += lower[at..].chars().next().map_or(1, char::len_utf8);
    }
    None
}
