//! Reading Xbox disc images (XDVDFS, the file system on original Xbox
//! discs), so the files inside one can be sent to a console without
//! unpacking the image first.
//!
//! An image is a volume descriptor at a fixed place, pointing at a root
//! directory. Each directory is a table of entries arranged as a binary
//! tree; each entry names a file or folder and says where it starts and how
//! long it is. This reads those tables and nothing else: the files
//! themselves are read later, straight from the image.

use std::collections::{HashMap, HashSet};
use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::SystemTime;

/// A sector of the image.
const SECTOR: u64 = 2048;
/// Where the volume descriptor sits, from the start of the game partition.
const DESCRIPTOR_AT: u64 = 32 * SECTOR;
const MAGIC: &[u8; 20] = b"MICROSOFT*XBOX*MEDIA";
/// Where the game partition starts: a plain image of it, or a full disc
/// image with the video partition first.
const BASES: [u64; 2] = [0, 0x1830_0000];
/// A directory table is never bigger than this in a sane image.
const MAX_TABLE: u32 = 16 << 20;
/// All the directory tables of one image together, at most. (Tables can
/// overlap in a hostile image, so each one being small isn't enough.)
const MAX_TABLE_TOTAL: u64 = 64 << 20;
/// Entries in one image, at most.
const MAX_ENTRIES: usize = 200_000;
/// Folders nested deeper than this are refused.
const MAX_DEPTH: usize = 64;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Entry {
    /// Path inside the image, with `/` between parts: `Media/intro.wmv`.
    pub path: String,
    pub dir: bool,
    /// Where the file starts in the image file (0 for a folder).
    pub offset: u64,
    /// Length in bytes (0 for a folder).
    pub size: u64,
}

#[derive(Debug, Default, PartialEq, Eq)]
pub struct Image {
    /// Folders and files, in path order.
    pub entries: Vec<Entry>,
}

impl Image {
    pub fn find(&self, path: &str) -> Option<&Entry> {
        let path = path.trim_matches('/');
        self.entries
            .binary_search_by(|e| e.path.as_str().cmp(path))
            .ok()
            .map(|i| &self.entries[i])
            .or_else(|| self.entries.iter().find(|e| e.path == path))
    }

    /// What is directly inside the folder `dir` ("" for the root).
    pub fn children<'a>(&'a self, dir: &str) -> impl Iterator<Item = &'a Entry> {
        let dir = dir.trim_matches('/').to_string();
        self.entries.iter().filter(move |e| {
            let parent = e.path.rsplit_once('/').map_or("", |(p, _)| p);
            parent == dir
        })
    }

    /// Bytes in every file below `dir` ("" for all of them), not counting
    /// what [`is_disc_only`] says isn't copied.
    pub fn size_of(&self, dir: &str) -> u64 {
        let dir = dir.trim_matches('/');
        let below = format!("{dir}/");
        self.entries
            .iter()
            .filter(|e| !e.dir && (dir.is_empty() || e.path.starts_with(&below)))
            .filter(|e| !is_disc_only(e.path.split('/').next().unwrap_or_default()))
            .map(|e| e.size)
            .sum()
    }
}

/// Reads exactly `len` bytes at `at`, or fewer at the end of the file.
fn read_at(file: &mut File, at: u64, len: usize) -> std::io::Result<Vec<u8>> {
    file.seek(SeekFrom::Start(at))?;
    let mut buf = Vec::new();
    file.take(len as u64).read_to_end(&mut buf)?;
    Ok(buf)
}

fn le16(b: &[u8], at: usize) -> usize {
    u16::from_le_bytes([b[at], b[at + 1]]) as usize
}

fn le32(b: &[u8], at: usize) -> u64 {
    u32::from_le_bytes([b[at], b[at + 1], b[at + 2], b[at + 3]]) as u64
}

/// What [`open`] says of a file that is not an Xbox disc image at all (a
/// PlayStation `.iso`, say), as opposed to a damaged Xbox one.
pub const NOT_XBOX: &str = "this is not an original Xbox disc image";

/// Reads an image's directories. `Err` says in plain words why it can't.
pub fn open(path: &Path) -> Result<Image, String> {
    let mut file = File::open(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let total = file.metadata().map_err(|e| e.to_string())?.len();
    let io = |e: std::io::Error| format!("{}: {e}", path.display());

    let mut found = None;
    for base in BASES {
        if base + DESCRIPTOR_AT + SECTOR > total {
            continue;
        }
        let d = read_at(&mut file, base + DESCRIPTOR_AT, SECTOR as usize).map_err(io)?;
        if d.len() >= 28 && d[..20] == MAGIC[..] {
            found = Some((base, le32(&d, 20), le32(&d, 24)));
            break;
        }
    }
    let Some((base, root_sector, root_size)) = found else {
        return Err(NOT_XBOX.into());
    };

    let mut entries: Vec<Entry> = Vec::new();
    let mut seen_dirs = HashSet::new();
    let mut table_bytes = 0u64;
    // Folders still to read: (path inside the image, sector, size).
    let mut stack = vec![(String::new(), root_sector, root_size)];
    while let Some((dir, sector, size)) = stack.pop() {
        if size == 0 || !seen_dirs.insert(sector) {
            continue;
        }
        if size > MAX_TABLE as u64 {
            return Err("the image has a damaged directory".into());
        }
        if dir.matches('/').count() >= MAX_DEPTH {
            return Err("the image's folders are nested too deeply".into());
        }
        table_bytes += size as u64;
        if table_bytes > MAX_TABLE_TOTAL {
            return Err("the image has a damaged directory".into());
        }
        let table = read_at(&mut file, base + sector * SECTOR, size as usize).map_err(io)?;
        if (table.len() as u64) < size {
            return Err("the image is incomplete: a directory runs past its end".into());
        }
        let mut todo = vec![0usize];
        let mut seen = HashSet::new();
        while let Some(at) = todo.pop() {
            if at + 14 > table.len() || !seen.insert(at) {
                continue;
            }
            let (left, right) = (le16(&table, at), le16(&table, at + 2));
            // An empty folder is a table filled with 0xFF.
            if at == 0 && left == 0xFFFF && right == 0xFFFF {
                continue;
            }
            let (start, len) = (le32(&table, at + 4), le32(&table, at + 8));
            let (attr, name_len) = (table[at + 12], table[at + 13] as usize);
            if left != 0 && left != 0xFFFF {
                todo.push(left * 4);
            }
            if right != 0 && right != 0xFFFF {
                todo.push(right * 4);
            }
            if name_len == 0 || at + 14 + name_len > table.len() {
                continue;
            }
            let name: String = table[at + 14..at + 14 + name_len]
                .iter()
                .map(|&b| b as char)
                .collect();
            // A name that could climb out of the folder it is sent to.
            if name == "." || name == ".." || name.contains(['/', '\\', '\0']) {
                continue;
            }
            let path = if dir.is_empty() {
                name
            } else {
                format!("{dir}/{name}")
            };
            if entries.len() >= MAX_ENTRIES {
                return Err("the image has too many files".into());
            }
            if attr & 0x10 != 0 {
                entries.push(Entry {
                    path: path.clone(),
                    dir: true,
                    offset: 0,
                    size: 0,
                });
                stack.push((path, start, len));
            } else {
                let offset = base + start * SECTOR;
                if len > 0 && offset + len > total {
                    return Err(format!("the image is incomplete: {path} runs past its end"));
                }
                entries.push(Entry {
                    path,
                    dir: false,
                    offset,
                    size: len,
                });
            }
        }
    }
    entries.sort_by(|a, b| a.path.cmp(&b.path));
    entries.dedup_by(|a, b| a.path == b.path);
    Ok(Image { entries })
}

type CacheEntry = (SystemTime, u64, Arc<Image>);

fn cache() -> &'static Mutex<HashMap<PathBuf, CacheEntry>> {
    static CACHE: OnceLock<Mutex<HashMap<PathBuf, CacheEntry>>> = OnceLock::new();
    CACHE.get_or_init(Default::default)
}

/// Like [`open`], but remembers the result for as long as the file is
/// unchanged, so each file of a game needn't read the directories again.
pub fn cached(path: &Path) -> Result<Arc<Image>, String> {
    let meta = std::fs::metadata(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let stamp = (
        meta.modified().unwrap_or(SystemTime::UNIX_EPOCH),
        meta.len(),
    );
    if let Some((time, len, image)) = cache().lock().expect("xiso cache").get(path)
        && (*time, *len) == stamp
    {
        return Ok(image.clone());
    }
    let image = Arc::new(open(path)?);
    cache()
        .lock()
        .expect("xiso cache")
        .insert(path.to_path_buf(), (stamp.0, stamp.1, image.clone()));
    Ok(image)
}

/// The title name and ID in an image's `default.xbe`, if it has a readable
/// one.
pub fn game_title(path: &Path) -> Option<crate::xbe::XbeInfo> {
    let image = cached(path).ok()?;
    let xbe = image
        .entries
        .iter()
        .find(|e| !e.dir && e.path.eq_ignore_ascii_case("default.xbe"))?;
    let mut file = File::open(path).ok()?;
    let head = read_at(
        &mut file,
        xbe.offset,
        (xbe.size as usize).min(crate::xbe::HEAD_BYTES),
    )
    .ok()?;
    crate::xbe::parse(&head)
}

/// An image's name as a folder: "Halo 2.iso" is "Halo 2".
pub fn folder_name(path: &Path) -> String {
    let name = path
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    let lower = name.to_lowercase();
    for ext in [".xiso.iso", ".iso", ".xiso"] {
        if lower.ends_with(ext) && name.len() > ext.len() {
            return name[..name.len() - ext.len()].to_string();
        }
    }
    name
}

/// Whether this path in an image is only for the disc itself: the console
/// updates on `$SystemUpdate` are applied from the disc when it is played,
/// and are of no use (and often hundreds of MB) on a hard drive.
pub fn is_disc_only(path: &str) -> bool {
    path.trim_matches('/').eq_ignore_ascii_case("$SystemUpdate")
}

/// Whether a file name looks like a disc image.
pub fn is_image_name(name: &str) -> bool {
    let lower = name.to_lowercase();
    lower.ends_with(".iso") || lower.ends_with(".xiso")
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use std::io::Write;

    /// A made-up directory entry.
    pub(crate) struct Node<'a> {
        pub name: &'a str,
        /// Sector and length of a file, or of a folder's table.
        pub sector: u32,
        pub len: u32,
        pub dir: bool,
    }

    /// A directory table: the entries chained left to right, which is a
    /// valid (if lopsided) tree.
    fn table(nodes: &[Node]) -> Vec<u8> {
        if nodes.is_empty() {
            return vec![0xFF; SECTOR as usize];
        }
        let mut out = Vec::new();
        let mut starts = Vec::new();
        for n in nodes {
            starts.push(out.len());
            let size = 14 + n.name.len();
            out.resize(out.len() + size.div_ceil(4) * 4, 0);
        }
        for (i, n) in nodes.iter().enumerate() {
            let at = starts[i];
            let right = starts.get(i + 1).map_or(0, |s| (s / 4) as u16);
            out[at..at + 2].copy_from_slice(&0u16.to_le_bytes());
            out[at + 2..at + 4].copy_from_slice(&right.to_le_bytes());
            out[at + 4..at + 8].copy_from_slice(&n.sector.to_le_bytes());
            out[at + 8..at + 12].copy_from_slice(&n.len.to_le_bytes());
            out[at + 12] = if n.dir { 0x10 } else { 0x20 };
            out[at + 13] = n.name.len() as u8;
            out[at + 14..at + 14 + n.name.len()].copy_from_slice(n.name.as_bytes());
        }
        out.resize(out.len().div_ceil(SECTOR as usize) * SECTOR as usize, 0xFF);
        out
    }

    /// Writes a small image: root with `default.xbe`, `Media/` (holding
    /// `a.bin`) and an empty `Empty/`. File contents are their names.
    pub(crate) fn write_image(path: &Path, base: u64) {
        let xbe = crate::xbe::sample("Test Game", 0x4D53_0001);
        let root = table(&[
            Node {
                name: "default.xbe",
                sector: 40,
                len: xbe.len() as u32,
                dir: false,
            },
            Node {
                name: "Empty",
                sector: 60,
                len: 2048,
                dir: true,
            },
            Node {
                name: "Media",
                sector: 50,
                len: 2048,
                dir: true,
            },
        ]);
        let media = table(&[Node {
            name: "a.bin",
            sector: 41,
            len: 5,
            dir: false,
        }]);
        let empty = table(&[]);
        let mut f = File::create(path).unwrap();
        let mut put = |sector: u64, data: &[u8]| {
            f.seek(SeekFrom::Start(base + sector * SECTOR)).unwrap();
            f.write_all(data).unwrap();
        };
        let mut descriptor = vec![0u8; SECTOR as usize];
        descriptor[..20].copy_from_slice(MAGIC);
        descriptor[20..24].copy_from_slice(&30u32.to_le_bytes());
        descriptor[24..28].copy_from_slice(&(root.len() as u32).to_le_bytes());
        put(32, &descriptor);
        put(30, &root);
        put(40, &xbe);
        put(41, b"hello");
        put(50, &media);
        put(60, &empty);
        f.set_len(base + 70 * SECTOR).unwrap();
    }

    fn scratch(tag: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("larnax-xiso-{tag}-{}", fastrand::u64(..)));
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn reads_folders_and_files() {
        for base in BASES {
            let dir = scratch("read");
            let path = dir.join("game.iso");
            write_image(&path, base);
            let image = open(&path).unwrap();
            let paths: Vec<(&str, bool)> = image
                .entries
                .iter()
                .map(|e| (e.path.as_str(), e.dir))
                .collect();
            assert_eq!(
                paths,
                [
                    ("Empty", true),
                    ("Media", true),
                    ("Media/a.bin", false),
                    ("default.xbe", false),
                ],
                "base {base:#x}"
            );
            let a = image.find("Media/a.bin").unwrap();
            assert_eq!((a.offset, a.size), (base + 41 * SECTOR, 5));
            let mut f = File::open(&path).unwrap();
            assert_eq!(read_at(&mut f, a.offset, 5).unwrap(), b"hello");
            assert_eq!(image.children("").count(), 3);
            assert_eq!(image.children("Media").count(), 1);
            assert_eq!(image.children("Empty").count(), 0);
            assert_eq!(image.size_of("Media"), 5);
            let _ = std::fs::remove_dir_all(dir);
        }
    }

    #[test]
    fn the_title_comes_from_default_xbe() {
        let dir = scratch("title");
        let path = dir.join("g.xiso");
        write_image(&path, 0);
        let info = game_title(&path).unwrap();
        assert_eq!(info.title, "Test Game");
        assert_eq!(info.title_id, 0x4D53_0001);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn other_files_and_cut_off_images_are_refused() {
        let dir = scratch("bad");
        let junk = dir.join("junk.iso");
        std::fs::write(&junk, vec![7u8; 100_000]).unwrap();
        assert!(open(&junk).unwrap_err().contains("not an original Xbox"));
        assert!(open(&dir.join("missing.iso")).is_err());
        // Cut short: the last file's data is gone.
        let cut = dir.join("cut.iso");
        write_image(&cut, 0);
        let f = std::fs::OpenOptions::new().write(true).open(&cut).unwrap();
        f.set_len(40 * SECTOR).unwrap();
        assert!(open(&cut).unwrap_err().contains("incomplete"));
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn names_that_could_climb_out_are_dropped() {
        let dir = scratch("names");
        let path = dir.join("evil.iso");
        let root = table(&[
            Node {
                name: "..",
                sector: 40,
                len: 4,
                dir: false,
            },
            Node {
                name: "a\\b",
                sector: 40,
                len: 4,
                dir: false,
            },
            Node {
                name: "ok.txt",
                sector: 40,
                len: 4,
                dir: false,
            },
        ]);
        let mut f = File::create(&path).unwrap();
        let mut descriptor = vec![0u8; SECTOR as usize];
        descriptor[..20].copy_from_slice(MAGIC);
        descriptor[20..24].copy_from_slice(&30u32.to_le_bytes());
        descriptor[24..28].copy_from_slice(&(root.len() as u32).to_le_bytes());
        f.seek(SeekFrom::Start(32 * SECTOR)).unwrap();
        f.write_all(&descriptor).unwrap();
        f.seek(SeekFrom::Start(30 * SECTOR)).unwrap();
        f.write_all(&root).unwrap();
        f.set_len(45 * SECTOR).unwrap();
        drop(f);
        let image = open(&path).unwrap();
        assert_eq!(image.entries.len(), 1);
        assert_eq!(image.entries[0].path, "ok.txt");
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn a_folder_that_points_back_is_not_followed_forever() {
        let dir = scratch("loop");
        let path = dir.join("loop.iso");
        // The root holds a folder whose table is the root's own.
        let root = table(&[Node {
            name: "Again",
            sector: 30,
            len: 2048,
            dir: true,
        }]);
        let mut f = File::create(&path).unwrap();
        let mut descriptor = vec![0u8; SECTOR as usize];
        descriptor[..20].copy_from_slice(MAGIC);
        descriptor[20..24].copy_from_slice(&30u32.to_le_bytes());
        descriptor[24..28].copy_from_slice(&(root.len() as u32).to_le_bytes());
        f.seek(SeekFrom::Start(32 * SECTOR)).unwrap();
        f.write_all(&descriptor).unwrap();
        f.seek(SeekFrom::Start(30 * SECTOR)).unwrap();
        f.write_all(&root).unwrap();
        f.set_len(45 * SECTOR).unwrap();
        drop(f);
        assert_eq!(open(&path).unwrap().entries.len(), 1);
        let _ = std::fs::remove_dir_all(dir);
    }

    /// An image whose root table is `root` and which is `sectors` long.
    fn write_with_root(path: &Path, root: &[u8], sectors: u64) {
        let mut f = File::create(path).unwrap();
        let mut descriptor = vec![0u8; SECTOR as usize];
        descriptor[..20].copy_from_slice(MAGIC);
        descriptor[20..24].copy_from_slice(&40u32.to_le_bytes());
        descriptor[24..28].copy_from_slice(&(root.len() as u32).to_le_bytes());
        f.seek(SeekFrom::Start(32 * SECTOR)).unwrap();
        f.write_all(&descriptor).unwrap();
        f.seek(SeekFrom::Start(40 * SECTOR)).unwrap();
        f.write_all(root).unwrap();
        f.set_len(sectors * SECTOR).unwrap();
    }

    #[test]
    fn an_empty_file_may_start_past_the_end() {
        let dir = scratch("empty-file");
        let path = dir.join("e.iso");
        let root = table(&[Node { name: "empty.txt", sector: 5000, len: 0, dir: false }]);
        write_with_root(&path, &root, 50);
        assert_eq!(open(&path).unwrap().entries.len(), 1);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn folders_that_overlap_are_cut_off_by_a_total_limit() {
        let dir = scratch("overlap");
        let path = dir.join("o.iso");
        // 300 folders, each said to be 1 MiB, all in the same place.
        let names: Vec<String> = (0..300).map(|i| format!("d{i}")).collect();
        let nodes: Vec<Node> = names
            .iter()
            .enumerate()
            .map(|(i, n)| Node { name: n, sector: 100 + i as u32, len: 1 << 20, dir: true })
            .collect();
        write_with_root(&path, &table(&nodes), 1000);
        let err = open(&path).unwrap_err();
        assert!(err.contains("damaged"), "{err}");
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn the_disc_update_is_not_counted_in_the_size() {
        let image = Image {
            entries: vec![
                Entry { path: "$SystemUpdate".into(), dir: true, offset: 0, size: 0 },
                Entry { path: "$SystemUpdate/su.bin".into(), dir: false, offset: 0, size: 900 },
                Entry { path: "default.xbe".into(), dir: false, offset: 0, size: 7 },
            ],
        };
        assert_eq!(image.size_of(""), 7);
    }

    #[test]
    fn the_disc_update_folder_is_not_for_a_hard_drive() {
        assert!(is_disc_only("$SystemUpdate") && is_disc_only("$systemupdate/"));
        assert!(!is_disc_only("Media/$SystemUpdate") && !is_disc_only("default.xbe"));
    }

    #[test]
    fn folder_names_drop_the_image_extension() {
        assert_eq!(folder_name(Path::new("C:/g/Halo 2.iso")), "Halo 2");
        assert_eq!(folder_name(Path::new("Halo 2.XISO")), "Halo 2");
        assert_eq!(folder_name(Path::new("Halo 2.xiso.iso")), "Halo 2");
        assert_eq!(folder_name(Path::new(".iso")), ".iso");
        assert!(is_image_name("A.ISO") && is_image_name("b.xiso") && !is_image_name("c.zip"));
    }

    #[test]
    fn the_cache_follows_the_file() {
        let dir = scratch("cache");
        let path = dir.join("c.iso");
        write_image(&path, 0);
        let a = cached(&path).unwrap();
        assert!(Arc::ptr_eq(&a, &cached(&path).unwrap()));
        // A different file with the same name is read afresh.
        write_image(&path, BASES[1]);
        let b = cached(&path).unwrap();
        assert!(!Arc::ptr_eq(&a, &b));
        assert_eq!(
            b.find("Media/a.bin").unwrap().offset,
            BASES[1] + 41 * SECTOR
        );
        let _ = std::fs::remove_dir_all(dir);
    }
}
