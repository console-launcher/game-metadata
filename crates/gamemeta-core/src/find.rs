// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Finding the folders that hold games on a disk, from directory listings the caller supplies. Read-only, no I/O of its own.
//!
//! A folder is a **game folder** when it holds a file whose extension only one system uses (`.gba`, `.nds`), or files with only
//! shared extensions (`.zip`, `.iso`, `.bin`) while it or a folder above it is named for a system that holds them (`PS2/Game One/`
//! with an `.iso` in it). Emulator data is excluded by evidence: folders named like emulator data (`bios`, `saves`, `states`,
//! `shaders`, `cores`) and hidden, Android per-app and media folders are not entered, a folder that is mostly saves, states or
//! shaders does not count, nor do the numbered content pieces of an extracted dump (`00000000.app`). A parent that holds two or more
//! game folders is offered as one library [`Root`]; otherwise the game folder itself is, which covers a user with a single
//! console's folder. A volume is never a root itself.
//!
//! The walk is a state machine, so the caller keeps its own threads: [`Walk::take_requests`] names the folders to list,
//! [`Walk::feed`] takes each listing (in any order, from one thread) and may name more, and [`Walk::finish`] gives the roots.
//! Listing a big folder through a storage layer is the cost, so a host with threads lists many at once; [`find`] is the serial
//! loop for a host with a plain lister. The same tree gives the same roots whatever the order the listings come in.
//!
//! The systems and their extensions and folder names are the table of [`crate::system`]; a caller adds more with [`Hint`]s
//! (a launcher's own platforms).
//!
//! ```
//! use gamemeta_core::find::{find, Listing, Options};
//! let mut lister = |dir: &str| match dir {
//!     "/sd" => Some(Listing { dirs: vec!["GBA".into()], files: vec![] }),
//!     "/sd/GBA" => Some(Listing { dirs: vec![], files: vec!["a.gba".into()] }),
//!     _ => None,
//! };
//! let roots = find(&["/sd"], &Options::default(), &mut lister);
//! assert_eq!(roots[0].path, "/sd/GBA");
//! assert_eq!(roots[0].systems, ["gba"]);
//! ```

use alloc::collections::{BTreeMap, BTreeSet};
use alloc::string::{String, ToString};
use alloc::vec::Vec;

use crate::system;

/// The default for [`Options::max_depth`]: volume children are depth 1, and a folder at depth 6 is listed but not entered.
pub const DEFAULT_MAX_DEPTH: usize = 6;
/// The default for [`Options::max_dirs`].
pub const DEFAULT_MAX_DIRS: usize = 100_000;

/// More evidence for the search: a system the caller knows, with the extensions its games use and the folder names that stand
/// for it. A hint whose `system` is the id of a table system adds to it; any other id is a new system.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Hint {
    /// The caller's key for the system, returned in [`Folder::system`] and [`Root::systems`].
    pub system: String,
    /// Extensions its games use (no dot, any case). Empty for a system with no extension of its own.
    pub extensions: Vec<String>,
    /// Folder names that stand for it (case and punctuation ignored).
    pub folders: Vec<String>,
}

/// How a search runs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Options {
    /// How deep below a volume folders are listed ([`DEFAULT_MAX_DEPTH`]).
    pub max_depth: usize,
    /// How many folders at most are listed in all ([`DEFAULT_MAX_DIRS`]): a stop for a volume of endless links or folders.
    /// Which folders are left out then depends on the order the listings arrive in.
    pub max_dirs: usize,
    /// Systems and names beyond the built-in table.
    pub hints: Vec<Hint>,
}

impl Default for Options {
    fn default() -> Self {
        Options { max_depth: DEFAULT_MAX_DEPTH, max_dirs: DEFAULT_MAX_DIRS, hints: Vec::new() }
    }
}

/// What one folder holds: the names (not paths) of its folders and of its other entries.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Listing {
    /// Sub-folder names.
    pub dirs: Vec<String>,
    /// File names.
    pub files: Vec<String>,
}

/// A game folder inside a [`Root`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Folder {
    /// Its path, as the lister was given it.
    pub path: String,
    /// The system it holds, when the evidence agrees on one: the system its files and the folders around it name.
    pub system: Option<String>,
}

/// A place to offer as a library: the direct children that hold games (the platform folders) and the systems they are.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Root {
    /// The root's path.
    pub path: String,
    /// The root itself or its direct children that hold games, sorted by path. Games nested deeper belong to the child.
    pub folders: Vec<Folder>,
    /// The distinct systems of [`Root::folders`], sorted.
    pub systems: Vec<String>,
}

/// Lists folders with `lister` (`None` for one that cannot be read) and gives the roots under `volumes`: the serial driver
/// of [`Walk`].
pub fn find(volumes: &[&str], options: &Options, lister: &mut dyn FnMut(&str) -> Option<Listing>) -> Vec<Root> {
    let mut walk = Walk::new(volumes, options);
    loop {
        let requests = walk.take_requests();
        if requests.is_empty() {
            break;
        }
        for dir in requests {
            let listing = lister(&dir);
            walk.feed(&dir, listing);
        }
    }
    walk.finish()
}

/// Folders never entered: Android's per-app storage and system media folders, and a volume's own bookkeeping.
const SKIPPED_NAMES: [&str; 14] = [
    "android",
    "dcim",
    "pictures",
    "movies",
    "music",
    "podcasts",
    "ringtones",
    "notifications",
    "alarms",
    "audiobooks",
    "recordings",
    "lost+found",
    "$recycle.bin",
    "system volume information",
];

/// Folders emulators fill with their own files, never a game library.
const EMULATOR_DATA_NAMES: [&str; 11] =
    ["bios", "system", "saves", "states", "savestates", "save", "cheats", "overlays", "cores", "config", "configs"];

/// Pictures, audio, video, packages, documents and dumps: some system may claim several of these, but a folder of them is never a
/// game library, so they are not evidence.
const NON_GAME_EXTENSIONS: [&str; 29] = [
    "png", "jpg", "jpeg", "gif", "webp", "bmp", "svg", "ico", "mp3", "ogg", "wav", "flac", "m4a", "mp4", "mkv", "avi",
    "webm", "apk", "xapk", "apks", "aab", "hprof", "xml", "json", "txt", "pdf", "html", "log", "csv",
];

/// More names of files that are never ROMs (not evidence, and not data either).
const IGNORED_EXTENSIONS: [&str; 5] = ["nomedia", "db", "tmp", "lnk", "doc"];

/// Files an emulator writes: saves, states, shaders, configs, libraries. A ROM-looking name beside many of these is not a ROM.
const DATA_EXTENSIONS: [&str; 14] =
    ["state", "srm", "sav", "glsl", "glslp", "slang", "slangp", "cfg", "opt", "so", "cht", "ini", "dll", "bak"];

/// Extensions one system lists but that are everywhere outside games (data, packages, certificates, fonts, hex dumps). They
/// count like a shared extension: only beside a folder named for a system.
const COMMON_EXTENSIONS: [&str; 18] = [
    "dat", "lst", "p", "hex", "wasm", "pak", "jar", "jad", "swf", "pdb", "prc", "st", "20", "40", "60", "a0", "b0",
    "lha",
];

/// A folder's files hold this many times more data than ROMs: not a game folder.
const DATA_DOMINANCE: usize = 2;

/// One system as the search knows it.
#[derive(Debug)]
struct Sys {
    id: String,
    extensions: BTreeSet<String>,
    also: BTreeSet<String>,
    /// A system that lists no extension at all (arcade, folder-only): its folder holds anything.
    any: bool,
}

impl Sys {
    /// Whether this system's folder holds files with `ext`.
    fn holds(&self, ext: &str) -> bool {
        self.any || self.extensions.contains(ext) || self.also.contains(ext) || system::is_container(ext)
    }
}

/// How well an extension names a system.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Kind {
    /// One system uses it.
    Unique(usize),
    /// Several do, or it is an archive, or it is too common to count alone.
    Shared,
    /// Not a ROM extension.
    Unknown,
}

/// The table plus the caller's hints, ready to classify extensions and folder names.
#[derive(Debug)]
struct Rules {
    systems: Vec<Sys>,
    by_extension: BTreeMap<String, Vec<usize>>,
    by_folder: BTreeMap<String, usize>,
}

impl Rules {
    fn new(hints: &[Hint]) -> Rules {
        let mut systems = Vec::new();
        let mut folders: Vec<(String, usize)> = Vec::new();
        for row in system::rows() {
            let index = systems.len();
            folders.extend(row.folder_names.iter().map(|n| (system::normalize(n), index)));
            systems.push(Sys {
                id: row.id.to_string(),
                extensions: row.extensions.iter().map(|e| e.to_string()).collect(),
                also: row.also.iter().map(|e| e.to_string()).collect(),
                any: row.extensions.is_empty(),
            });
        }
        for hint in hints {
            let existing = systems.iter().position(|s| s.id.eq_ignore_ascii_case(&hint.system));
            let index = existing.unwrap_or_else(|| {
                systems.push(Sys {
                    id: hint.system.clone(),
                    extensions: BTreeSet::new(),
                    also: BTreeSet::new(),
                    any: hint.extensions.is_empty(),
                });
                systems.len() - 1
            });
            systems[index]
                .extensions
                .extend(hint.extensions.iter().map(|e| e.trim_start_matches('.').to_ascii_lowercase()));
            folders.push((system::normalize(&hint.system), index));
            folders.extend(hint.folders.iter().map(|n| (system::normalize(n), index)));
        }
        let mut by_extension: BTreeMap<String, Vec<usize>> = BTreeMap::new();
        for (index, sys) in systems.iter().enumerate() {
            for ext in sys.extensions.iter().filter(|e| !e.is_empty()) {
                by_extension.entry(ext.clone()).or_default().push(index);
            }
        }
        let mut by_folder = BTreeMap::new();
        for (name, index) in folders.into_iter().filter(|(n, _)| !n.is_empty()) {
            by_folder.entry(name).or_insert(index);
        }
        Rules { systems, by_extension, by_folder }
    }

    fn kind(&self, ext: &str) -> Kind {
        if ext.is_empty() {
            return Kind::Unknown;
        }
        if system::is_container(ext) {
            return Kind::Shared;
        }
        match self.by_extension.get(ext).map(Vec::as_slice) {
            None | Some([]) => Kind::Unknown,
            Some([only]) if !COMMON_EXTENSIONS.contains(&ext) => Kind::Unique(*only),
            Some(_) => Kind::Shared,
        }
    }

    /// The system a folder name stands for.
    fn named(&self, folder: &str) -> Option<usize> {
        self.by_folder.get(&system::normalize(folder)).copied()
    }
}

/// A listing asked for and not yet answered.
#[derive(Debug, Clone, Copy)]
struct Job {
    depth: usize,
    volume: bool,
    /// The system the nearest folder named for one stands for, this folder included.
    context: Option<usize>,
}

/// A search in progress: see the [module](self).
#[derive(Debug)]
pub struct Walk {
    rules: Rules,
    max_depth: usize,
    max_dirs: usize,
    volumes: BTreeSet<String>,
    queued: Vec<String>,
    outstanding: BTreeMap<String, Job>,
    issued: usize,
    game_folders: BTreeMap<String, Option<String>>,
}

impl Walk {
    /// A search of `volumes` (the roots of mounted storage). Nothing is listed until the caller answers [`Walk::take_requests`].
    pub fn new(volumes: &[&str], options: &Options) -> Walk {
        let mut walk = Walk {
            rules: Rules::new(&options.hints),
            max_depth: options.max_depth,
            max_dirs: options.max_dirs,
            volumes: BTreeSet::new(),
            queued: Vec::new(),
            outstanding: BTreeMap::new(),
            issued: 0,
            game_folders: BTreeMap::new(),
        };
        for volume in volumes {
            let path = trim_end_slash(volume).to_string();
            if path.is_empty() || !walk.volumes.insert(path.clone()) {
                continue;
            }
            walk.request(path, Job { depth: 0, volume: true, context: None });
        }
        walk
    }

    fn request(&mut self, path: String, job: Job) {
        if self.issued >= self.max_dirs {
            return;
        }
        self.issued += 1;
        self.queued.push(path.clone());
        self.outstanding.insert(path, job);
    }

    /// The folders to list now, each handed out once. Empty when nothing is waiting to be asked: then a search that is also
    /// [`done`](Walk::done) is over, and one that is not waits for [`Walk::feed`] to name more.
    pub fn take_requests(&mut self) -> Vec<String> {
        core::mem::take(&mut self.queued)
    }

    /// Whether every folder asked for has been answered.
    pub fn done(&self) -> bool {
        self.outstanding.is_empty()
    }

    /// The listing of `dir` (a path from [`Walk::take_requests`]), `None` when it could not be read. A path not asked for, or
    /// answered already, is ignored.
    pub fn feed(&mut self, dir: &str, listing: Option<Listing>) {
        let Some(job) = self.outstanding.remove(dir) else { return };
        let Some(listing) = listing else { return };
        let files: Vec<&str> = listing.files.iter().map(String::as_str).filter(|n| plain_name(n)).collect();
        // (nested, not a let chain: the library builds on `rust-version` 1.87)
        if !job.volume {
            if let Some(system) = self.evaluate(dir, job.context, &files) {
                let id = system.map(|i| self.rules.systems[i].id.clone());
                self.game_folders.insert(dir.to_string(), id);
            }
        }
        if job.depth >= self.max_depth {
            return;
        }
        for name in listing.dirs.iter().map(String::as_str).filter(|n| plain_name(n) && !is_skipped(n)) {
            let context = self.rules.named(name).or(job.context);
            self.request(join(dir, name), Job { depth: job.depth + 1, volume: false, context });
        }
    }

    /// Whether the folder `dir` holding `files` is a game folder: `Some(system)` (itself `None` when the evidence names no one
    /// system), `None` when it is not one.
    fn evaluate(&self, dir: &str, context: Option<usize>, files: &[&str]) -> Option<Option<usize>> {
        let mut unique = 0usize;
        let mut shared = 0usize;
        let mut data = 0usize;
        let mut unique_systems = BTreeSet::new();
        let mut shared_held = false;
        for (ext, kept) in extensions(dir, files) {
            if !kept {
                continue;
            }
            if DATA_EXTENSIONS.contains(&ext.as_str()) {
                data += 1;
            } else if NON_GAME_EXTENSIONS.contains(&ext.as_str()) || IGNORED_EXTENSIONS.contains(&ext.as_str()) {
                continue;
            } else {
                match self.rules.kind(&ext) {
                    Kind::Unique(system) => {
                        unique += 1;
                        unique_systems.insert(system);
                    }
                    Kind::Shared => {
                        shared += 1;
                        shared_held |= context.is_some_and(|c| self.rules.systems[c].holds(&ext));
                    }
                    Kind::Unknown => {}
                }
            }
        }
        let roms = unique + shared;
        if roms == 0 || data > roms * DATA_DOMINANCE {
            return None;
        }
        if unique == 0 && !shared_held {
            return None;
        }
        let system = match (unique_systems.len(), context) {
            (1, _) => unique_systems.first().copied(),
            (0, context) => context,
            (_, Some(c)) if unique_systems.contains(&c) => Some(c),
            _ => None,
        };
        Some(system)
    }

    /// The roots found, sorted by path. Folders still unanswered are left out.
    pub fn finish(self) -> Vec<Root> {
        let folders: Vec<&str> = self.game_folders.keys().map(String::as_str).collect();
        let mut by_parent: BTreeMap<&str, usize> = BTreeMap::new();
        for folder in &folders {
            if let Some(parent) = parent_of(folder) {
                *by_parent.entry(parent).or_default() += 1;
            }
        }
        let mut roots: BTreeSet<&str> = folders.iter().copied().collect();
        roots.extend(by_parent.iter().filter(|(p, n)| **n >= 2 && !self.volumes.contains(**p)).map(|(p, _)| *p));
        // A root inside another root is already covered by it.
        let outermost: Vec<&str> = roots.iter().copied().filter(|r| !roots.iter().any(|o| inside(r, o))).collect();
        outermost
            .into_iter()
            .map(|root| {
                // Platform folders are the direct children of the root; a game folder deeper down is content inside one.
                let mut platforms: BTreeMap<String, Vec<&Option<String>>> = BTreeMap::new();
                for (path, system) in &self.game_folders {
                    if path == root {
                        platforms.entry(root.to_string()).or_default().push(system);
                    } else if inside(path, root) {
                        let rest = path[root.len()..].trim_start_matches('/');
                        let child = rest.split('/').next().unwrap_or(rest);
                        platforms.entry(join(root, child)).or_default().push(system);
                    }
                }
                let folders: Vec<Folder> = platforms
                    .into_iter()
                    .map(|(path, systems)| {
                        let first = systems.first().and_then(|s| s.as_ref());
                        let agree = first.is_some() && systems.iter().all(|s| s.as_ref() == first);
                        Folder { path, system: if agree { first.cloned() } else { None } }
                    })
                    .collect();
                let systems: BTreeSet<String> = folders.iter().filter_map(|f| f.system.clone()).collect();
                Root { path: root.to_string(), folders, systems: systems.into_iter().collect() }
            })
            .collect()
    }
}

/// `(extension, counts)` of every file in `files`: the numbered content pieces of an extracted dump never count, except one
/// piece of an installed title's `content` folder, which is that title's game.
fn extensions(dir: &str, files: &[&str]) -> Vec<(String, bool)> {
    let installed = is_installed_content_dir(dir);
    let mut boot_kept = false;
    let mut numbered: Vec<&str> = files.iter().copied().filter(|n| is_numbered_piece(n)).collect();
    numbered.sort_by_key(|n| n.to_ascii_lowercase());
    files
        .iter()
        .map(|name| {
            let ext = name.rsplit_once('.').map_or(String::new(), |(_, e)| e.to_ascii_lowercase());
            let kept = if is_numbered_piece(name) {
                let first = installed && !boot_kept && numbered.first() == Some(name);
                boot_kept |= first;
                first
            } else {
                true
            };
            (ext, kept)
        })
        .collect()
}

/// `00000000.app`: eight hex digits and `.app`.
fn is_numbered_piece(name: &str) -> bool {
    let bytes = name.as_bytes();
    bytes.len() == 12 && bytes[..8].iter().all(u8::is_ascii_hexdigit) && name[8..].eq_ignore_ascii_case(".app")
}

/// `…/title/00040000/<8 hex digits>/content`: where an Azahar-style sdmc folder keeps an installed application title.
fn is_installed_content_dir(dir: &str) -> bool {
    let mut parts = dir.rsplit('/');
    let (Some(content), Some(low), Some(kind), Some(title)) = (parts.next(), parts.next(), parts.next(), parts.next())
    else {
        return false;
    };
    content.eq_ignore_ascii_case("content")
        && low.len() == 8
        && low.bytes().all(|b| b.is_ascii_hexdigit())
        && kind.eq_ignore_ascii_case("00040000")
        && title.eq_ignore_ascii_case("title")
}

fn is_skipped(name: &str) -> bool {
    let lower = name.to_lowercase();
    lower.starts_with('.')
        || SKIPPED_NAMES.contains(&lower.as_str())
        || EMULATOR_DATA_NAMES.contains(&lower.as_str())
        || lower.contains("shader")
}

/// A name a lister may give: not empty, not `.` or `..`, no separator.
fn plain_name(name: &str) -> bool {
    !name.is_empty() && name != "." && name != ".." && !name.contains('/')
}

fn trim_end_slash(path: &str) -> &str {
    let trimmed = path.trim_end_matches('/');
    if trimmed.is_empty() && !path.is_empty() { "/" } else { trimmed }
}

fn join(dir: &str, name: &str) -> String {
    if dir.ends_with('/') { alloc::format!("{dir}{name}") } else { alloc::format!("{dir}/{name}") }
}

fn parent_of(path: &str) -> Option<&str> {
    match path.rfind('/') {
        None => None,
        Some(0) => Some("/"),
        Some(i) => Some(&path[..i]),
    }
}

/// Whether `path` is below `ancestor`.
fn inside(path: &str, ancestor: &str) -> bool {
    path.len() > ancestor.len()
        && path.starts_with(ancestor)
        && (ancestor.ends_with('/') || path.as_bytes()[ancestor.len()] == b'/')
}
