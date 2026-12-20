//! Finding where games and apps live on an Xbox, and how much room each
//! drive has, so a copy can be sent to the right place.
//!
//! Dashboards keep games and homebrew in folders the user named, usually
//! `Games` and `Apps` on the E: drive. Folders with well-known names are
//! taken as they are; any other top-level folder counts as a place for
//! games when a folder inside it holds a `default.xbe`.

use std::collections::BTreeMap;

use crate::ftp::{self, Entry, EntryKind, Session};

/// What a folder is for.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Kind {
    Games,
    Apps,
    /// Named something else, but holds games or apps.
    Other,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Folder {
    /// Where it is on the server, such as `/E/Games`.
    pub path: String,
    pub kind: Kind,
    /// False for a suggestion: there is no such folder yet.
    pub exists: bool,
    /// Bytes free on its drive, if the server's greeting said.
    pub free: Option<u64>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Found {
    /// Games first, then apps, then the rest; drive by drive.
    pub folders: Vec<Folder>,
    /// Bytes free on each drive, by letter, as far as the greeting said.
    pub free: BTreeMap<char, u64>,
}

/// Folders on a data drive that never hold games or apps.
const SYSTEM: &[&str] = &[
    "udata",
    "tdata",
    "cache",
    "backup",
    "backups",
    "saves",
    "screenshots",
];

/// Other top-level folders looked into, per drive, for a `default.xbe`.
const MAX_PROBES: usize = 12;
/// Folders looked at inside each of those.
const PROBE_DEPTH: usize = 3;

/// A drive that holds user data: E to W. C is the system, and X to Z are
/// scratch space for games.
fn drive_letter(name: &str) -> Option<char> {
    let mut chars = name.trim().trim_end_matches(':').chars();
    let letter = chars.next()?.to_ascii_uppercase();
    (chars.next().is_none() && ('E'..='W').contains(&letter)).then_some(letter)
}

/// What a folder's name says it is for: "Games", "Xbox Games 2", "Apps",
/// "Homebrew", "Emulators"…
pub fn kind_of(name: &str) -> Option<Kind> {
    let lower = name.trim().to_lowercase();
    let after_xbox = lower.strip_prefix("xbox").map_or(lower.as_str(), str::trim_start);
    for word in ["games", "game"] {
        if let Some(rest) = after_xbox.strip_prefix(word) {
            let digits = rest.trim_start();
            if digits.chars().all(|c| c.is_ascii_digit()) {
                return Some(Kind::Games);
            }
        }
    }
    matches!(
        after_xbox,
        "app"
            | "apps"
            | "application"
            | "applications"
            | "homebrew"
            | "emulator"
            | "emulators"
            | "emu"
            | "emus"
    )
    .then_some(Kind::Apps)
}

/// Free space per drive from a greeting such as
/// `Drive E  Used: 1.0MB  Free: 3,850.02MB  Total: 4,000MB`.
pub fn free_space(greeting: &str) -> BTreeMap<char, u64> {
    let mut out = BTreeMap::new();
    for line in greeting.lines() {
        let words: Vec<&str> = line.split_whitespace().collect();
        let mut i = 0;
        while i < words.len() {
            if words[i].eq_ignore_ascii_case("drive")
                && let Some(letter) = words.get(i + 1).and_then(|w| drive_letter_any(w))
            {
                // This drive's figures run until the next "Drive".
                let end = (i + 2..words.len())
                    .find(|&k| words[k].eq_ignore_ascii_case("drive"))
                    .unwrap_or(words.len());
                if let Some(bytes) = free_after(&words[i + 2..end]) {
                    out.insert(letter, bytes);
                }
                i = end;
            } else {
                i += 1;
            }
        }
    }
    out
}

/// Any drive letter, system drives included (their space is reported too).
fn drive_letter_any(word: &str) -> Option<char> {
    let mut chars = word.trim_end_matches(':').chars();
    let letter = chars.next()?.to_ascii_uppercase();
    (chars.next().is_none() && letter.is_ascii_uppercase()).then_some(letter)
}

/// The size after "Free:" in these words.
fn free_after(words: &[&str]) -> Option<u64> {
    for (k, w) in words.iter().enumerate() {
        let lower = w.to_ascii_lowercase();
        let Some(rest) = lower.strip_prefix("free:") else {
            continue;
        };
        // "Free: 3,850.02MB", "Free:3,850.02MB" or "Free: 3,850.02 MB".
        let (number, next) = if rest.is_empty() {
            (words.get(k + 1)?.to_ascii_lowercase(), k + 2)
        } else {
            (rest.to_string(), k + 1)
        };
        return parse_size(&number, words.get(next).copied());
    }
    None
}

fn parse_size(text: &str, following: Option<&str>) -> Option<u64> {
    let split = text
        .find(|c: char| !(c.is_ascii_digit() || c == ',' || c == '.'))
        .unwrap_or(text.len());
    let (digits, attached) = text.split_at(split);
    let value: f64 = digits.replace(',', "").parse().ok()?;
    let unit = if attached.is_empty() {
        following?.to_ascii_lowercase()
    } else {
        attached.to_string()
    };
    let power = match unit.trim_end_matches(['.', ',', ';']) {
        "b" => 0,
        "kb" => 1,
        "mb" => 2,
        "gb" => 3,
        "tb" => 4,
        _ => return None,
    };
    Some((value * 1024f64.powi(power)) as u64)
}

/// Something that can list a folder. Lets the search run against a real
/// session or, in tests, a made-up tree.
pub(crate) trait Lister {
    async fn list(&mut self, path: &str) -> ftp::Result<Vec<Entry>>;
}

impl Lister for Session {
    async fn list(&mut self, path: &str) -> ftp::Result<Vec<Entry>> {
        Session::list(self, path).await
    }
}

/// Lists a folder; `None` if the server refuses it, an error only if the
/// connection itself is gone.
async fn try_list(lister: &mut impl Lister, path: &str) -> ftp::Result<Option<Vec<Entry>>> {
    match lister.list(path).await {
        Ok(entries) => Ok(Some(entries)),
        Err(e) if e.is_connection_problem() => Err(e),
        Err(_) => Ok(None),
    }
}

/// Whether a folder inside `path` has a `default.xbe`, which makes it a
/// place games are kept.
async fn holds_games(lister: &mut impl Lister, path: &str) -> ftp::Result<bool> {
    let Some(inside) = try_list(lister, path).await? else {
        return Ok(false);
    };
    for sub in inside
        .iter()
        .filter(|e| e.kind == EntryKind::Dir)
        .take(PROBE_DEPTH)
    {
        let Some(files) = try_list(lister, &ftp::join(path, &sub.name)).await? else {
            continue;
        };
        if files
            .iter()
            .any(|f| f.kind != EntryKind::Dir && f.name.eq_ignore_ascii_case("default.xbe"))
        {
            return Ok(true);
        }
    }
    Ok(false)
}

pub(crate) async fn discover(lister: &mut impl Lister, greeting: &str) -> ftp::Result<Found> {
    let free = free_space(greeting);
    let mut folders = Vec::new();
    let drives: Vec<(char, String)> = lister
        .list("/")
        .await?
        .into_iter()
        .filter(|e| e.kind == EntryKind::Dir)
        .filter_map(|e| drive_letter(&e.name).map(|l| (l, e.name)))
        .collect();
    for (letter, name) in drives {
        let base = format!("/{name}");
        // A drive that is listed but not fitted refuses to be opened.
        let Some(tops) = try_list(lister, &base).await? else {
            continue;
        };
        let left = free.get(&letter).copied();
        let mut here = Vec::new();
        let mut probes = 0;
        for top in tops
            .iter()
            .filter(|e| e.kind == EntryKind::Dir)
            .filter(|e| !SYSTEM.contains(&e.name.to_lowercase().as_str()))
        {
            let path = ftp::join(&base, &top.name);
            let kind = match kind_of(&top.name) {
                Some(kind) => Some(kind),
                None if probes < MAX_PROBES => {
                    probes += 1;
                    holds_games(lister, &path).await?.then_some(Kind::Other)
                }
                None => None,
            };
            if let Some(kind) = kind {
                here.push(Folder {
                    path,
                    kind,
                    exists: true,
                    free: left,
                });
            }
        }
        // No folder for games on this drive: suggest the usual one.
        if !here.iter().any(|f| f.kind == Kind::Games) {
            here.push(Folder {
                path: ftp::join(&base, "Games"),
                kind: Kind::Games,
                exists: false,
                free: left,
            });
        }
        here.sort_by(|a, b| (a.kind, &a.path).cmp(&(b.kind, &b.path)));
        folders.extend(here);
    }
    Ok(Found { folders, free })
}

/// Looks for the game and app folders on every data drive of the server
/// `session` is connected to, and reads the free space from its greeting.
pub async fn find(session: &mut Session) -> ftp::Result<Found> {
    let greeting = session.welcome().to_string();
    discover(session, &greeting).await
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    #[test]
    fn names_that_mean_games_or_apps() {
        for name in ["Games", "games", "Game", "Xbox Games", "XboxGames2", "Games 3"] {
            assert_eq!(kind_of(name), Some(Kind::Games), "{name}");
        }
        for name in ["Apps", "app", "Homebrew", "Emulators", "EMUS", "Applications", "Xbox Apps"] {
            assert_eq!(kind_of(name), Some(Kind::Apps), "{name}");
        }
        for name in ["Gamesaves", "Movies", "Xbox", "Games backup", "Mapps"] {
            assert_eq!(kind_of(name), None, "{name}");
        }
    }

    #[test]
    fn only_data_drives_count() {
        assert_eq!(drive_letter("E"), Some('E'));
        assert_eq!(drive_letter("f:"), Some('F'));
        assert_eq!(drive_letter("C"), None);
        assert_eq!(drive_letter("X"), None);
        assert_eq!(drive_letter("Z:"), None);
        assert_eq!(drive_letter("EE"), None);
    }

    #[test]
    fn free_space_comes_from_the_greeting() {
        let g = "Welcome\nDrive C  Used: 10.0MB  Free: 500.5MB  Total: 510MB\n\
                 Drive E:  Used: 1.0MB  Free: 3,850.02MB  Total: 3,851MB";
        let free = free_space(g);
        assert_eq!(free[&'C'], (500.5 * 1048576.0) as u64);
        assert_eq!(free[&'E'], (3850.02 * 1048576.0) as u64);
        // On one line, with a space before the unit and in gigabytes.
        let one = free_space("Drive E Free: 12.5 GB Total: 40 GB Drive F Free:100MB");
        assert_eq!(one[&'E'], (12.5 * 1024.0 * 1048576.0) as u64);
        assert_eq!(one[&'F'], 100 * 1048576);
        // No figures, no entries.
        assert!(free_space("UnleashX FTP Server ready").is_empty());
        assert!(free_space("Drive E Used: 1MB").is_empty());
    }

    struct Tree(HashMap<String, Vec<Entry>>);

    fn dir(name: &str) -> Entry {
        Entry {
            name: name.into(),
            kind: EntryKind::Dir,
            size: 0,
            modified: None,
        }
    }

    fn file(name: &str) -> Entry {
        Entry {
            kind: EntryKind::File,
            ..dir(name)
        }
    }

    impl Lister for Tree {
        async fn list(&mut self, path: &str) -> ftp::Result<Vec<Entry>> {
            self.0.get(path).cloned().ok_or_else(|| {
                ftp::Error::Io(std::io::Error::new(
                    std::io::ErrorKind::NotFound,
                    "no such folder",
                ))
            })
        }
    }

    fn tree() -> Tree {
        let mut t = HashMap::new();
        t.insert("/".to_string(), vec![dir("C"), dir("E"), dir("F"), dir("X")]);
        t.insert(
            "/E".to_string(),
            vec![
                dir("Apps"),
                dir("Games"),
                dir("UDATA"),
                dir("TDATA"),
                dir("Roms"),
                file("readme.txt"),
            ],
        );
        t.insert("/E/Roms".to_string(), vec![dir("Halo")]);
        t.insert("/E/Roms/Halo".to_string(), vec![file("default.xbe")]);
        // F is listed but nothing is fitted behind it: no entry for "/F".
        Tree(t)
    }

    #[tokio::test]
    async fn finds_named_and_unnamed_folders_and_suggests_missing_ones() {
        let found = discover(&mut tree(), "Drive E  Free: 2,000MB  Total: 4,000MB")
            .await
            .unwrap();
        let summary: Vec<_> = found
            .folders
            .iter()
            .map(|f| (f.path.as_str(), f.kind, f.exists, f.free.is_some()))
            .collect();
        assert_eq!(
            summary,
            vec![
                ("/E/Games", Kind::Games, true, true),
                ("/E/Apps", Kind::Apps, true, true),
                ("/E/Roms", Kind::Other, true, true),
            ]
        );
        assert_eq!(found.free[&'E'], 2000 * 1048576);
    }

    #[tokio::test]
    async fn a_drive_without_games_gets_a_suggestion() {
        let mut t = tree();
        t.0.insert("/F".to_string(), vec![dir("Movies")]);
        let found = discover(&mut t, "").await.unwrap();
        let f = found
            .folders
            .iter()
            .find(|f| f.path.starts_with("/F"))
            .unwrap();
        assert_eq!((f.path.as_str(), f.kind, f.exists), ("/F/Games", Kind::Games, false));
        assert_eq!(f.free, None);
    }
}
