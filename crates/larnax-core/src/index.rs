//! The Xbins index: every folder listing Larnax has seen, kept on disk, so
//! Xbins can be searched without asking it anything, and folders open at
//! once from the last listing while a fresh one loads.
//!
//! It fills from two places: folders the user opens, and a slow background
//! crawl ([`crawl`]) that lists one folder at a time on the Xbins
//! connection, only while that connection is online and has nothing else to
//! do (see [`Engine::list_idle`]). The crawl never connects on its own, so
//! it never costs a bot request.
//!
//! Each entry remembers when it was first seen. Entries in the first
//! listing of a folder count as old (0), unless the folder itself was new
//! when it turned up; anything that appears in a later listing is new.

use std::collections::{HashMap, HashSet};
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use tokio::sync::{mpsc, watch};

use crate::engine::Engine;
use crate::ftp::{self, Entry, EntryKind};

/// Folders listed longer ago than this are listed again by the crawl.
pub const REFRESH_AFTER: Duration = Duration::from_secs(7 * 24 * 3600);
/// The crawl waits this long between folders, to go easy on Xbins.
pub const CRAWL_PAUSE: Duration = Duration::from_millis(500);
/// The crawl saves the index at least this often while it works.
const SAVE_EVERY: Duration = Duration::from_secs(120);
const HEADER: &str = "LARNAX-INDEX\t1";

/// Seconds since 1970.
pub fn unix_now() -> u64 {
    secs(SystemTime::now())
}

fn secs(t: SystemTime) -> u64 {
    t.duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs())
}

/// The index file, next to the settings.
pub fn default_path() -> Option<PathBuf> {
    crate::config_dir().map(|d| d.join("xbins-index.tsv"))
}

#[derive(Clone, Debug, PartialEq)]
pub struct IndexEntry {
    pub name: String,
    pub is_dir: bool,
    pub size: u64,
    /// Seconds since 1970, if the server said.
    pub modified: Option<u64>,
    /// When it first turned up (seconds since 1970); 0 if it was there in
    /// the first listing of its folder.
    pub first_seen: u64,
}

impl IndexEntry {
    pub fn to_entry(&self) -> Entry {
        Entry {
            name: self.name.clone(),
            kind: if self.is_dir {
                EntryKind::Dir
            } else {
                EntryKind::File
            },
            size: self.size,
            modified: self.modified.map(|s| UNIX_EPOCH + Duration::from_secs(s)),
        }
    }
}

#[derive(Clone, Debug, Default)]
pub struct Folder {
    /// When it was listed (seconds since 1970).
    pub listed: u64,
    pub entries: Vec<IndexEntry>,
    /// Lower-case name of each entry, for searching.
    lower: Vec<String>,
}

/// A search result.
#[derive(Clone, Debug, PartialEq)]
pub struct Hit {
    /// The folder it's in.
    pub folder: String,
    pub entry: IndexEntry,
}

impl Hit {
    pub fn path(&self) -> String {
        ftp::join(&self.folder, &self.entry.name)
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Stats {
    /// Folders listed.
    pub folders: usize,
    pub files: usize,
    pub bytes: u64,
    /// Folders known but never listed.
    pub unlisted: usize,
    /// Listed folders due to be listed again.
    pub stale: usize,
}

#[derive(Default)]
pub struct Index {
    folders: HashMap<String, Folder>,
    changed: bool,
}

/// "/XBOX/Apps/" and "/XBOX/Apps" are the same folder.
fn key(path: &str) -> String {
    let t = path.trim_end_matches('/');
    if t.is_empty() {
        "/".into()
    } else if t.starts_with('/') {
        t.to_string()
    } else {
        format!("/{t}")
    }
}

fn parent(path: &str) -> Option<(&str, &str)> {
    if path == "/" {
        return None;
    }
    let (dir, name) = path.rsplit_once('/')?;
    Some((if dir.is_empty() { "/" } else { dir }, name))
}

fn depth(path: &str) -> usize {
    path.matches('/').count()
}

impl Index {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn is_empty(&self) -> bool {
        self.folders.is_empty()
    }

    /// True if anything changed since the last save.
    pub fn changed(&self) -> bool {
        self.changed
    }

    pub fn folder(&self, path: &str) -> Option<&Folder> {
        self.folders.get(&key(path))
    }

    /// The folder's entry in its parent's listing, if that's known.
    fn entry_of(&self, path: &str) -> Option<&IndexEntry> {
        let (dir, name) = parent(path)?;
        let f = self.folders.get(dir)?;
        f.entries.iter().find(|e| e.name == name)
    }

    /// Puts a fresh listing of `path` in, listed at `now`.
    pub fn update(&mut self, path: &str, entries: &[Entry], now: u64) {
        let path = key(path);
        let old = self.folders.get(&path);
        // First listing: its entries are as new as the folder itself.
        let inherited = match old {
            Some(_) => None,
            None => Some(self.entry_of(&path).map_or(0, |e| e.first_seen)),
        };
        let before: HashMap<&str, &IndexEntry> = old
            .map(|f| f.entries.iter().map(|e| (e.name.as_str(), e)).collect())
            .unwrap_or_default();
        let mut fresh = Vec::with_capacity(entries.len());
        for e in entries {
            if e.kind == EntryKind::Symlink || e.name == "." || e.name == ".." {
                continue;
            }
            let is_dir = e.kind == EntryKind::Dir;
            let first_seen = match before.get(e.name.as_str()) {
                Some(prev) if prev.is_dir == is_dir => prev.first_seen,
                _ => inherited.unwrap_or(now),
            };
            fresh.push(IndexEntry {
                name: e.name.clone(),
                is_dir,
                size: if is_dir { 0 } else { e.size },
                modified: e.modified.map(secs),
                first_seen,
            });
        }
        // Folders that went away take everything under them along.
        let kept: HashSet<&str> = fresh
            .iter()
            .filter(|e| e.is_dir)
            .map(|e| e.name.as_str())
            .collect();
        let gone: Vec<String> = before
            .values()
            .filter(|e| e.is_dir && !kept.contains(e.name.as_str()))
            .map(|e| ftp::join(&path, &e.name))
            .collect();
        for g in gone {
            let inside = format!("{g}/");
            self.folders
                .retain(|k, _| *k != g && !k.starts_with(&inside));
        }
        let lower = fresh.iter().map(|e| e.name.to_lowercase()).collect();
        self.folders.insert(
            path,
            Folder {
                listed: now,
                entries: fresh,
                lower,
            },
        );
        self.changed = true;
    }

    /// Up to `limit` folders the crawl should list next: never-listed
    /// folders, shallowest first, then listed ones older than
    /// `refresh_after`, oldest first. An empty index starts at the root.
    pub fn to_crawl(&self, now: u64, refresh_after: Duration, limit: usize) -> Vec<String> {
        if self.folders.is_empty() {
            return vec!["/".into()];
        }
        let mut unlisted: Vec<String> = Vec::new();
        for (path, f) in &self.folders {
            for e in f.entries.iter().filter(|e| e.is_dir) {
                let child = ftp::join(path, &e.name);
                if !self.folders.contains_key(&child) {
                    unlisted.push(child);
                }
            }
        }
        if !self.folders.contains_key("/") {
            unlisted.push("/".into());
        }
        if !unlisted.is_empty() {
            unlisted.sort_by(|a, b| depth(a).cmp(&depth(b)).then_with(|| a.cmp(b)));
            unlisted.truncate(limit);
            return unlisted;
        }
        let cutoff = now.saturating_sub(refresh_after.as_secs());
        let mut stale: Vec<(&String, u64)> = self
            .folders
            .iter()
            .filter(|(_, f)| f.listed < cutoff)
            .map(|(p, f)| (p, f.listed))
            .collect();
        stale.sort_by(|a, b| a.1.cmp(&b.1).then_with(|| a.0.cmp(b.0)));
        stale
            .into_iter()
            .take(limit)
            .map(|(p, _)| p.clone())
            .collect()
    }

    pub fn stats(&self, now: u64, refresh_after: Duration) -> Stats {
        let cutoff = now.saturating_sub(refresh_after.as_secs());
        let mut s = Stats {
            folders: self.folders.len(),
            ..Stats::default()
        };
        for (path, f) in &self.folders {
            if f.listed < cutoff {
                s.stale += 1;
            }
            for e in &f.entries {
                if e.is_dir {
                    if !self.folders.contains_key(&ftp::join(path, &e.name)) {
                        s.unlisted += 1;
                    }
                } else {
                    s.files += 1;
                    s.bytes += e.size;
                }
            }
        }
        if !self.folders.contains_key("/") {
            s.unlisted += 1;
        }
        s
    }

    /// Finds files and folders whose path holds every word of `query`
    /// (case ignored), with at least one word in the name itself, so a
    /// folder's contents don't all match just because the folder does.
    /// Folders first, then files; each closest match first (whole name,
    /// then start of name), shallow before deep. At most `limit` hits.
    pub fn search(&self, query: &str, limit: usize) -> Vec<Hit> {
        let words: Vec<String> = query.split_whitespace().map(|w| w.to_lowercase()).collect();
        if words.is_empty() {
            return Vec::new();
        }
        let joined = words.join(" ");
        let mut found: Vec<(u8, usize, &str, usize)> = Vec::new();
        for (path, f) in &self.folders {
            let path_lower = path.to_lowercase();
            for (i, name) in f.lower.iter().enumerate() {
                let mut in_name = false;
                let all = words.iter().all(|w| {
                    if name.contains(w.as_str()) {
                        in_name = true;
                        true
                    } else {
                        path_lower.contains(w.as_str())
                    }
                });
                if !all || !in_name {
                    continue;
                }
                let stem = name.rsplit_once('.').map_or(name.as_str(), |(s, _)| s);
                let mut rank = if *name == joined || stem == joined {
                    0
                } else if name.starts_with(&words[0]) {
                    1
                } else {
                    2
                };
                // Programs on Xbins are folders: they come first.
                if !f.entries[i].is_dir {
                    rank += 3;
                }
                found.push((rank, depth(path), path.as_str(), i));
            }
        }
        found.sort_by(|a, b| {
            (a.0, a.1, a.2)
                .cmp(&(b.0, b.1, b.2))
                .then_with(|| self.folders[a.2].lower[a.3].cmp(&self.folders[b.2].lower[b.3]))
        });
        found
            .into_iter()
            .take(limit)
            .map(|(_, _, path, i)| Hit {
                folder: path.to_string(),
                entry: self.folders[path].entries[i].clone(),
            })
            .collect()
    }

    /// Everything first seen after `since` (seconds since 1970), newest
    /// first. At most `limit` hits.
    pub fn new_since(&self, since: u64, limit: usize) -> Vec<Hit> {
        let mut found: Vec<(u64, &str, usize)> = Vec::new();
        for (path, f) in &self.folders {
            // Inside a new folder, only the folder itself is listed.
            let folder_new = self.entry_of(path).is_some_and(|e| e.first_seen > since);
            if folder_new {
                continue;
            }
            for (i, e) in f.entries.iter().enumerate() {
                if e.first_seen > since {
                    found.push((e.first_seen, path.as_str(), i));
                }
            }
        }
        found.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.cmp(b.1)));
        found
            .into_iter()
            .take(limit)
            .map(|(_, path, i)| Hit {
                folder: path.to_string(),
                entry: self.folders[path].entries[i].clone(),
            })
            .collect()
    }

    /// Takes in another index's folders, which are newer than this one's
    /// (listings made while this one was loading).
    pub fn absorb(&mut self, newer: Index) {
        if !newer.folders.is_empty() {
            self.folders.extend(newer.folders);
            self.changed = true;
        }
    }

    pub fn clear(&mut self) {
        self.folders.clear();
        self.changed = true;
    }

    // ------------------------------------------------------------ file

    /// Reads an index file. A missing or unreadable file gives an empty index.
    pub fn load(path: &Path) -> Self {
        std::fs::read_to_string(path)
            .ok()
            .and_then(|t| Self::parse(&t))
            .unwrap_or_default()
    }

    fn parse(text: &str) -> Option<Self> {
        let mut lines = text.lines();
        if lines.next()? != HEADER {
            return None;
        }
        let mut index = Index::new();
        let mut current: Option<(String, Folder)> = None;
        for line in lines {
            let mut cols = line.split('\t');
            match cols.next() {
                Some("D") => {
                    if let Some((p, f)) = current.take() {
                        index.folders.insert(p, f);
                    }
                    let path = unescape(cols.next()?);
                    let listed = cols.next()?.parse().ok()?;
                    current = Some((
                        key(&path),
                        Folder {
                            listed,
                            ..Folder::default()
                        },
                    ));
                }
                Some(kind @ ("d" | "f")) => {
                    let (_, f) = current.as_mut()?;
                    let size = cols.next()?.parse().ok()?;
                    let modified = match cols.next()? {
                        "-" => None,
                        m => Some(m.parse().ok()?),
                    };
                    let first_seen = cols.next()?.parse().ok()?;
                    let name = unescape(cols.next()?);
                    f.lower.push(name.to_lowercase());
                    f.entries.push(IndexEntry {
                        name,
                        is_dir: kind == "d",
                        size,
                        modified,
                        first_seen,
                    });
                }
                _ => return None,
            }
        }
        if let Some((p, f)) = current {
            index.folders.insert(p, f);
        }
        Some(index)
    }

    fn render(&self) -> String {
        let mut out = String::with_capacity(self.folders.len() * 256);
        out.push_str(HEADER);
        out.push('\n');
        let mut paths: Vec<&String> = self.folders.keys().collect();
        paths.sort();
        for p in paths {
            let f = &self.folders[p];
            out.push_str(&format!("D\t{}\t{}\n", escape(p), f.listed));
            for e in &f.entries {
                let modified = e.modified.map_or("-".to_string(), |m| m.to_string());
                out.push_str(&format!(
                    "{}\t{}\t{modified}\t{}\t{}\n",
                    if e.is_dir { "d" } else { "f" },
                    e.size,
                    e.first_seen,
                    escape(&e.name)
                ));
            }
        }
        out
    }

    /// Writes the index (to a temporary file first, then renamed over the
    /// old one). Clears [`changed`](Self::changed) on success.
    pub fn save(&mut self, path: &Path) -> std::io::Result<()> {
        let text = self.render();
        write_atomic(path, text.as_bytes())?;
        self.changed = false;
        Ok(())
    }
}

fn write_atomic(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let tmp = path.with_extension("tsv.tmp");
    {
        let mut f = std::io::BufWriter::new(std::fs::File::create(&tmp)?);
        f.write_all(bytes)?;
        f.flush()?;
    }
    std::fs::rename(&tmp, path)
}

/// Saves a shared index if it changed: renders it under the lock, writes
/// the file after letting go.
pub fn save_shared(index: &Mutex<Index>, path: &Path) -> std::io::Result<()> {
    let text = {
        let mut i = index.lock().expect("index lock");
        if !i.changed {
            return Ok(());
        }
        i.changed = false;
        i.render()
    };
    let r = write_atomic(path, text.as_bytes());
    if r.is_err() {
        index.lock().expect("index lock").changed = true;
    }
    r
}

fn escape(s: &str) -> String {
    if !s.contains(['\\', '\t', '\n', '\r']) {
        return s.to_string();
    }
    s.replace('\\', "\\\\")
        .replace('\t', "\\t")
        .replace('\n', "\\n")
        .replace('\r', "\\r")
}

fn unescape(s: &str) -> String {
    if !s.contains('\\') {
        return s.to_string();
    }
    let mut out = String::with_capacity(s.len());
    let mut chars = s.chars();
    while let Some(c) = chars.next() {
        if c != '\\' {
            out.push(c);
            continue;
        }
        match chars.next() {
            Some('t') => out.push('\t'),
            Some('n') => out.push('\n'),
            Some('r') => out.push('\r'),
            Some(other) => out.push(other),
            None => out.push('\\'),
        }
    }
    out
}

// ---------------------------------------------------------------- crawl

/// What the crawl is up to.
#[derive(Clone, Debug, PartialEq)]
pub enum CrawlEvent {
    /// Listed a folder.
    Listed { path: String, stats: Stats },
    /// A folder couldn't be listed.
    Failed { path: String, error: String },
    /// Nothing left to list until folders go stale.
    UpToDate(Stats),
}

/// Crawls Xbins into `index` while `enabled` is true, one folder at a time
/// on the idle Xbins connection, saving to `file` now and then and when
/// it's done or turned off. Runs until the engine stops or every
/// `enabled` sender is dropped.
pub async fn crawl(
    engine: Engine,
    index: Arc<Mutex<Index>>,
    file: Option<PathBuf>,
    mut enabled: watch::Receiver<bool>,
    events: mpsc::UnboundedSender<CrawlEvent>,
) {
    let save = |index: &Mutex<Index>| {
        if let Some(f) = &file {
            let _ = save_shared(index, f);
        }
    };
    let mut last_save = std::time::Instant::now();
    // Folders that failed this run aren't tried again until a restart.
    let mut failed: HashSet<String> = HashSet::new();
    let mut said_done = false;
    loop {
        if !*enabled.borrow_and_update() {
            save(&index);
            if enabled.changed().await.is_err() {
                return;
            }
            continue;
        }
        let next = {
            let i = index.lock().expect("index lock");
            i.to_crawl(unix_now(), REFRESH_AFTER, failed.len() + 1)
                .into_iter()
                .find(|p| !failed.contains(p))
        };
        let Some(path) = next else {
            if !said_done {
                said_done = true;
                save(&index);
                let stats = index
                    .lock()
                    .expect("index lock")
                    .stats(unix_now(), REFRESH_AFTER);
                let _ = events.send(CrawlEvent::UpToDate(stats));
            }
            // Look again later for folders going stale, or new ones the
            // user's browsing turned up.
            tokio::select! {
                _ = tokio::time::sleep(Duration::from_secs(60)) => {}
                r = enabled.changed() => if r.is_err() { return },
            }
            continue;
        };
        said_done = false;
        let result = tokio::select! {
            r = engine.list_idle(&path) => r,
            r = enabled.changed() => {
                if r.is_err() { return }
                continue;
            }
        };
        match result {
            Ok(entries) => {
                let stats = {
                    let mut i = index.lock().expect("index lock");
                    i.update(&path, &entries, unix_now());
                    i.stats(unix_now(), REFRESH_AFTER)
                };
                let _ = events.send(CrawlEvent::Listed { path, stats });
            }
            Err(error) if error == crate::engine::STOPPED => {
                save(&index);
                return;
            }
            Err(error) => {
                failed.insert(path.clone());
                let _ = events.send(CrawlEvent::Failed { path, error });
            }
        }
        if last_save.elapsed() >= SAVE_EVERY {
            save(&index);
            last_save = std::time::Instant::now();
        }
        tokio::time::sleep(CRAWL_PAUSE).await;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dir(name: &str) -> Entry {
        Entry {
            name: name.into(),
            kind: EntryKind::Dir,
            size: 0,
            modified: None,
        }
    }

    fn file(name: &str, size: u64) -> Entry {
        Entry {
            name: name.into(),
            kind: EntryKind::File,
            size,
            modified: Some(UNIX_EPOCH + Duration::from_secs(1_700_000_000)),
        }
    }

    fn sample() -> Index {
        let mut i = Index::new();
        i.update("/", &[dir("XBOX"), dir("PS1")], 100);
        i.update("/XBOX/", &[dir("Apps"), dir("Games")], 100);
        i.update(
            "/XBOX/Apps",
            &[
                dir("Halo Tool"),
                file("readme.txt", 10),
                file("XBMC 3.5.zip", 5000),
            ],
            100,
        );
        i.update(
            "/XBOX/Apps/Halo Tool",
            &[file("default.xbe", 300), file("halo.nfo", 2)],
            100,
        );
        i
    }

    #[test]
    fn crawl_order_is_root_then_shallowest_unlisted() {
        let i = Index::new();
        assert_eq!(i.to_crawl(0, REFRESH_AFTER, 5), vec!["/"]);
        let i = sample();
        assert_eq!(
            i.to_crawl(200, REFRESH_AFTER, 5),
            vec!["/PS1", "/XBOX/Games"]
        );
        let s = i.stats(200, REFRESH_AFTER);
        assert_eq!((s.folders, s.unlisted, s.files, s.bytes), (4, 2, 4, 5312));
    }

    #[test]
    fn stale_folders_come_back_oldest_first() {
        let mut i = sample();
        i.update("/PS1", &[], 50);
        i.update("/XBOX/Games", &[], 100);
        assert!(i.to_crawl(100, REFRESH_AFTER, 5).is_empty());
        let later = 100 + REFRESH_AFTER.as_secs() + 1;
        assert_eq!(i.to_crawl(later, REFRESH_AFTER, 1), vec!["/PS1"]);
    }

    #[test]
    fn search_needs_every_word_and_one_in_the_name() {
        let i = sample();
        let names = |q: &str| -> Vec<String> { i.search(q, 50).iter().map(Hit::path).collect() };
        // The folder, then the file named just halo; not default.xbe inside it.
        assert_eq!(
            names("halo"),
            vec!["/XBOX/Apps/Halo Tool", "/XBOX/Apps/Halo Tool/halo.nfo"]
        );
        assert_eq!(names("xbox xbmc"), vec!["/XBOX/Apps/XBMC 3.5.zip"]);
        assert!(names("ps1 xbmc").is_empty());
        assert_eq!(names("HALO TOOL")[0], "/XBOX/Apps/Halo Tool");
        assert!(names("   ").is_empty());
    }

    #[test]
    fn later_listings_mark_new_entries_and_drop_vanished_folders() {
        let mut i = sample();
        assert!(i.new_since(0, 10).is_empty());
        i.update(
            "/XBOX/Apps",
            &[
                file("readme.txt", 10),
                file("XBMC 3.5.zip", 5000),
                dir("New App"),
            ],
            500,
        );
        assert!(
            i.folder("/XBOX/Apps/Halo Tool").is_none(),
            "removed folder's listing goes"
        );
        // A new folder's first listing is new too, but only the folder is reported.
        i.update("/XBOX/Apps/New App", &[file("default.xbe", 1)], 600);
        let new: Vec<String> = i.new_since(0, 10).iter().map(Hit::path).collect();
        assert_eq!(new, vec!["/XBOX/Apps/New App"]);
        let inside = &i.folder("/XBOX/Apps/New App").unwrap().entries[0];
        assert_eq!(inside.first_seen, 500);
    }

    #[test]
    fn saves_and_loads_the_same_index() {
        let mut i = sample();
        i.update("/PS1", &[file("tab\there\\.bin", 7)], 120);
        let dir = std::env::temp_dir().join(format!("larnax-index-{}", fastrand::u64(..)));
        let path = dir.join("xbins-index.tsv");
        i.save(&path).unwrap();
        assert!(!i.changed());
        let back = Index::load(&path);
        let _ = std::fs::remove_dir_all(&dir);
        assert_eq!(back.folders.len(), i.folders.len());
        for (p, f) in &i.folders {
            let g = &back.folders[p];
            assert_eq!(
                (g.listed, &g.entries, &g.lower),
                (f.listed, &f.entries, &f.lower)
            );
        }
    }

    #[test]
    fn a_damaged_file_loads_as_empty() {
        assert!(Index::parse("something else\n").is_none());
        assert!(Index::parse("LARNAX-INDEX\t1\nf\t1\t-\t0\tx\n").is_none());
    }
}
