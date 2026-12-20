//! Saved games: what an Xbox keeps in `UDATA`, and a library of copies on
//! this computer, with the games' names and pictures.
//!
//! ```text
//! UDATA/<title id, 8 hex>/TitleMeta.xbx, TitleImage.xbx
//! UDATA/<title id>/<save id, 12 hex>/SaveMeta.xbx, SaveImage.xbx, game files
//! ```
//!
//! The meta files are text (usually UTF-16) with `Name=` lines; the images
//! are XPR0 textures, read by [`crate::xbe::decode_image`].
//!
//! Reading goes through a [`Source`], so the same code lists the Xbox (by
//! way of the engine's browse lane) and a folder on this computer. A
//! [`Cache`] keeps names and pictures between refreshes, so a later look
//! only fetches what is new or changed. Copying uses the engine's queue.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::SystemTime;

use crate::engine::{Engine, FsOp, Loc, Remote};
use crate::ftp::{self, Entry, EntryKind};
use crate::xbe::{self, Icon};

/// Files in a game's folder that name and picture the game itself.
pub const TITLE_FILES: [&str; 3] = ["TitleMeta.xbx", "TitleImage.xbx", "SaveImage.xbx"];

const MAX_META: usize = 256 * 1024;
const MAX_IMAGE: usize = 2 * 1024 * 1024;
/// How deep [`find_saves`] looks into a folder.
const FIND_DEPTH: usize = 5;

/// A game's ID as a folder name: eight hex digits.
pub fn is_title_id(s: &str) -> bool {
    s.len() == 8 && s.bytes().all(|b| b.is_ascii_hexdigit())
}

/// A save's ID as a folder name: twelve hex digits.
pub fn is_save_id(s: &str) -> bool {
    s.len() == 12 && s.bytes().all(|b| b.is_ascii_hexdigit())
}

/// What a `TitleMeta.xbx` or `SaveMeta.xbx` says.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Meta {
    /// `TitleName=`: the game's name (in a title meta).
    pub title: String,
    /// `Name=`: the save's name (in a save meta).
    pub name: String,
    /// `NoCopy=1`: the game forbids copying this save off the console.
    pub no_copy: bool,
}

pub fn parse_meta(buf: &[u8]) -> Meta {
    let text = if buf.starts_with(&[0xFF, 0xFE]) {
        utf16(&buf[2..])
    } else if buf.len() > 3 && buf[1] == 0 && buf[3] == 0 {
        utf16(buf)
    } else {
        String::from_utf8_lossy(buf).into_owned()
    };
    let mut seen: HashMap<String, String> = HashMap::new();
    for line in text.split(['\r', '\n', '\0']) {
        let Some((k, v)) = line.split_once('=') else {
            continue;
        };
        let k = k.trim().to_lowercase();
        if k.is_empty() {
            continue;
        }
        // The default language comes first.
        seen.entry(k).or_insert_with(|| v.trim().to_string());
    }
    Meta {
        title: seen.remove("titlename").unwrap_or_default(),
        name: seen.remove("name").unwrap_or_default(),
        no_copy: seen.get("nocopy").is_some_and(|v| v == "1"),
    }
}

fn utf16(b: &[u8]) -> String {
    let units: Vec<u16> = b
        .as_chunks::<2>()
        .0
        .iter()
        .map(|c| u16::from_le_bytes(*c))
        .collect();
    String::from_utf16_lossy(&units)
}

#[derive(Clone, Debug)]
pub struct Save {
    /// The folder name: twelve hex digits.
    pub id: String,
    /// The save's own name, or the ID when it has none.
    pub name: String,
    pub no_copy: bool,
    /// Bytes in the save's files.
    pub size: u64,
    pub modified: Option<SystemTime>,
    /// The save's picture, or else its game's.
    pub image: Option<Arc<Icon>>,
}

#[derive(Clone, Debug)]
pub struct Title {
    /// The folder name: eight hex digits.
    pub id: String,
    /// The game's name, or the ID when it has none.
    pub name: String,
    pub image: Option<Arc<Icon>>,
    /// Newest first.
    pub saves: Vec<Save>,
}

/// Somewhere saves are kept: the paths are relative to the saves folder.
#[allow(async_fn_in_trait)]
pub trait Source {
    async fn list(&mut self, rel: &str) -> Result<Vec<Entry>, String>;
    /// Up to `max` bytes of a file; `None` if there is no such file.
    async fn read(&mut self, rel: &str, max: usize) -> Result<Option<Vec<u8>>, String>;
}

/// The saves folder on an FTP server, read on its browse lane.
pub struct RemoteSource {
    engine: Engine,
    at: Remote,
    root: String,
}

impl RemoteSource {
    pub fn new(engine: Engine, at: Remote, root: impl Into<String>) -> Self {
        Self {
            engine,
            at,
            root: root.into(),
        }
    }

    fn path(&self, rel: &str) -> String {
        if rel.is_empty() {
            self.root.clone()
        } else {
            ftp::join(&self.root, rel)
        }
    }
}

impl Source for RemoteSource {
    async fn list(&mut self, rel: &str) -> Result<Vec<Entry>, String> {
        self.engine.list(self.at.clone(), &self.path(rel)).await
    }

    async fn read(&mut self, rel: &str, max: usize) -> Result<Option<Vec<u8>>, String> {
        self.engine
            .read_head(self.at.clone(), &self.path(rel), max)
            .await
    }
}

/// A saves folder on this computer.
pub struct LocalSource {
    root: PathBuf,
}

impl LocalSource {
    pub fn new(root: impl Into<PathBuf>) -> Self {
        Self { root: root.into() }
    }
}

impl Source for LocalSource {
    async fn list(&mut self, rel: &str) -> Result<Vec<Entry>, String> {
        let dir = if rel.is_empty() {
            self.root.clone()
        } else {
            self.root.join(rel)
        };
        let mut out = Vec::new();
        let mut read = tokio::fs::read_dir(&dir)
            .await
            .map_err(|e| format!("{}: {e}", dir.display()))?;
        while let Ok(Some(e)) = read.next_entry().await {
            let Ok(meta) = tokio::fs::metadata(e.path()).await else {
                continue;
            };
            out.push(Entry {
                name: e.file_name().to_string_lossy().into_owned(),
                kind: if meta.is_dir() {
                    EntryKind::Dir
                } else {
                    EntryKind::File
                },
                size: if meta.is_dir() { 0 } else { meta.len() },
                modified: meta.modified().ok(),
            });
        }
        Ok(out)
    }

    async fn read(&mut self, rel: &str, max: usize) -> Result<Option<Vec<u8>>, String> {
        use tokio::io::AsyncReadExt;
        let Ok(file) = tokio::fs::File::open(self.root.join(rel)).await else {
            return Ok(None);
        };
        let mut buf = Vec::new();
        file.take(max as u64)
            .read_to_end(&mut buf)
            .await
            .map_err(|e| e.to_string())?;
        Ok(Some(buf))
    }
}

#[derive(Clone)]
enum Cached {
    Title {
        sig: String,
        name: String,
        image: Option<Arc<Icon>>,
        fallback: Option<Arc<Icon>>,
    },
    Save {
        sig: String,
        name: String,
        no_copy: bool,
        image: Option<Arc<Icon>>,
        size: u64,
        modified: Option<SystemTime>,
    },
}

/// Names and pictures already read, kept between refreshes. Cheap to
/// clone (the copies share it). Use one per place saves are read from.
#[derive(Clone, Default)]
pub struct Cache(Arc<Mutex<HashMap<String, Cached>>>);

impl Cache {
    pub fn clear(&self) {
        self.0.lock().expect("saves cache").clear();
    }

    fn get(&self, key: &str) -> Option<Cached> {
        self.0.lock().expect("saves cache").get(key).cloned()
    }

    fn put(&self, key: String, value: Cached) {
        self.0.lock().expect("saves cache").insert(key, value);
    }
}

fn secs(t: Option<SystemTime>) -> i64 {
    t.and_then(|t| t.duration_since(SystemTime::UNIX_EPOCH).ok())
        .map_or(0, |d| d.as_secs() as i64)
}

/// What a folder's files looked like, so a change shows.
fn signature(items: &[Entry]) -> String {
    let mut parts: Vec<String> = items
        .iter()
        .filter(|e| e.kind != EntryKind::Dir)
        .map(|e| format!("{}:{}:{}", e.name, e.size, secs(e.modified)))
        .collect();
    parts.sort();
    parts.join("|")
}

/// The file called `name` (any case) in `items`, if it is there and not
/// empty or too big to be what it should be.
fn pick<'a>(items: &'a [Entry], name: &str, max: usize) -> Option<&'a Entry> {
    items.iter().find(|e| {
        e.kind != EntryKind::Dir
            && e.name.eq_ignore_ascii_case(name)
            && e.size > 0
            && e.size <= max as u64
    })
}

/// A missing or odd file costs its picture, not the whole list.
async fn try_read(src: &mut impl Source, dir: &str, file: Option<&Entry>, max: usize) -> Option<Vec<u8>> {
    let file = file?;
    let rel = if dir.is_empty() {
        file.name.clone()
    } else {
        format!("{dir}/{}", file.name)
    };
    src.read(&rel, max).await.ok().flatten()
}

/// Bytes in a folder's files, and in the folders inside it (a few levels
/// down: a save's files are few). A folder that can't be listed counts as
/// empty.
async fn folder_size(src: &mut impl Source, rel: &str, items: &[Entry]) -> u64 {
    let mut total = 0;
    let mut todo: Vec<(String, usize)> = Vec::new();
    for e in items {
        if e.kind == EntryKind::Dir {
            todo.push((format!("{rel}/{}", e.name), 1));
        } else {
            total += e.size;
        }
    }
    while let Some((path, depth)) = todo.pop() {
        let Ok(inside) = src.list(&path).await else {
            continue;
        };
        for e in inside {
            if e.kind != EntryKind::Dir {
                total += e.size;
            } else if depth < 4 {
                todo.push((format!("{path}/{}", e.name), depth + 1));
            }
        }
    }
    total
}

fn picture(bytes: Option<Vec<u8>>) -> Option<Arc<Icon>> {
    xbe::decode_image(&bytes?).map(Arc::new)
}

/// Reads every game and save in `src`. `progress` gets (games done, games
/// in all) as each game is read. Games with no saves are left out.
pub async fn load(
    src: &mut impl Source,
    cache: &Cache,
    mut progress: impl FnMut(usize, usize),
) -> Result<Vec<Title>, String> {
    let ids: Vec<Entry> = src
        .list("")
        .await?
        .into_iter()
        .filter(|e| e.kind == EntryKind::Dir && is_title_id(&e.name))
        .collect();
    let mut titles = Vec::new();
    for (n, t) in ids.iter().enumerate() {
        let items = src.list(&t.name).await?;
        let sig = signature(&items);
        let info = match cache.get(&t.name) {
            Some(Cached::Title {
                sig: s,
                name,
                image,
                fallback,
            }) if s == sig => (name, image, fallback),
            _ => {
                let meta = try_read(src, &t.name, pick(&items, "TitleMeta.xbx", MAX_META), MAX_META).await;
                let name = meta
                    .map(|m| parse_meta(&m).title)
                    .filter(|n| !n.is_empty())
                    .unwrap_or_else(|| t.name.clone());
                let image = picture(
                    try_read(src, &t.name, pick(&items, "TitleImage.xbx", MAX_IMAGE), MAX_IMAGE).await,
                );
                let fallback = picture(
                    try_read(src, &t.name, pick(&items, "SaveImage.xbx", MAX_IMAGE), MAX_IMAGE).await,
                );
                cache.put(
                    t.name.clone(),
                    Cached::Title {
                        sig,
                        name: name.clone(),
                        image: image.clone(),
                        fallback: fallback.clone(),
                    },
                );
                (name, image, fallback)
            }
        };
        let mut saves = Vec::new();
        for s in items
            .iter()
            .filter(|e| e.kind == EntryKind::Dir && is_save_id(&e.name))
        {
            let key = format!("{}/{}", t.name, s.name);
            let inside = src.list(&key).await?;
            let sig = format!("{}#{}", secs(s.modified), signature(&inside));
            let save = match cache.get(&key) {
                Some(Cached::Save {
                    sig: cached,
                    name,
                    no_copy,
                    image,
                    size,
                    modified,
                }) if cached == sig => (name, no_copy, image, size, modified),
                _ => {
                    let meta = try_read(src, &key, pick(&inside, "SaveMeta.xbx", MAX_META), MAX_META)
                        .await
                        .map(|m| parse_meta(&m))
                        .unwrap_or_default();
                    let image = picture(
                        try_read(src, &key, pick(&inside, "SaveImage.xbx", MAX_IMAGE), MAX_IMAGE).await,
                    );
                    let size = folder_size(src, &key, &inside).await;
                    let modified = inside
                        .iter()
                        .filter(|f| f.kind != EntryKind::Dir)
                        .filter_map(|f| f.modified)
                        .max()
                        .or(s.modified);
                    let name = if meta.name.is_empty() {
                        s.name.clone()
                    } else {
                        meta.name
                    };
                    cache.put(
                        key.clone(),
                        Cached::Save {
                            sig,
                            name: name.clone(),
                            no_copy: meta.no_copy,
                            image: image.clone(),
                            size,
                            modified,
                        },
                    );
                    (name, meta.no_copy, image, size, modified)
                }
            };
            saves.push(Save {
                id: s.name.to_uppercase(),
                name: save.0,
                no_copy: save.1,
                size: save.3,
                modified: save.4,
                image: save.2.or_else(|| info.1.clone()).or_else(|| info.2.clone()),
            });
        }
        saves.sort_by(|a, b| b.modified.cmp(&a.modified).then_with(|| a.id.cmp(&b.id)));
        if !saves.is_empty() {
            titles.push(Title {
                id: t.name.to_uppercase(),
                name: info.0,
                image: info.1.or(info.2),
                saves,
            });
        }
        progress(n + 1, ids.len());
    }
    titles.sort_by_key(|t| (t.name.to_lowercase(), t.id.clone()));
    Ok(titles)
}

/// Where an Xbox keeps its saves.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Udata {
    /// For example `/E/UDATA`.
    pub path: String,
    /// False when the drive has no such folder yet (a freshly formatted
    /// one): `path` is where it will be made.
    pub exists: bool,
}

/// Finds `UDATA` on the Xbox's E drive.
pub async fn find_udata(engine: &Engine, at: &Remote) -> Result<Udata, String> {
    let drives = engine.list(at.clone(), "/").await?;
    let e = drives
        .iter()
        .find(|d| d.kind == EntryKind::Dir && matches!(d.name.to_ascii_uppercase().as_str(), "E" | "E:"))
        .ok_or("this Xbox didn't list an E drive, where saves are kept")?;
    let drive = format!("/{}", e.name);
    let inside = engine.list(at.clone(), &drive).await?;
    Ok(match inside
        .iter()
        .find(|d| d.kind == EntryKind::Dir && d.name.eq_ignore_ascii_case("udata"))
    {
        Some(f) => Udata {
            path: format!("{drive}/{}", f.name),
            exists: true,
        },
        None => Udata {
            path: format!("{drive}/UDATA"),
            exists: false,
        },
    })
}

/// One save, by the folder names it lives in.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SaveRef {
    pub title: String,
    pub save: String,
}

impl SaveRef {
    fn checked(&self) -> Result<(), String> {
        if is_title_id(&self.title) && is_save_id(&self.save) {
            Ok(())
        } else {
            Err("that is not a valid save".into())
        }
    }
}

/// Queues copying saves from the Xbox into the library folder, along with
/// their games' names and pictures. Returns how many were queued.
pub async fn fetch(
    engine: &Engine,
    at: &Remote,
    udata: &Udata,
    library: &Path,
    items: &[SaveRef],
) -> Result<usize, String> {
    for i in items {
        i.checked()?;
    }
    let mut titles_done: Vec<&str> = Vec::new();
    for i in items {
        let from = format!("{}/{}", udata.path, i.title);
        let to = Loc::Local(library.join(&i.title));
        engine.enqueue(
            Loc::Remote(at.clone(), ftp::join(&from, &i.save)),
            true,
            0,
            to.clone(),
        );
        if !titles_done.contains(&i.title.as_str()) {
            titles_done.push(&i.title);
            for f in engine.list(at.clone(), &from).await? {
                if f.kind != EntryKind::Dir
                    && TITLE_FILES.iter().any(|n| f.name.eq_ignore_ascii_case(n))
                {
                    engine.enqueue(
                        Loc::Remote(at.clone(), ftp::join(&from, &f.name)),
                        false,
                        f.size,
                        to.clone(),
                    );
                }
            }
        }
    }
    Ok(items.len())
}

/// Queues copying saves from the library folder to the Xbox. A game's name
/// and picture go too, but only if the Xbox hasn't got them. Returns how
/// many were queued.
pub async fn send(
    engine: &Engine,
    at: &Remote,
    udata: &Udata,
    library: &Path,
    items: &[SaveRef],
) -> Result<usize, String> {
    for i in items {
        i.checked()?;
        if !library.join(&i.title).join(&i.save).is_dir() {
            return Err(format!("{}/{} isn't in the library", i.title, i.save));
        }
    }
    let on_xbox: Vec<Entry> = if udata.exists {
        engine.list(at.clone(), &udata.path).await?
    } else {
        Vec::new()
    };
    let mut titles_done: Vec<&str> = Vec::new();
    for i in items {
        // The folder the Xbox already has for this game, in its own case.
        let known = on_xbox
            .iter()
            .find(|d| d.kind == EntryKind::Dir && d.name.eq_ignore_ascii_case(&i.title));
        let folder = ftp::join(&udata.path, known.map_or(i.title.as_str(), |d| d.name.as_str()));
        let to = Loc::Remote(at.clone(), folder.clone());
        engine.enqueue(
            Loc::Local(library.join(&i.title).join(&i.save)),
            true,
            0,
            to.clone(),
        );
        if titles_done.contains(&i.title.as_str()) {
            continue;
        }
        titles_done.push(&i.title);
        let have: Vec<String> = if known.is_some() {
            engine
                .list(at.clone(), &folder)
                .await?
                .into_iter()
                .map(|f| f.name.to_lowercase())
                .collect()
        } else {
            Vec::new()
        };
        for name in TITLE_FILES {
            let local = library.join(&i.title).join(name);
            if local.is_file() && !have.contains(&name.to_lowercase()) {
                let size = std::fs::metadata(&local).map_or(0, |m| m.len());
                engine.enqueue(Loc::Local(local), false, size, to.clone());
            }
        }
    }
    Ok(items.len())
}

/// Deletes saves on the Xbox.
pub async fn delete_on_xbox(
    engine: &Engine,
    at: &Remote,
    udata: &Udata,
    items: &[SaveRef],
) -> Result<(), String> {
    for i in items {
        i.checked()?;
    }
    for i in items {
        engine
            .op(
                at.clone(),
                FsOp::Delete {
                    path: format!("{}/{}/{}", udata.path, i.title, i.save),
                    is_dir: true,
                },
            )
            .await?;
    }
    Ok(())
}

/// A save found in a folder somebody gave us.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Found {
    pub save: String,
    /// The game it belongs to, from the folder above it, if that is one.
    pub title: Option<String>,
    pub path: PathBuf,
    /// The save's own name, if it has one.
    pub name: Option<String>,
}

/// Finds saves in whatever was given: a save, a game's folder, `UDATA`, or
/// a folder holding any of those.
pub fn find_saves(root: &Path) -> Vec<Found> {
    let mut found = Vec::new();
    visit(root, 0, &mut found);
    found.sort_by(|a, b| (&a.title, &a.save).cmp(&(&b.title, &b.save)));
    found
}

fn visit(dir: &Path, depth: usize, found: &mut Vec<Found>) {
    let name = dir
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    if is_save_id(&name) {
        let parent = dir
            .parent()
            .and_then(Path::file_name)
            .map(|n| n.to_string_lossy().into_owned())
            .filter(|p| is_title_id(p));
        let meta = std::fs::read_dir(dir).ok().and_then(|files| {
            files
                .flatten()
                .find(|f| f.file_name().to_string_lossy().eq_ignore_ascii_case("SaveMeta.xbx"))
                .and_then(|f| std::fs::read(f.path()).ok())
        });
        found.push(Found {
            save: name.to_uppercase(),
            title: parent.map(|p| p.to_uppercase()),
            path: dir.to_path_buf(),
            name: meta.map(|m| parse_meta(&m).name).filter(|n| !n.is_empty()),
        });
        return;
    }
    if depth >= FIND_DEPTH {
        return;
    }
    let Ok(read) = std::fs::read_dir(dir) else {
        return;
    };
    for e in read.flatten() {
        if e.file_type().is_ok_and(|t| t.is_dir()) {
            visit(&e.path(), depth + 1, found);
        }
    }
}

/// Copies saves found by [`find_saves`] into the library, under the game
/// each belongs to (`title` says it for those whose game isn't known).
/// A game's name and picture come along when they sit next to the save.
pub fn import(
    library: &Path,
    items: &[(Found, Option<String>)],
) -> Result<usize, String> {
    let mut n = 0;
    for (f, chosen) in items {
        let title = f
            .title
            .clone()
            .or_else(|| chosen.clone())
            .ok_or_else(|| format!("{} has no game", f.save))?;
        let r = SaveRef {
            title: title.to_uppercase(),
            save: f.save.clone(),
        };
        r.checked()?;
        let to = library.join(&r.title).join(&r.save);
        if to.exists() && same_place(&to, &f.path) {
            continue;
        }
        copy_dir(&f.path, &to)?;
        if let Some(up) = f.path.parent().filter(|_| f.title.is_some())
            && let Ok(read) = std::fs::read_dir(up)
        {
            for e in read.flatten() {
                let name = e.file_name().to_string_lossy().into_owned();
                if let Some(canon) = TITLE_FILES.iter().find(|t| name.eq_ignore_ascii_case(t))
                    && e.file_type().is_ok_and(|t| t.is_file())
                {
                    std::fs::copy(e.path(), library.join(&r.title).join(canon))
                        .map_err(|e| e.to_string())?;
                }
            }
        }
        n += 1;
    }
    Ok(n)
}

fn same_place(a: &Path, b: &Path) -> bool {
    matches!((a.canonicalize(), b.canonicalize()), (Ok(x), Ok(y)) if x == y)
}

fn copy_dir(from: &Path, to: &Path) -> Result<(), String> {
    std::fs::create_dir_all(to).map_err(|e| format!("{}: {e}", to.display()))?;
    for e in std::fs::read_dir(from).map_err(|e| format!("{}: {e}", from.display()))?.flatten() {
        let dest = to.join(e.file_name());
        if e.file_type().is_ok_and(|t| t.is_dir()) {
            copy_dir(&e.path(), &dest)?;
        } else {
            std::fs::copy(e.path(), &dest).map_err(|e| format!("{}: {e}", dest.display()))?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeMap;

    fn utf16_file(text: &str) -> Vec<u8> {
        let mut v = vec![0xFF, 0xFE];
        for u in text.encode_utf16() {
            v.extend_from_slice(&u.to_le_bytes());
        }
        v
    }

    /// A save folder held in memory.
    #[derive(Default)]
    struct Fake {
        /// Files by path, relative to the saves folder.
        files: BTreeMap<String, Vec<u8>>,
        reads: usize,
    }

    impl Fake {
        fn add(&mut self, path: &str, data: &[u8]) {
            self.files.insert(path.into(), data.to_vec());
        }
    }

    impl Source for Fake {
        async fn list(&mut self, rel: &str) -> Result<Vec<Entry>, String> {
            let prefix = if rel.is_empty() { String::new() } else { format!("{rel}/") };
            let mut out: BTreeMap<String, Entry> = BTreeMap::new();
            for (p, data) in &self.files {
                let Some(rest) = p.strip_prefix(&prefix) else { continue };
                let (name, dir) = match rest.split_once('/') {
                    Some((d, _)) => (d, true),
                    None => (rest, false),
                };
                out.entry(name.into()).or_insert(Entry {
                    name: name.into(),
                    kind: if dir { EntryKind::Dir } else { EntryKind::File },
                    size: if dir { 0 } else { data.len() as u64 },
                    modified: Some(SystemTime::UNIX_EPOCH + std::time::Duration::from_secs(1000)),
                });
            }
            Ok(out.into_values().collect())
        }

        async fn read(&mut self, rel: &str, max: usize) -> Result<Option<Vec<u8>>, String> {
            self.reads += 1;
            Ok(self.files.get(rel).map(|d| d[..d.len().min(max)].to_vec()))
        }
    }

    fn picture(rgb: [u8; 3]) -> Vec<u8> {
        xbe::sample_xpr(64, 64, rgb, false)
    }

    #[test]
    fn ids() {
        assert!(is_title_id("4D530004") && is_title_id("4d530004"));
        assert!(!is_title_id("4D53000") && !is_title_id("4D53000G") && !is_title_id("UDATA"));
        assert!(is_save_id("0123456789AB") && !is_save_id("0123456789A"));
    }

    #[test]
    fn meta_in_any_encoding() {
        let text = "TitleName=Halo 2\r\nTitleName=Halo 2 (fr)\r\nName=Level 4\r\nNoCopy=1\r\n";
        for bytes in [
            utf16_file(text),
            text.encode_utf16().flat_map(|u| u.to_le_bytes()).collect(),
            text.as_bytes().to_vec(),
        ] {
            let m = parse_meta(&bytes);
            // The first language wins.
            assert_eq!((m.title.as_str(), m.name.as_str(), m.no_copy), ("Halo 2", "Level 4", true));
        }
        assert_eq!(parse_meta(b"no equals here\r\n"), Meta::default());
        assert!(!parse_meta(b"NoCopy=0").no_copy);
        // NUL-separated lines, as some dashboards write.
        assert_eq!(parse_meta(b"Name=A\0Name=B\0").name, "A");
    }

    #[tokio::test]
    async fn loads_games_and_saves_with_names_and_pictures() {
        let mut f = Fake::default();
        f.add("4D530004/TitleMeta.xbx", &utf16_file("TitleName=Halo\r\n"));
        f.add("4D530004/TitleImage.xbx", &picture([200, 0, 0]));
        f.add("4D530004/AAAAAAAAAAAA/SaveMeta.xbx", &utf16_file("Name=Level 1\r\n"));
        f.add("4D530004/AAAAAAAAAAAA/SaveImage.xbx", &picture([0, 200, 0]));
        f.add("4D530004/AAAAAAAAAAAA/game.sav", &[1; 1000]);
        f.add("4D530004/BBBBBBBBBBBB/game.sav", &[2; 10]);
        // A game with a save but no names at all; one with no saves; junk.
        f.add("00000001/0123456789AB/x.bin", &[3; 5]);
        f.add("00000002/TitleMeta.xbx", &utf16_file("TitleName=Empty\r\n"));
        f.add("notes/readme.txt", b"hi");
        let mut seen = Vec::new();
        let titles = load(&mut f, &Cache::default(), |d, t| seen.push((d, t))).await.unwrap();
        assert_eq!(seen.last(), Some(&(3, 3)));
        let names: Vec<_> = titles.iter().map(|t| t.name.as_str()).collect();
        // Sorted by name; the game with no saves is left out.
        assert_eq!(names, ["00000001", "Halo"]);
        let halo = &titles[1];
        assert_eq!(halo.id, "4D530004");
        assert!(halo.image.is_some());
        let level = halo.saves.iter().find(|s| s.id == "AAAAAAAAAAAA").unwrap();
        assert_eq!(level.name, "Level 1");
        assert!(level.size > 1000);
        // Its own picture (green), not the game's (red).
        assert_eq!(&level.image.as_ref().unwrap().rgba[..3], &[0, 203, 0]);
        // A save with no picture of its own shows the game's.
        let plain = halo.saves.iter().find(|s| s.id == "BBBBBBBBBBBB").unwrap();
        assert_eq!(plain.name, "BBBBBBBBBBBB");
        assert_eq!(&plain.image.as_ref().unwrap().rgba[..3], &[206, 0, 0]);
        assert_eq!(plain.size, 10);
    }

    #[tokio::test]
    async fn a_second_look_reads_only_what_changed() {
        let mut f = Fake::default();
        f.add("4D530004/TitleMeta.xbx", &utf16_file("TitleName=Halo\r\n"));
        f.add("4D530004/AAAAAAAAAAAA/SaveMeta.xbx", &utf16_file("Name=One\r\n"));
        let cache = Cache::default();
        load(&mut f, &cache, |_, _| {}).await.unwrap();
        let first = f.reads;
        assert!(first >= 2);
        load(&mut f, &cache, |_, _| {}).await.unwrap();
        assert_eq!(f.reads, first, "nothing changed, nothing read");
        // A changed file is read again.
        f.add("4D530004/AAAAAAAAAAAA/SaveMeta.xbx", &utf16_file("Name=Renamed!\r\n"));
        let titles = load(&mut f, &cache, |_, _| {}).await.unwrap();
        assert_eq!(titles[0].saves[0].name, "Renamed!");
        cache.clear();
        load(&mut f, &cache, |_, _| {}).await.unwrap();
        assert!(f.reads > first + 1);
    }

    #[tokio::test]
    async fn odd_files_cost_a_picture_not_the_list() {
        let mut f = Fake::default();
        f.add("4D530004/TitleImage.xbx", b"not a picture at all");
        f.add("4D530004/TitleMeta.xbx", &[0xFF, 0xFE, 0x41]);
        f.add("4D530004/AAAAAAAAAAAA/SaveImage.xbx", b"XPR0");
        f.add("4D530004/AAAAAAAAAAAA/SaveMeta.xbx", b"");
        let titles = load(&mut f, &Cache::default(), |_, _| {}).await.unwrap();
        assert_eq!(titles.len(), 1);
        assert_eq!(titles[0].name, "4D530004");
        assert!(titles[0].image.is_none() && titles[0].saves[0].image.is_none());
    }

    #[test]
    fn finds_saves_in_whatever_was_given() {
        let dir = std::env::temp_dir().join(format!("larnax-saves-{}", fastrand::u64(..)));
        let make = |p: &str, f: &str, data: &[u8]| {
            std::fs::create_dir_all(dir.join(p)).unwrap();
            std::fs::write(dir.join(p).join(f), data).unwrap();
        };
        make("UDATA/4D530004/AAAAAAAAAAAA", "SaveMeta.xbx", &utf16_file("Name=Level 9\r\n"));
        make("UDATA/4D530004", "TitleMeta.xbx", &utf16_file("TitleName=Halo\r\n"));
        make("loose/BBBBBBBBBBBB", "game.sav", b"x");
        make("UDATA/4D530004/not-a-save", "x", b"x");
        let found = find_saves(&dir);
        assert_eq!(found.len(), 2);
        let aaa = found.iter().find(|f| f.save == "AAAAAAAAAAAA").unwrap();
        assert_eq!(aaa.title.as_deref(), Some("4D530004"));
        assert_eq!(aaa.name.as_deref(), Some("Level 9"));
        let bbb = found.iter().find(|f| f.save == "BBBBBBBBBBBB").unwrap();
        assert_eq!(bbb.title, None);

        // Importing: the loose one needs a game chosen; the other brings
        // its game's name along.
        let lib = dir.join("library");
        assert!(import(&lib, &[(bbb.clone(), None)]).is_err());
        let n = import(&lib, &[(aaa.clone(), None), (bbb.clone(), Some("4d530004".into()))]).unwrap();
        assert_eq!(n, 2);
        assert!(lib.join("4D530004/AAAAAAAAAAAA/SaveMeta.xbx").is_file());
        assert!(lib.join("4D530004/TitleMeta.xbx").is_file());
        assert!(lib.join("4D530004/BBBBBBBBBBBB/game.sav").is_file());
        // A save already in the library is not copied onto itself.
        let again = find_saves(&lib);
        assert_eq!(import(&lib, &again.iter().map(|f| (f.clone(), None)).collect::<Vec<_>>()).unwrap(), 0);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[tokio::test]
    async fn local_folders_read_like_the_xbox() {
        let dir = std::env::temp_dir().join(format!("larnax-saves-{}", fastrand::u64(..)));
        let save = dir.join("4D530004/AAAAAAAAAAAA");
        std::fs::create_dir_all(&save).unwrap();
        std::fs::write(dir.join("4D530004/TitleMeta.xbx"), utf16_file("TitleName=Halo\r\n")).unwrap();
        std::fs::write(save.join("SaveMeta.xbx"), utf16_file("Name=Level 2\r\n")).unwrap();
        std::fs::write(save.join("game.sav"), [0u8; 77]).unwrap();
        let titles = load(&mut LocalSource::new(&dir), &Cache::default(), |_, _| {})
            .await
            .unwrap();
        assert_eq!(titles[0].name, "Halo");
        assert_eq!(titles[0].saves[0].name, "Level 2");
        assert!(titles[0].saves[0].size >= 77);
        assert!(load(&mut LocalSource::new(dir.join("nope")), &Cache::default(), |_, _| {})
            .await
            .is_err());
        let _ = std::fs::remove_dir_all(dir);
    }
}
