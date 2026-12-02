// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

//! Recognising the same game listed twice.
//!
//! A library often holds one game in several forms: a `.cue` and a `.chd` of the same disc, a playlist beside the discs it
//! lists, a `.zip` beside the raw ROM. [`clusters`] puts the entries of one game together and puts the entry to show first.
//!
//! Evidence, strongest first:
//! 1. **Ids** the headers gave (a PlayStation serial, a game id, a title id): two entries sharing an id are one game; two entries
//!    that both have ids and share none are two games, whatever their names say (a game of another region has another serial).
//! 2. **Title**: the file name without extension and without its `(...)` and `[...]` tags, compared ignoring case and
//!    punctuation. Entries with the same title are one game unless their regions differ (`USA` and `Europe`) or their revisions
//!    do (`Rev 1`); a missing region is compatible with any (`Silent Hill (Combined Disc Playlist).m3u` is
//!    `Silent Hill (USA).cue`).
//!
//! Only entries the caller passes together are compared; it decides that systems are never mixed.

use alloc::string::String;
use alloc::vec::Vec;

/// What a file name says about its game.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Title {
    /// The title with case, punctuation, tags and a trailing `, The` removed: `silenthill`.
    pub key: String,
    /// The regions the tags name (`USA`, `Europe, Japan`), sorted and joined; `None` when no tag names one.
    pub region: Option<String>,
    /// A revision tag (`Rev 1`, `v1.1`), lower case; `None` for the original.
    pub revision: Option<String>,
}

/// The title, region and revision of a file name (extension and folders ignored).
pub fn title_of(file_name: &str) -> Title {
    let file = file_name.rsplit(['/', '\\']).next().unwrap_or(file_name);
    // an extension is short and has no space: `Dr. Mario (USA)` keeps its dot
    let stem = match file.rsplit_once('.') {
        Some((s, e)) if (1..=5).contains(&e.len()) && e.bytes().all(|b| b.is_ascii_alphanumeric()) => s,
        _ => file,
    };
    let mut text = String::new();
    let mut regions: Vec<&'static str> = Vec::new();
    let mut revision = None;
    let mut rest = stem;
    while let Some(open) = rest.find(['(', '[']) {
        text.push_str(&rest[..open]);
        let close_char = if rest.as_bytes()[open] == b'(' { ')' } else { ']' };
        let after = &rest[open + 1..];
        let Some(close) = after.find(close_char) else {
            rest = "";
            break;
        };
        tag(&after[..close], &mut regions, &mut revision);
        rest = &after[close + 1..];
    }
    text.push_str(rest);
    regions.sort_unstable();
    regions.dedup();
    let region = (!regions.is_empty()).then(|| regions.join(", "));
    Title { key: key_of(&text), region, revision }
}

const REGIONS: [&str; 22] = [
    "USA",
    "Europe",
    "Japan",
    "World",
    "Australia",
    "Asia",
    "Korea",
    "China",
    "Brazil",
    "Canada",
    "France",
    "Germany",
    "Spain",
    "Italy",
    "Netherlands",
    "Sweden",
    "Russia",
    "Taiwan",
    "Hong Kong",
    "UK",
    "Scandinavia",
    "Mexico",
];

/// Reads one `(...)` tag: a region list, a revision, or something else (a language list, `Disc 1`, `Combined Disc Playlist`, `!`), which says nothing.
fn tag(tag: &str, regions: &mut Vec<&'static str>, revision: &mut Option<String>) {
    let parts: Vec<&str> = tag.split(',').map(str::trim).collect();
    let found: Vec<&'static str> =
        parts.iter().filter_map(|p| REGIONS.iter().copied().find(|r| r.eq_ignore_ascii_case(p))).collect();
    if !found.is_empty() && found.len() == parts.len() {
        regions.extend(found);
        return;
    }
    let lower = tag.trim().to_lowercase();
    let is_revision = match lower.strip_prefix("rev") {
        Some(r) => {
            r.starts_with([' ', '.'])
                && r.trim_start_matches([' ', '.']).bytes().all(|b| b.is_ascii_alphanumeric() || b == b'.')
                && !r.trim().is_empty()
        }
        None => lower.strip_prefix('v').is_some_and(|v| {
            v.bytes().next().is_some_and(|b| b.is_ascii_digit())
                && v.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'.')
        }),
    };
    if is_revision && revision.is_none() {
        *revision = Some(lower.split_whitespace().collect::<Vec<_>>().join(" "));
    }
}

/// Lower case, alphanumeric only, with a trailing `, The` (or `, A`, `, An`) moved to the front.
fn key_of(text: &str) -> String {
    let t = text.trim();
    let lower = t.to_lowercase();
    let moved = [", the", ", an", ", a"].iter().find_map(|article| {
        lower.strip_suffix(article).map(|head| {
            let mut s = String::from(&article[2..]);
            s.push(' ');
            s.push_str(head);
            s
        })
    });
    moved.as_deref().unwrap_or(&lower).chars().filter(|c| c.is_alphanumeric()).collect()
}

/// One entry to compare: its launch file name, the ids its headers gave, and the region its header named (which wins over the
/// name's).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Candidate {
    /// The launch file's name.
    pub name: String,
    /// Header ids of the game (serials, game ids, title ids; a playlist lists those of its discs).
    pub ids: Vec<String>,
    /// The region the header names, when it names one.
    pub region: Option<String>,
}

/// Whether two entries are the same game.
pub fn same_game(a: &Candidate, b: &Candidate) -> bool {
    if !a.ids.is_empty() && !b.ids.is_empty() {
        return a.ids.iter().any(|x| b.ids.contains(x));
    }
    let (ta, tb) = (title_of(&a.name), title_of(&b.name));
    if ta.key.is_empty() || ta.key != tb.key || ta.revision != tb.revision {
        return false;
    }
    match (a.region.as_ref().or(ta.region.as_ref()), b.region.as_ref().or(tb.region.as_ref())) {
        (Some(x), Some(y)) => x == y,
        _ => true,
    }
}

/// How good a form of a game a file is to open, lower first: a playlist, a `.chd`, a sheet or other image, a bare ROM, an archive.
pub fn format_rank(file_name: &str) -> u8 {
    let ext = file_name.rsplit_once('.').map_or(String::new(), |(_, e)| e.to_ascii_lowercase());
    match ext.as_str() {
        "m3u" | "m3u8" => 0,
        "chd" => 1,
        "cue" | "gdi" | "ccd" | "mds" => 2,
        "zip" | "7z" | "rar" | "gz" => 5,
        _ => 3,
    }
}

/// The entries of `candidates` grouped by game, as indices: each cluster best form first (ties keep the caller's order), clusters in
/// the order of their first member. An entry joins the first cluster whose every member it is the same game as, so one with no region
/// never makes a `USA` and a `Europe` entry one game.
pub fn clusters(candidates: &[Candidate]) -> Vec<Vec<usize>> {
    let mut out: Vec<Vec<usize>> = Vec::new();
    for (i, c) in candidates.iter().enumerate() {
        match out.iter_mut().find(|cl| cl.iter().all(|&j| same_game(c, &candidates[j]))) {
            Some(cl) => cl.push(i),
            None => out.push(alloc::vec![i]),
        }
    }
    for cl in &mut out {
        cl.sort_by_key(|&i| format_rank(&candidates[i].name));
    }
    out
}
