//! Finding out that a newer Larnax has been released, and (on Windows)
//! putting it in place.
//!
//! Releases are made on GitHub. The newest published one says its version
//! (its tag, `v0.5.4`) and lists its files, each with a SHA-256 checksum;
//! the release also carries `SHA256SUMS.txt`. A file is only offered for
//! installing when its checksum is known, and it is only used when what was
//! downloaded has exactly that size and checksum. Releases aren't signed,
//! so this guards against a damaged or tampered download, not against
//! someone who controls the release itself.
//!
//! Replacing the program works because Windows lets a running program be
//! renamed: the old one is moved aside, the new one takes its name, and the
//! caller starts it and exits. Other systems are only told there is a new
//! version (an app bundle can't be patched without breaking its signature).

use std::fs;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::time::Duration;

use serde::Deserialize;
use sha2::{Digest, Sha256};

pub const REPO: &str = "MadMerlyn/Larnax";
const API: &str = "https://api.github.com/repos/MadMerlyn/Larnax/releases/latest";
/// Where a release's files must be served from.
const RELEASES: &str = "https://github.com/MadMerlyn/Larnax/releases/";
/// For trying updates without a real release: in a debug build only,
/// `LARNAX_UPDATE_BASE=http://127.0.0.1:8099/` makes that address stand in
/// for GitHub (the newest release is `<base>latest.json`, and its files are
/// under `<base>`). A release build ignores it.
fn test_base() -> Option<String> {
    if cfg!(debug_assertions) {
        std::env::var("LARNAX_UPDATE_BASE")
            .ok()
            .filter(|b| b.starts_with("http://127.0.0.1") || b.starts_with("http://localhost"))
    } else {
        None
    }
}

fn api() -> String {
    test_base().map_or_else(|| API.to_string(), |b| format!("{b}latest.json"))
}

fn releases() -> String {
    test_base().unwrap_or_else(|| RELEASES.to_string())
}

/// No release file is bigger than this.
const MAX_FILE: u64 = 300 * 1024 * 1024;
const MAX_TEXT: u64 = 2 * 1024 * 1024;

/// The part of a release's file name that says which system it is for,
/// for the system this is running on (`None`: no build to offer).
pub fn platform() -> Option<&'static str> {
    if cfg!(all(target_os = "windows", target_arch = "x86_64")) {
        Some("windows-x64")
    } else if cfg!(all(target_os = "linux", target_arch = "x86_64")) {
        Some("linux-x64")
    } else if cfg!(target_os = "macos") {
        Some("macos-universal")
    } else {
        None
    }
}

/// Whether this system can put a new version in place by itself.
pub fn can_install() -> bool {
    cfg!(all(target_os = "windows", target_arch = "x86_64"))
}

/// `1.2.3` or `v1.2.3` (a missing patch number is 0) as numbers.
fn parts(v: &str) -> Option<[u64; 3]> {
    let v = v.trim().trim_start_matches('v');
    let mut it = v.split('.');
    let major = it.next()?.parse().ok()?;
    let minor = it.next()?.parse().ok()?;
    let patch = match it.next() {
        Some(p) => p.parse().ok()?,
        None => 0,
    };
    it.next().is_none().then_some([major, minor, patch])
}

/// Whether version `a` is newer than `b`. Anything that isn't a plain
/// version number (a pre-release, say) is never newer.
pub fn newer(a: &str, b: &str) -> bool {
    matches!((parts(a), parts(b)), (Some(x), Some(y)) if x > y)
}

/// A file in a release that can be installed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Asset {
    pub name: String,
    pub url: String,
    pub size: u64,
    /// Lower-case hex.
    pub sha256: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Release {
    /// Without the leading `v`.
    pub version: String,
    /// The release's notes, cut to a sensible length.
    pub notes: String,
    /// The release's page, to open in a browser.
    pub page: String,
    /// The file for this system, when there is one with a known checksum.
    pub asset: Option<Asset>,
}

#[derive(Deserialize)]
struct Api {
    tag_name: String,
    #[serde(default)]
    body: Option<String>,
    #[serde(default)]
    html_url: String,
    #[serde(default)]
    draft: bool,
    #[serde(default)]
    prerelease: bool,
    #[serde(default)]
    assets: Vec<ApiAsset>,
}

#[derive(Deserialize)]
struct ApiAsset {
    name: String,
    #[serde(default)]
    size: u64,
    #[serde(default)]
    browser_download_url: String,
    #[serde(default)]
    digest: Option<String>,
}

/// How files are fetched; tests use a fake.
pub trait Fetch {
    /// The text at `url`; `None` if there is no such page (404).
    fn text(&self, url: &str) -> Result<Option<String>, String>;
    /// Writes up to `max` bytes of the file at `url` to `out`, reporting
    /// the bytes so far. Returns how many.
    fn file(
        &self,
        url: &str,
        out: &mut dyn Write,
        max: u64,
        progress: &mut dyn FnMut(u64),
    ) -> Result<u64, String>;
}

/// The real thing: HTTPS to GitHub.
pub struct Web {
    /// For short pages.
    agent: ureq::Agent,
    /// For release files, which can take a while on a slow line.
    big: ureq::Agent,
}

impl Web {
    pub fn new() -> Self {
        let make = |total: u64| -> ureq::Agent {
            ureq::Agent::config_builder()
                .timeout_global(Some(Duration::from_secs(total)))
                .timeout_connect(Some(Duration::from_secs(15)))
                .user_agent(concat!("Larnax/", env!("CARGO_PKG_VERSION")))
                .https_only(test_base().is_none() && crate::store::test_base().is_none())
                .build()
                .into()
        };
        Self {
            agent: make(60),
            // Half an hour: a 20 MB file still arrives at 12 KB/s.
            big: make(1800),
        }
    }
}

impl Default for Web {
    fn default() -> Self {
        Self::new()
    }
}

fn describe(e: ureq::Error) -> String {
    match e {
        ureq::Error::StatusCode(code) => format!("GitHub replied {code}"),
        other => format!("couldn't reach GitHub: {other}"),
    }
}

impl Fetch for Web {
    fn text(&self, url: &str) -> Result<Option<String>, String> {
        match self
            .agent
            .get(url)
            .header("Accept", "application/json")
            .call()
        {
            Ok(mut r) => r
                .body_mut()
                .with_config()
                .limit(MAX_TEXT)
                .read_to_string()
                .map(Some)
                .map_err(describe),
            Err(ureq::Error::StatusCode(404)) => Ok(None),
            Err(e) => Err(describe(e)),
        }
    }

    fn file(
        &self,
        url: &str,
        out: &mut dyn Write,
        max: u64,
        progress: &mut dyn FnMut(u64),
    ) -> Result<u64, String> {
        let mut r = self.big.get(url).call().map_err(describe)?;
        let mut body = r.body_mut().as_reader();
        let mut buf = vec![0u8; 64 * 1024];
        let mut got = 0u64;
        loop {
            let n = body.read(&mut buf).map_err(|e| e.to_string())?;
            if n == 0 {
                return Ok(got);
            }
            got += n as u64;
            if got > max {
                return Err("the download is larger than expected".into());
            }
            out.write_all(&buf[..n]).map_err(|e| e.to_string())?;
            progress(got);
        }
    }
}

fn is_hex_sha256(s: &str) -> bool {
    s.len() == 64 && s.bytes().all(|b| b.is_ascii_hexdigit())
}

/// The checksum `SHA256SUMS.txt` lists for `name`.
fn from_sums(sums: &str, name: &str) -> Option<String> {
    sums.lines().find_map(|line| {
        let (hash, file) = line.split_once(char::is_whitespace)?;
        let file = file.trim().trim_start_matches('*');
        (file == name && is_hex_sha256(hash)).then(|| hash.to_lowercase())
    })
}

/// Looks for a release newer than `current`. `Ok(None)`: this is the
/// newest, or nothing has been released.
pub fn check(
    http: &impl Fetch,
    current: &str,
    platform: Option<&str>,
) -> Result<Option<Release>, String> {
    let Some(text) = http.text(&api())? else {
        return Ok(None);
    };
    let api: Api = serde_json::from_str(&text).map_err(|e| format!("unreadable reply: {e}"))?;
    if api.draft || api.prerelease || !newer(&api.tag_name, current) {
        return Ok(None);
    }
    let version = api.tag_name.trim_start_matches('v').to_string();
    let page = if api.html_url.starts_with(&releases()) {
        api.html_url.clone()
    } else {
        format!("{}tag/{}", releases(), api.tag_name)
    };
    let mut notes = api.body.unwrap_or_default();
    if notes.len() > 5000 {
        let mut cut = 5000;
        while !notes.is_char_boundary(cut) {
            cut -= 1;
        }
        notes.truncate(cut);
    }
    let asset = match platform {
        Some(p) => pick_asset(http, &api.assets, &version, p)?,
        None => None,
    };
    Ok(Some(Release {
        version,
        notes,
        page,
        asset,
    }))
}

fn pick_asset(
    http: &impl Fetch,
    assets: &[ApiAsset],
    version: &str,
    platform: &str,
) -> Result<Option<Asset>, String> {
    let wanted = format!("Larnax-{version}-{platform}.");
    let Some(a) = assets.iter().find(|a| a.name.starts_with(&wanted)) else {
        return Ok(None);
    };
    // Only from this project's releases, over HTTPS, and of a sane size.
    if !a.browser_download_url.starts_with(&releases()) || a.size == 0 || a.size > MAX_FILE {
        return Ok(None);
    }
    let digest = a
        .digest
        .as_deref()
        .and_then(|d| d.strip_prefix("sha256:"))
        .filter(|d| is_hex_sha256(d))
        .map(str::to_lowercase);
    let listed = match assets.iter().find(|s| s.name == "SHA256SUMS.txt") {
        Some(s) if s.browser_download_url.starts_with(&releases()) => http
            .text(&s.browser_download_url)?
            .and_then(|t| from_sums(&t, &a.name)),
        _ => None,
    };
    let sha256 = match (digest, listed) {
        (Some(d), Some(l)) if d != l => {
            return Err("the release's two checksums for the download disagree".into());
        }
        (Some(c), _) | (None, Some(c)) => c,
        (None, None) => return Ok(None),
    };
    Ok(Some(Asset {
        name: a.name.clone(),
        url: a.browser_download_url.clone(),
        size: a.size,
        sha256,
    }))
}

/// Downloads `asset` into `dir` and returns its path, once what arrived has
/// the size and checksum the release says. Nothing is left behind on failure.
pub fn download(
    http: &impl Fetch,
    asset: &Asset,
    dir: &Path,
    mut progress: impl FnMut(u64, u64),
) -> Result<PathBuf, String> {
    fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    // Never a name from the network.
    let name: String = asset
        .name
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() || "-._".contains(c) { c } else { '_' })
        .collect();
    let part = dir.join(format!("{name}.part"));
    let done = dir.join(&name);
    let result = (|| {
        let mut file = fs::File::create(&part).map_err(|e| format!("{}: {e}", part.display()))?;
        let got = http.file(&asset.url, &mut file, asset.size, &mut |n| {
            progress(n, asset.size)
        })?;
        file.flush().map_err(|e| e.to_string())?;
        drop(file);
        if got != asset.size {
            return Err("the download was cut short".to_string());
        }
        if sha256_of(&part)? != asset.sha256 {
            return Err("the download doesn't match the release, so it won't be installed".into());
        }
        let _ = fs::remove_file(&done);
        fs::rename(&part, &done).map_err(|e| e.to_string())?;
        Ok(done.clone())
    })();
    if result.is_err() {
        let _ = fs::remove_file(&part);
    }
    result
}

pub fn sha256_of(path: &Path) -> Result<String, String> {
    let mut file = fs::File::open(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let mut hash = Sha256::new();
    let mut buf = vec![0u8; 64 * 1024];
    loop {
        let n = file.read(&mut buf).map_err(|e| e.to_string())?;
        if n == 0 {
            break;
        }
        hash.update(&buf[..n]);
    }
    Ok(hash.finalize().iter().map(|b| format!("{b:02x}")).collect())
}

/// `path` with `.old` added to its name.
fn old_name(path: &Path) -> PathBuf {
    let mut name = path.file_name().unwrap_or_default().to_os_string();
    name.push(".old");
    path.with_file_name(name)
}

/// Puts `new` where `exe` is, keeping the old one as `exe.old`. If that
/// fails the old one is put back.
fn swap(exe: &Path, new: &Path) -> Result<(), String> {
    let old = old_name(exe);
    let _ = fs::remove_file(&old);
    fs::rename(exe, &old).map_err(|e| format!("can't move {} aside: {e}", exe.display()))?;
    if let Err(e) = fs::rename(new, exe) {
        let _ = fs::rename(&old, exe);
        return Err(format!("can't put the new version in place: {e}"));
    }
    Ok(())
}

/// Takes the program (and the command-line tool beside it, if there is
/// one) out of a downloaded release zip and puts it where `exe` is.
/// `exe` is the running program: the old one is moved aside as `.old`,
/// not deleted. Nothing is changed unless the new program was read in full.
pub fn install_zip(zip_file: &Path, exe: &Path) -> Result<(), String> {
    let dir = exe.parent().ok_or("the program has no folder")?;
    let own = exe
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    let mut wanted = vec![own.clone()];
    let cli = if own.to_lowercase().ends_with(".exe") { "larnax-cli.exe" } else { "larnax-cli" };
    if dir.join(cli).is_file() {
        wanted.push(cli.to_string());
    }
    let mut archive = zip::ZipArchive::new(
        fs::File::open(zip_file).map_err(|e| format!("{}: {e}", zip_file.display()))?,
    )
    .map_err(|e| format!("the download isn't a zip: {e}"))?;
    // Read each file out to `<name>.new` beside its target first.
    let mut staged: Vec<(PathBuf, PathBuf)> = Vec::new();
    let result = (|| {
        for name in &wanted {
            let idx = (0..archive.len())
                .find(|&i| {
                    archive.by_index(i).is_ok_and(|f| {
                        !f.is_dir()
                            && f.name().is_ok_and(|n| {
                                n.rsplit('/')
                                    .next()
                                    .is_some_and(|n| n.eq_ignore_ascii_case(name))
                            })
                    })
                })
                .ok_or_else(|| format!("{name} isn't in the download"));
            let idx = match idx {
                Ok(i) => i,
                // The command-line tool is optional; the program isn't.
                Err(_) if name != &own => continue,
                Err(e) => return Err(e),
            };
            let mut entry = archive.by_index(idx).map_err(|e| e.to_string())?;
            if entry.size() > MAX_FILE {
                return Err(format!("{name} in the download is too big"));
            }
            let target = dir.join(name);
            let new = old_name(&target).with_extension("new");
            let mut out = fs::File::create(&new).map_err(|e| format!("{}: {e}", new.display()))?;
            staged.push((target, new.clone()));
            let mut head = [0u8; 2];
            entry.read_exact(&mut head).map_err(|e| e.to_string())?;
            if cfg!(windows) && &head != b"MZ" {
                return Err(format!("{name} in the download isn't a program"));
            }
            out.write_all(&head).map_err(|e| e.to_string())?;
            let copied = std::io::copy(&mut entry, &mut out).map_err(|e| e.to_string())?;
            if copied + 2 != entry.size() {
                return Err(format!("{name} in the download is cut short"));
            }
            out.flush().map_err(|e| e.to_string())?;
        }
        Ok(())
    })();
    if let Err(e) = result {
        for (_, new) in &staged {
            let _ = fs::remove_file(new);
        }
        return Err(e);
    }
    for (i, (target, new)) in staged.iter().enumerate() {
        if let Err(e) = swap(target, new) {
            for (_, left) in &staged[i..] {
                let _ = fs::remove_file(left);
            }
            return Err(e);
        }
    }
    Ok(())
}

/// Removes what an earlier update left beside the program, and downloads
/// nobody installed. Safe to call on every start.
pub fn clean_up(exe: &Path, downloads: &Path) {
    let dir = exe.parent();
    for name in ["larnax.exe", "larnax-cli.exe", "larnax", "larnax-cli"] {
        if let Some(d) = dir {
            let _ = fs::remove_file(old_name(&d.join(name)));
        }
    }
    let _ = fs::remove_dir_all(downloads);
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;
    use std::collections::HashMap;

    #[test]
    fn versions_compare_as_numbers() {
        assert!(newer("v0.5.5", "0.5.4"));
        assert!(newer("0.10.0", "0.9.9"));
        assert!(newer("1.0", "0.9.9"));
        assert!(!newer("0.5.4", "0.5.4"));
        assert!(!newer("0.5.3", "0.5.4"));
        // Not plain numbers: never newer.
        assert!(!newer("1.0.0-rc1", "0.5.4"));
        assert!(!newer("latest", "0.5.4"));
        assert!(!newer("1.0.0.1", "0.5.4"));
    }

    #[test]
    fn checksum_lists() {
        let h1 = "a".repeat(64);
        let h2 = "B".repeat(64);
        let sums = format!("{h1}  Larnax-1-a.zip\n{h2} *Larnax-1-b.zip\nnot a line\n");
        assert_eq!(from_sums(&sums, "Larnax-1-a.zip"), Some(h1));
        assert_eq!(from_sums(&sums, "Larnax-1-b.zip"), Some("b".repeat(64)));
        assert_eq!(from_sums(&sums, "Larnax-1-c.zip"), None);
        assert_eq!(from_sums("zz  Larnax-1-a.zip", "Larnax-1-a.zip"), None);
    }

    /// A fake GitHub.
    #[derive(Default)]
    struct Fake {
        pages: HashMap<String, String>,
        files: HashMap<String, Vec<u8>>,
        asked: RefCell<Vec<String>>,
    }

    impl Fetch for Fake {
        fn text(&self, url: &str) -> Result<Option<String>, String> {
            self.asked.borrow_mut().push(url.into());
            Ok(self.pages.get(url).cloned())
        }
        fn file(
            &self,
            url: &str,
            out: &mut dyn Write,
            max: u64,
            progress: &mut dyn FnMut(u64),
        ) -> Result<u64, String> {
            let data = self.files.get(url).ok_or("GitHub replied 404")?;
            if data.len() as u64 > max {
                return Err("the download is larger than expected".into());
            }
            out.write_all(data).map_err(|e| e.to_string())?;
            progress(data.len() as u64);
            Ok(data.len() as u64)
        }
    }

    fn sha(data: &[u8]) -> String {
        Sha256::digest(data)
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect()
    }

    fn release_json(tag: &str, files: &[(&str, &[u8], Option<&str>)], extra: &str) -> String {
        let assets: Vec<String> = files
            .iter()
            .map(|(name, data, digest)| {
                format!(
                    r#"{{"name":"{name}","size":{},"browser_download_url":"{RELEASES}download/{tag}/{name}","digest":{}}}"#,
                    data.len(),
                    digest.map_or("null".to_string(), |d| format!("\"{d}\"")),
                )
            })
            .collect();
        format!(
            r#"{{"tag_name":"{tag}","body":"Notes","html_url":"{RELEASES}tag/{tag}","assets":[{}]{extra}}}"#,
            assets.join(",")
        )
    }

    fn fake(release: String) -> Fake {
        let mut f = Fake::default();
        f.pages.insert(API.into(), release);
        f
    }

    #[test]
    fn a_newer_release_comes_with_its_checksum() {
        let data = b"zipdata";
        let digest = format!("sha256:{}", sha(data));
        let http = fake(release_json(
            "v0.6.0",
            &[("Larnax-0.6.0-windows-x64.zip", data, Some(&digest))],
            "",
        ));
        let r = check(&http, "0.5.4", Some("windows-x64")).unwrap().unwrap();
        assert_eq!(r.version, "0.6.0");
        assert_eq!(r.notes, "Notes");
        let a = r.asset.unwrap();
        assert_eq!((a.size, a.sha256), (7, sha(data)));
        // For another system there is nothing to install, but the release shows.
        let r = check(&http, "0.5.4", Some("linux-x64")).unwrap().unwrap();
        assert!(r.asset.is_none());
        // Nothing newer, a draft, a pre-release, and no release at all.
        assert!(check(&http, "0.6.0", Some("windows-x64")).unwrap().is_none());
        for flag in [r#","draft":true"#, r#","prerelease":true"#] {
            let http = fake(release_json("v0.6.0", &[], flag));
            assert!(check(&http, "0.5.4", None).unwrap().is_none());
        }
        assert!(check(&Fake::default(), "0.5.4", None).unwrap().is_none());
    }

    #[test]
    fn the_checksum_may_come_from_the_list_and_two_must_agree() {
        let data = b"zipdata";
        let name = "Larnax-0.6.0-windows-x64.zip";
        let line = format!("{}  {name}\n", sha(data));
        // No digest on the file: SHA256SUMS.txt is used.
        let mut http = fake(release_json(
            "v0.6.0",
            &[(name, data, None), ("SHA256SUMS.txt", b"x", None)],
            "",
        ));
        http.pages.insert(
            format!("{RELEASES}download/v0.6.0/SHA256SUMS.txt"),
            line.clone(),
        );
        let a = check(&http, "0.5.4", Some("windows-x64")).unwrap().unwrap().asset.unwrap();
        assert_eq!(a.sha256, sha(data));
        // Both given and different: refused.
        let other = format!("sha256:{}", "0".repeat(64));
        let mut http = fake(release_json(
            "v0.6.0",
            &[(name, data, Some(&other)), ("SHA256SUMS.txt", b"x", None)],
            "",
        ));
        http.pages
            .insert(format!("{RELEASES}download/v0.6.0/SHA256SUMS.txt"), line);
        assert!(check(&http, "0.5.4", Some("windows-x64")).unwrap_err().contains("disagree"));
        // No checksum anywhere: nothing to install.
        let http = fake(release_json("v0.6.0", &[(name, data, None)], ""));
        let r = check(&http, "0.5.4", Some("windows-x64")).unwrap().unwrap();
        assert!(r.asset.is_none());
    }

    #[test]
    fn files_from_elsewhere_are_not_offered() {
        let data = b"zipdata";
        let digest = format!("sha256:{}", sha(data));
        let json = release_json(
            "v0.6.0",
            &[("Larnax-0.6.0-windows-x64.zip", data, Some(&digest))],
            "",
        )
        .replace(RELEASES, "https://example.com/");
        let r = check(&fake(json), "0.5.4", Some("windows-x64")).unwrap().unwrap();
        assert!(r.asset.is_none());
        // And the page link falls back to the project's own.
        assert!(r.page.starts_with(RELEASES));
    }

    fn scratch(tag: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("larnax-update-{tag}-{}", fastrand::u64(..)));
        fs::create_dir_all(&d).unwrap();
        d
    }

    fn asset(data: &[u8]) -> Asset {
        Asset {
            name: "Larnax-0.6.0-windows-x64.zip".into(),
            url: "u".into(),
            size: data.len() as u64,
            sha256: sha(data),
        }
    }

    #[test]
    fn a_download_must_match_size_and_checksum() {
        let dir = scratch("dl");
        let data = b"the real file".to_vec();
        let mut http = Fake::default();
        http.files.insert("u".into(), data.clone());
        let mut seen = 0;
        let path = download(&http, &asset(&data), &dir, |n, _| seen = n).unwrap();
        assert_eq!(fs::read(&path).unwrap(), data);
        assert_eq!(seen, data.len() as u64);

        // Same size, different bytes.
        let mut bad = data.clone();
        bad[0] ^= 1;
        http.files.insert("u".into(), bad);
        let e = download(&http, &asset(&data), &dir, |_, _| {}).unwrap_err();
        assert!(e.contains("doesn't match"));
        // Cut short, and too long.
        http.files.insert("u".into(), data[..5].to_vec());
        assert!(download(&http, &asset(&data), &dir, |_, _| {}).unwrap_err().contains("cut short"));
        http.files.insert("u".into(), [data.clone(), vec![0]].concat());
        assert!(download(&http, &asset(&data), &dir, |_, _| {}).unwrap_err().contains("larger"));
        // Failures leave no half-file behind (the good one is still there).
        let left: Vec<_> = fs::read_dir(&dir).unwrap().flatten().map(|e| e.file_name()).collect();
        assert_eq!(left.len(), 1);
        let _ = fs::remove_dir_all(dir);
    }

    fn make_zip(path: &Path, files: &[(&str, &[u8])]) {
        let mut z = zip::ZipWriter::new(fs::File::create(path).unwrap());
        for (name, data) in files {
            z.start_file(*name, zip::write::SimpleFileOptions::default()).unwrap();
            z.write_all(data).unwrap();
        }
        z.finish().unwrap();
    }

    #[test]
    fn installing_swaps_the_program_and_keeps_the_old_one() {
        let dir = scratch("install");
        let exe = dir.join("larnax.exe");
        fs::write(&exe, b"MZ old program").unwrap();
        fs::write(dir.join("larnax-cli.exe"), b"MZ old cli").unwrap();
        let zip = dir.join("r.zip");
        make_zip(
            &zip,
            &[
                ("Larnax-0.6.0-windows-x64/README.md", b"readme"),
                ("Larnax-0.6.0-windows-x64/larnax.exe", b"MZ new program"),
                ("Larnax-0.6.0-windows-x64/larnax-cli.exe", b"MZ new cli"),
            ],
        );
        install_zip(&zip, &exe).unwrap();
        assert_eq!(fs::read(&exe).unwrap(), b"MZ new program");
        assert_eq!(fs::read(dir.join("larnax-cli.exe")).unwrap(), b"MZ new cli");
        assert_eq!(fs::read(dir.join("larnax.exe.old")).unwrap(), b"MZ old program");
        assert!(!dir.join("larnax.exe.new").exists());
        // The next start tidies up.
        clean_up(&exe, &dir.join("downloads"));
        assert!(!dir.join("larnax.exe.old").exists() && !dir.join("larnax-cli.exe.old").exists());
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn a_bad_zip_changes_nothing() {
        let dir = scratch("badzip");
        let exe = dir.join("larnax.exe");
        fs::write(&exe, b"MZ old program").unwrap();
        // No program in it.
        let zip = dir.join("a.zip");
        make_zip(&zip, &[("x/README.md", b"readme")]);
        assert!(install_zip(&zip, &exe).unwrap_err().contains("isn't in the download"));
        // Not a zip at all.
        let junk = dir.join("b.zip");
        fs::write(&junk, b"nope").unwrap();
        assert!(install_zip(&junk, &exe).is_err());
        // A "program" that isn't one (only checked where programs are .exe).
        if cfg!(windows) {
            let odd = dir.join("c.zip");
            make_zip(&odd, &[("x/larnax.exe", b"<html>")]);
            assert!(install_zip(&odd, &exe).unwrap_err().contains("isn't a program"));
        }
        assert_eq!(fs::read(&exe).unwrap(), b"MZ old program");
        let names: Vec<_> = fs::read_dir(&dir).unwrap().flatten().map(|e| e.file_name().to_string_lossy().into_owned()).collect();
        assert!(!names.iter().any(|n| n.ends_with(".new") || n.ends_with(".old")), "{names:?}");
        let _ = fs::remove_dir_all(dir);
    }
}
