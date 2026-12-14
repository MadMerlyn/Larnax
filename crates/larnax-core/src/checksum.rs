//! Checking downloaded files against checksum files found next to them:
//! `.sfv` (CRC32), `.md5`, `.sha1`, `.sha256`, and `MD5SUMS`-style lists.
//!
//! A checksum file lists names relative to its own folder. A file is
//! checked against the lists in its own folder and the one above it (where
//! a list such as `SHA256SUMS` may name it as `folder/file`).

use std::fs::File;
use std::io::Read;
use std::path::{Path, PathBuf};

use md5::Digest;

/// Checksum files bigger than this aren't read.
const MAX_LIST_BYTES: u64 = 4 * 1024 * 1024;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Algo {
    Crc32,
    Md5,
    Sha1,
    Sha256,
}

impl Algo {
    pub fn label(self) -> &'static str {
        match self {
            Algo::Crc32 => "CRC32",
            Algo::Md5 => "MD5",
            Algo::Sha1 => "SHA-1",
            Algo::Sha256 => "SHA-256",
        }
    }

    fn from_hex_len(n: usize) -> Option<Self> {
        match n {
            8 => Some(Algo::Crc32),
            32 => Some(Algo::Md5),
            40 => Some(Algo::Sha1),
            64 => Some(Algo::Sha256),
            _ => None,
        }
    }
}

/// One line of a checksum file: a name (relative, `/`-separated) and the
/// expected hash in lower-case hex.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Entry {
    pub name: String,
    pub algo: Algo,
    pub hash: String,
}

/// Whether a file name looks like a checksum list.
pub fn is_checksum_file(name: &str) -> bool {
    let lower = name.to_lowercase();
    [
        ".sfv",
        ".md5",
        ".sha1",
        ".sha256",
        ".md5sum",
        ".sha1sum",
        ".sha256sum",
    ]
    .iter()
    .any(|ext| lower.ends_with(ext))
        || matches!(
            lower.trim_end_matches(".txt"),
            "md5sums" | "sha1sums" | "sha256sums" | "checksums"
        )
}

fn is_hex(s: &str) -> bool {
    !s.is_empty() && s.bytes().all(|b| b.is_ascii_hexdigit())
}

fn clean_name(name: &str) -> String {
    name.trim()
        .trim_start_matches("./")
        .trim_start_matches(".\\")
        .replace('\\', "/")
}

/// Reads a checksum list. `file_name` decides the format: SFV for `.sfv`
/// (`name CRC32`), otherwise `hash  name` / `hash *name` lines (as written
/// by md5sum and friends) or BSD-style `MD5 (name) = hash`.
pub fn parse(file_name: &str, text: &str) -> Vec<Entry> {
    let sfv = file_name.to_lowercase().ends_with(".sfv");
    let mut out = Vec::new();
    for line in text.lines() {
        let line = line.trim_start_matches('\u{feff}').trim();
        if line.is_empty() || line.starts_with(';') || line.starts_with('#') {
            continue;
        }
        if sfv {
            if let Some((name, hash)) = line.rsplit_once(char::is_whitespace)
                && hash.len() == 8
                && is_hex(hash)
            {
                out.push(Entry {
                    name: clean_name(name),
                    algo: Algo::Crc32,
                    hash: hash.to_lowercase(),
                });
            }
            continue;
        }
        // BSD style: "SHA256 (name) = hash".
        if let Some((left, hash)) = line.rsplit_once(") = ")
            && let Some((_, name)) = left.split_once(" (")
        {
            let hash = hash.trim();
            if is_hex(hash)
                && let Some(algo) = Algo::from_hex_len(hash.len())
            {
                out.push(Entry {
                    name: clean_name(name),
                    algo,
                    hash: hash.to_lowercase(),
                });
            }
            continue;
        }
        // GNU style: "hash  name" or "hash *name".
        if let Some((hash, name)) = line.split_once(char::is_whitespace)
            && is_hex(hash)
            && let Some(algo) = Algo::from_hex_len(hash.len())
            && algo != Algo::Crc32
        {
            let name = name.trim_start();
            let name = name.strip_prefix('*').unwrap_or(name);
            out.push(Entry {
                name: clean_name(name),
                algo,
                hash: hash.to_lowercase(),
            });
        }
    }
    out
}

/// What a file was checked against.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Expected {
    pub algo: Algo,
    pub hash: String,
    /// The checksum file that lists it.
    pub list: PathBuf,
}

/// Names are compared without regard to case: lists made on Windows often
/// differ in case from the files they describe.
fn same_name(a: &str, b: &str) -> bool {
    a.to_lowercase() == b.to_lowercase()
}

/// Looks for `file` in the checksum lists in its folder and the folder
/// above. `also` is another name it may be listed under (the name it had
/// on the server, if it had to be changed for this computer).
pub fn find_expected(file: &Path, also: Option<&str>) -> Option<Expected> {
    let dir = file.parent()?;
    let name = file.file_name()?.to_string_lossy().into_owned();
    let names: Vec<&str> = std::iter::once(name.as_str()).chain(also).collect();
    let folder = dir.file_name().map(|n| n.to_string_lossy().into_owned());
    let mut places = vec![(dir.to_path_buf(), None)];
    if let (Some(parent), Some(folder)) = (dir.parent(), folder) {
        places.push((parent.to_path_buf(), Some(folder)));
    }
    for (place, prefix) in places {
        let Ok(read) = std::fs::read_dir(&place) else {
            continue;
        };
        let mut lists: Vec<PathBuf> = read
            .filter_map(|e| e.ok())
            .filter(|e| e.file_type().is_ok_and(|t| t.is_file()))
            .filter(|e| is_checksum_file(&e.file_name().to_string_lossy()))
            .filter(|e| e.metadata().is_ok_and(|m| m.len() <= MAX_LIST_BYTES))
            .map(|e| e.path())
            .collect();
        lists.sort();
        for list in lists {
            let Ok(text) = std::fs::read(&list) else {
                continue;
            };
            let text = String::from_utf8_lossy(&text);
            let list_name = list.file_name().unwrap_or_default().to_string_lossy();
            for e in parse(&list_name, &text) {
                let hit = names.iter().any(|n| match &prefix {
                    None => same_name(&e.name, n),
                    Some(folder) => same_name(&e.name, &format!("{folder}/{n}")),
                });
                if hit {
                    return Some(Expected {
                        algo: e.algo,
                        hash: e.hash,
                        list,
                    });
                }
            }
        }
    }
    None
}

/// Hashes a file, reporting (bytes done, total) as it goes.
pub fn hash_file(
    path: &Path,
    algo: Algo,
    mut progress: impl FnMut(u64, u64),
) -> std::io::Result<String> {
    let mut f = File::open(path)?;
    let total = f.metadata()?.len();
    let mut buf = vec![0u8; 1024 * 1024];
    let mut done = 0u64;
    let mut crc = crc32fast::Hasher::new();
    let mut md5 = md5::Md5::new();
    let mut sha1 = sha1::Sha1::new();
    let mut sha256 = sha2::Sha256::new();
    loop {
        let n = f.read(&mut buf)?;
        if n == 0 {
            break;
        }
        let chunk = &buf[..n];
        match algo {
            Algo::Crc32 => crc.update(chunk),
            Algo::Md5 => md5.update(chunk),
            Algo::Sha1 => sha1.update(chunk),
            Algo::Sha256 => sha256.update(chunk),
        }
        done += n as u64;
        progress(done, total);
    }
    let hex = |bytes: &[u8]| bytes.iter().map(|b| format!("{b:02x}")).collect::<String>();
    Ok(match algo {
        Algo::Crc32 => format!("{:08x}", crc.finalize()),
        Algo::Md5 => hex(&md5.finalize()),
        Algo::Sha1 => hex(&sha1.finalize()),
        Algo::Sha256 => hex(&sha256.finalize()),
    })
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Verdict {
    /// No checksum file lists it.
    Unlisted,
    Match(Expected),
    Mismatch {
        expected: Expected,
        got: String,
    },
}

/// Checks `file` against the checksum lists near it.
pub fn verify(
    file: &Path,
    also: Option<&str>,
    progress: impl FnMut(u64, u64),
) -> std::io::Result<Verdict> {
    let Some(expected) = find_expected(file, also) else {
        return Ok(Verdict::Unlisted);
    };
    let got = hash_file(file, expected.algo, progress)?;
    Ok(if got == expected.hash {
        Verdict::Match(expected)
    } else {
        Verdict::Mismatch { expected, got }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scratch() -> PathBuf {
        let d = std::env::temp_dir().join(format!("larnax-sum-{}", fastrand::u64(..)));
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn known_hashes() {
        let d = scratch();
        let f = d.join("abc.txt");
        std::fs::write(&f, "abc").unwrap();
        let h = |a| hash_file(&f, a, |_, _| {}).unwrap();
        assert_eq!(h(Algo::Crc32), "352441c2");
        assert_eq!(h(Algo::Md5), "900150983cd24fb0d6963f7d28e17f72");
        assert_eq!(h(Algo::Sha1), "a9993e364706816aba3e25717850c26c9cd0d89d");
        assert_eq!(
            h(Algo::Sha256),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
        let _ = std::fs::remove_dir_all(d);
    }

    #[test]
    fn parses_sfv() {
        let e = parse(
            "game.sfv",
            "; made by somebody\r\nGame Disc 1.iso 352441C2\r\nbad line\r\nCD2\\track.bin DEADBEEF\r\n",
        );
        assert_eq!(e.len(), 2);
        assert_eq!(e[0].name, "Game Disc 1.iso");
        assert_eq!(e[0].hash, "352441c2");
        assert_eq!(e[1].name, "CD2/track.bin");
    }

    #[test]
    fn parses_gnu_and_bsd_lists() {
        let e = parse(
            "SHA256SUMS",
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad *app/default.xbe\n\
             900150983cd24fb0d6963f7d28e17f72  name with  spaces.zip\n\
             MD5 (other.zip) = 900150983CD24FB0D6963F7D28E17F72\n",
        );
        assert_eq!(e.len(), 3);
        assert_eq!(
            (e[0].algo, e[0].name.as_str()),
            (Algo::Sha256, "app/default.xbe")
        );
        assert_eq!(
            (e[1].algo, e[1].name.as_str()),
            (Algo::Md5, "name with  spaces.zip")
        );
        assert_eq!((e[2].algo, e[2].name.as_str()), (Algo::Md5, "other.zip"));
        assert_eq!(e[2].hash, "900150983cd24fb0d6963f7d28e17f72");
    }

    #[test]
    fn recognises_list_names() {
        for n in [
            "x.sfv",
            "X.MD5",
            "a.sha256",
            "SHA256SUMS",
            "md5sums.txt",
            "b.sha1sum",
        ] {
            assert!(is_checksum_file(n), "{n}");
        }
        for n in ["x.zip", "readme.txt", "sums.doc"] {
            assert!(!is_checksum_file(n), "{n}");
        }
    }

    #[test]
    fn verifies_against_lists_here_and_above() {
        let d = scratch();
        let sub = d.join("Disc");
        std::fs::create_dir_all(&sub).unwrap();
        let good = sub.join("good.bin");
        let bad = sub.join("bad.bin");
        let deep = sub.join("deep.bin");
        let none = sub.join("none.bin");
        for f in [&good, &bad, &deep, &none] {
            std::fs::write(f, "abc").unwrap();
        }
        std::fs::write(
            sub.join("disc.sfv"),
            "GOOD.BIN 352441c2\nbad.bin 00000000\n",
        )
        .unwrap();
        std::fs::write(
            d.join("MD5SUMS"),
            "900150983cd24fb0d6963f7d28e17f72  Disc/deep.bin\n",
        )
        .unwrap();
        let v = |f: &Path| verify(f, None, |_, _| {}).unwrap();
        assert!(matches!(v(&good), Verdict::Match(e) if e.algo == Algo::Crc32));
        assert!(matches!(v(&bad), Verdict::Mismatch { got, .. } if got == "352441c2"));
        assert!(matches!(v(&deep), Verdict::Match(e) if e.algo == Algo::Md5));
        assert_eq!(v(&none), Verdict::Unlisted);
        // Listed under the name it had on the server.
        let renamed = sub.join("renamed.bin");
        std::fs::write(&renamed, "abc").unwrap();
        assert!(matches!(
            verify(&renamed, Some("good.bin"), |_, _| {}).unwrap(),
            Verdict::Match(_)
        ));
        let _ = std::fs::remove_dir_all(d);
    }
}
