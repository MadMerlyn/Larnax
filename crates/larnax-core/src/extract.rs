//! Unpacking downloaded archives: zip and 7z built in, RAR through 7-Zip or
//! WinRAR when one is installed. (The free UnRAR code can't be built into
//! a GPL program, and nothing else reads RAR well.)
//!
//! An archive unpacks into a folder named after it, next to it. If
//! everything in the archive sits in one top-level folder, that folder is
//! used instead, so `App.zip` holding `App/…` gives `App/`, not `App/App/`.

use std::fs;
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::process::Command;

use crate::engine::safe_local_name;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Zip,
    SevenZip,
    Rar,
}

/// What kind of archive `name` is, if it's one Larnax unpacks. Only the
/// first part of a multi-part RAR counts; the tool finds the rest.
pub fn kind(name: &str) -> Option<Kind> {
    let lower = name.to_lowercase();
    if lower.ends_with(".zip") {
        Some(Kind::Zip)
    } else if lower.ends_with(".7z") {
        Some(Kind::SevenZip)
    } else if lower.ends_with(".rar") {
        // "x.part2.rar" and later parts are read along with part 1.
        match part_number(&lower) {
            Some(n) if n > 1 => None,
            _ => Some(Kind::Rar),
        }
    } else {
        None
    }
}

fn part_number(lower: &str) -> Option<u32> {
    let stem = lower.strip_suffix(".rar")?;
    let (_, part) = stem.rsplit_once(".part")?;
    part.parse().ok()
}

/// The folder name an archive unpacks into: its name without the extension
/// (and without ".part1" for a multi-part RAR).
pub fn folder_name(archive_name: &str) -> String {
    let stem = match archive_name.rfind('.') {
        Some(dot) if dot > 0 => &archive_name[..dot],
        _ => archive_name,
    };
    let lower = stem.to_lowercase();
    let stem = match lower.rfind(".part") {
        Some(i) if lower[i + 5..].chars().all(|c| c.is_ascii_digit()) && i > 0 => &stem[..i],
        _ => stem,
    };
    safe_local_name(stem)
}

#[derive(Debug)]
pub enum Outcome {
    /// Unpacked into this folder.
    Extracted { folder: PathBuf, bytes: u64 },
    /// It's a RAR and neither 7-Zip nor WinRAR is installed.
    NoTool,
}

/// A program that can unpack RAR files, if one is installed.
pub fn rar_tool() -> Option<PathBuf> {
    let mut candidates: Vec<PathBuf> = Vec::new();
    if cfg!(windows) {
        for base in ["ProgramFiles", "ProgramFiles(x86)", "ProgramW6432"] {
            if let Some(dir) = std::env::var_os(base) {
                let dir = PathBuf::from(dir);
                candidates.push(dir.join("7-Zip").join("7z.exe"));
                candidates.push(dir.join("WinRAR").join("UnRAR.exe"));
            }
        }
    }
    let exe = if cfg!(windows) { ".exe" } else { "" };
    if let Some(path) = std::env::var_os("PATH") {
        for dir in std::env::split_paths(&path) {
            for name in ["7z", "7zz", "unrar"] {
                candidates.push(dir.join(format!("{name}{exe}")));
            }
        }
    }
    candidates.into_iter().find(|p| p.is_file())
}

/// Unpacks `archive` next to itself. `progress` gets (bytes done, total)
/// when the size is known up front (zip and 7z).
pub fn extract(archive: &Path, mut progress: impl FnMut(u64, u64)) -> Result<Outcome, String> {
    let name = archive
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    let kind = kind(&name).ok_or("not an archive Larnax unpacks")?;
    let parent = archive.parent().ok_or("archive has no folder")?;
    let target = parent.join(folder_name(&name));
    // Unpack into a work folder first, so a failure leaves nothing half done.
    let work = parent.join(format!("{}.extracting", folder_name(&name)));
    if work.exists() {
        fs::remove_dir_all(&work).map_err(|e| e.to_string())?;
    }
    fs::create_dir_all(&work).map_err(|e| e.to_string())?;

    let result = match kind {
        Kind::Zip => unzip(archive, &work, &mut progress),
        Kind::SevenZip => un7z(archive, &work, &mut progress),
        Kind::Rar => match rar_tool() {
            Some(tool) => unrar(&tool, archive, &work),
            None => {
                let _ = fs::remove_dir_all(&work);
                return Ok(Outcome::NoTool);
            }
        },
    };
    let bytes = match result {
        Ok(b) => b,
        Err(e) => {
            let _ = fs::remove_dir_all(&work);
            return Err(e);
        }
    };
    let folder = settle(&work, &target).map_err(|e| e.to_string())?;
    Ok(Outcome::Extracted { folder, bytes })
}

/// Moves the unpacked files from `work` into place and returns the folder.
fn settle(work: &Path, target: &Path) -> io::Result<PathBuf> {
    let entries: Vec<PathBuf> = fs::read_dir(work)?
        .filter_map(|e| e.ok().map(|e| e.path()))
        .collect();
    let parent = target.parent().expect("target has a parent");
    // One folder at the top: use it directly.
    let (from, to) = match entries.as_slice() {
        [only] if only.is_dir() => (only.clone(), parent.join(only.file_name().expect("named"))),
        _ => (work.to_path_buf(), target.to_path_buf()),
    };
    if to.exists() {
        // Unpacked before: merge over it.
        merge(&from, &to)?;
        fs::remove_dir_all(work)?;
    } else {
        fs::rename(&from, &to)?;
        if work.exists() {
            fs::remove_dir_all(work)?;
        }
    }
    Ok(to)
}

/// Moves everything in `from` into `to`, replacing files with the same name.
fn merge(from: &Path, to: &Path) -> io::Result<()> {
    fs::create_dir_all(to)?;
    for entry in fs::read_dir(from)? {
        let entry = entry?;
        let src = entry.path();
        let dst = to.join(entry.file_name());
        if src.is_dir() {
            merge(&src, &dst)?;
        } else {
            if dst.is_dir() {
                fs::remove_dir_all(&dst)?;
            }
            fs::rename(&src, &dst)?;
        }
    }
    Ok(())
}

/// The path an archive entry unpacks to inside `dest`, or `None` if its name
/// would land outside it. Each part is also made safe for the local disk
/// (no `:` that Windows would treat as a data stream, and so on).
fn entry_path(dest: &Path, name: &str) -> Option<PathBuf> {
    // Split by hand: on Windows `Path` would read "a:b" as a drive.
    let mut out = dest.to_path_buf();
    let mut any = false;
    for part in name.split(['/', '\\']) {
        match part {
            "" | "." => {}
            ".." => return None,
            p => {
                out.push(safe_local_name(p));
                any = true;
            }
        }
    }
    any.then_some(out)
}

fn unzip(archive: &Path, dest: &Path, progress: &mut impl FnMut(u64, u64)) -> Result<u64, String> {
    let file = fs::File::open(archive).map_err(|e| e.to_string())?;
    let mut zip = zip::ZipArchive::new(io::BufReader::new(file)).map_err(|e| e.to_string())?;
    let mut total = 0u64;
    for i in 0..zip.len() {
        total += zip.by_index_raw(i).map(|f| f.size()).unwrap_or(0);
    }
    let mut done = 0u64;
    let mut buf = vec![0u8; 64 * 1024];
    for i in 0..zip.len() {
        let mut entry = zip.by_index(i).map_err(|e| e.to_string())?;
        let name = entry.name().map_err(|e| e.to_string())?.into_owned();
        let Some(path) = entry_path(dest, &name) else {
            continue; // an unsafe name: skipped
        };
        if entry.is_dir() {
            fs::create_dir_all(&path).map_err(|e| e.to_string())?;
            continue;
        }
        if let Some(dir) = path.parent() {
            fs::create_dir_all(dir).map_err(|e| e.to_string())?;
        }
        let mut out = fs::File::create(&path).map_err(|e| format!("{}: {e}", path.display()))?;
        loop {
            let n = entry.read(&mut buf).map_err(|e| e.to_string())?;
            if n == 0 {
                break;
            }
            out.write_all(&buf[..n]).map_err(|e| e.to_string())?;
            done += n as u64;
            progress(done, total);
        }
    }
    Ok(done)
}

fn un7z(archive: &Path, dest: &Path, progress: &mut impl FnMut(u64, u64)) -> Result<u64, String> {
    let total: u64 = sevenz_rust2::Archive::open(archive)
        .map(|a| a.files.iter().map(|f| f.size()).sum())
        .map_err(|e| e.to_string())?;
    let mut done = 0u64;
    let mut buf = vec![0u8; 64 * 1024];
    sevenz_rust2::decompress_file_with_extract_fn(archive, dest, |entry, reader, _| {
        // Our own path rules, so names are handled as for zip.
        let Some(path) = entry_path(dest, entry.name()) else {
            return Ok(true);
        };
        if entry.is_directory() {
            fs::create_dir_all(&path)?;
            return Ok(true);
        }
        if let Some(dir) = path.parent() {
            fs::create_dir_all(dir)?;
        }
        let mut out = fs::File::create(&path)?;
        if entry.has_stream() {
            loop {
                let n = reader.read(&mut buf)?;
                if n == 0 {
                    break;
                }
                out.write_all(&buf[..n])?;
                done += n as u64;
                progress(done, total);
            }
        }
        Ok(true)
    })
    .map_err(|e| e.to_string())?;
    Ok(done)
}

fn unrar(tool: &Path, archive: &Path, dest: &Path) -> Result<u64, String> {
    let name = tool
        .file_stem()
        .map(|s| s.to_string_lossy().to_lowercase())
        .unwrap_or_default();
    let mut cmd = Command::new(tool);
    if name.starts_with("unrar") {
        // x: keep folders, -o+: overwrite, -y: yes to all, -idq: quiet.
        cmd.args(["x", "-o+", "-y", "-idq"])
            .arg(archive)
            .arg(format!("{}{}", dest.display(), std::path::MAIN_SEPARATOR));
    } else {
        // 7-Zip: x keeps folders, -y yes to all, -o<dir> output folder.
        cmd.args(["x", "-y", "-bd"])
            .arg(format!("-o{}", dest.display()))
            .arg(archive);
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    let out = cmd
        .output()
        .map_err(|e| format!("{}: {e}", tool.display()))?;
    if !out.status.success() {
        let text = String::from_utf8_lossy(&out.stderr);
        let line = text
            .lines()
            .rev()
            .find(|l| !l.trim().is_empty())
            .unwrap_or("");
        return Err(format!("{} failed: {}", tool.display(), line.trim()));
    }
    Ok(dir_size(dest))
}

fn dir_size(dir: &Path) -> u64 {
    fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| {
            let p = e.path();
            if p.is_dir() {
                dir_size(&p)
            } else {
                e.metadata().map(|m| m.len()).unwrap_or(0)
            }
        })
        .sum()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn kinds() {
        assert_eq!(kind("App.ZIP"), Some(Kind::Zip));
        assert_eq!(kind("x.7z"), Some(Kind::SevenZip));
        assert_eq!(kind("x.rar"), Some(Kind::Rar));
        assert_eq!(kind("x.part1.rar"), Some(Kind::Rar));
        assert_eq!(kind("x.part02.rar"), None);
        assert_eq!(kind("readme.txt"), None);
    }

    #[test]
    fn folder_names() {
        assert_eq!(folder_name("App v1.2.zip"), "App v1.2");
        assert_eq!(folder_name("Big.part1.rar"), "Big");
        assert_eq!(folder_name("Game: Deluxe.7z"), "Game_ Deluxe");
    }

    #[test]
    fn entry_paths_stay_inside() {
        let d = Path::new("out");
        assert_eq!(entry_path(d, "a/b.txt"), Some(d.join("a").join("b.txt")));
        assert_eq!(entry_path(d, "a\\b.txt"), Some(d.join("a").join("b.txt")));
        assert_eq!(entry_path(d, "../evil"), None);
        // A leading slash or drive still lands inside.
        assert_eq!(entry_path(d, "/abs"), Some(d.join("abs")));
        assert_eq!(entry_path(d, "C:/x"), Some(d.join("C_").join("x")));
        assert_eq!(entry_path(d, "a:b"), Some(d.join("a_b")));
    }

    fn scratch() -> PathBuf {
        let d = std::env::temp_dir().join(format!("larnax-x-{}", fastrand::u64(..)));
        fs::create_dir_all(&d).unwrap();
        d
    }

    fn make_zip(path: &Path, files: &[(&str, &[u8])]) {
        let mut w = zip::ZipWriter::new(fs::File::create(path).unwrap());
        for (name, data) in files {
            w.start_file(*name, zip::write::SimpleFileOptions::default())
                .unwrap();
            w.write_all(data).unwrap();
        }
        w.finish().unwrap();
    }

    #[test]
    fn a_single_top_folder_is_used_directly() {
        let d = scratch();
        let a = d.join("Pack v1.zip");
        make_zip(
            &a,
            &[("App/default.xbe", b"xbe"), ("App/media/x.png", b"png")],
        );
        let Outcome::Extracted { folder, bytes } = extract(&a, |_, _| {}).unwrap() else {
            panic!("expected extraction");
        };
        assert_eq!(folder, d.join("App"));
        assert_eq!(bytes, 6);
        assert_eq!(fs::read(folder.join("default.xbe")).unwrap(), b"xbe");
        assert!(!d.join("Pack v1.extracting").exists());
        let _ = fs::remove_dir_all(d);
    }

    #[test]
    fn loose_files_go_into_a_folder_named_after_the_archive() {
        let d = scratch();
        let a = d.join("Tools.zip");
        make_zip(
            &a,
            &[("a.txt", b"a"), ("sub/b.txt", b"b"), ("../evil.txt", b"x")],
        );
        let Outcome::Extracted { folder, .. } = extract(&a, |_, _| {}).unwrap() else {
            panic!("expected extraction");
        };
        assert_eq!(folder, d.join("Tools"));
        assert!(folder.join("sub").join("b.txt").is_file());
        assert!(!d.join("evil.txt").exists(), "zip-slip entry skipped");
        // Again: merges over what's there.
        extract(&a, |_, _| {}).unwrap();
        assert!(folder.join("a.txt").is_file());
        let _ = fs::remove_dir_all(d);
    }

    #[test]
    fn a_broken_archive_leaves_nothing_behind() {
        let d = scratch();
        let a = d.join("bad.zip");
        fs::write(&a, b"not a zip").unwrap();
        assert!(extract(&a, |_, _| {}).is_err());
        assert!(!d.join("bad").exists());
        assert!(!d.join("bad.extracting").exists());
        let _ = fs::remove_dir_all(d);
    }

    /// RAR goes through an installed tool. 7-Zip reads a file by its content,
    /// so a zip named .rar checks the plumbing where 7-Zip is installed.
    #[test]
    fn rar_goes_through_an_installed_tool() {
        let Some(tool) = rar_tool() else {
            eprintln!("no 7-Zip or WinRAR; skipped");
            return;
        };
        if !tool.to_string_lossy().to_lowercase().contains("7z") {
            return;
        }
        let d = scratch();
        let a = d.join("Packed.rar");
        make_zip(&a, &[("x.txt", b"hello")]);
        let Outcome::Extracted { folder, bytes } = extract(&a, |_, _| {}).unwrap() else {
            panic!("expected extraction");
        };
        assert_eq!(folder, d.join("Packed"));
        assert_eq!(bytes, 5);
        let _ = fs::remove_dir_all(d);
    }

    #[test]
    fn seven_zip_round_trip() {
        let d = scratch();
        let src = d.join("src");
        fs::create_dir_all(src.join("inner")).unwrap();
        fs::write(src.join("inner").join("f.bin"), vec![7u8; 5000]).unwrap();
        let a = d.join("thing.7z");
        sevenz_rust2::compress_to_path(&src, &a).unwrap();
        let Outcome::Extracted { folder, bytes } = extract(&a, |_, _| {}).unwrap() else {
            panic!("expected extraction");
        };
        assert_eq!(bytes, 5000);
        assert!(dir_size(&folder) == 5000);
        let _ = fs::remove_dir_all(d);
    }
}
