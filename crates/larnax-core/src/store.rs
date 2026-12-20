//! The Xbox Homebrew Store: a list of homebrew games and programs kept by
//! Team Resurgent (api.xboxhomebrew.store, the service their own console
//! app uses). This lists what is there and gets a version's files ready to
//! send to an Xbox. Larnax doesn't check what is in them: the store doesn't
//! publish checksums.
//!
//! Getting one ready: each file of the version is downloaded; a zip is
//! unpacked, anything else is kept as it is, all into one folder named
//! after the program. That folder is then queued like any other, so it can
//! be sent to the Xbox and removed afterwards.

use std::fs;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};

use serde::Deserialize;

use crate::update::Fetch;

const API: &str = "https://api.xboxhomebrew.store";
const PAGE: usize = 100;
/// The store has nowhere near this many entries; it only stops a loop.
const MAX_APPS: usize = 10_000;
/// The most one install may unpack to.
const MAX_BYTES: u64 = 12 << 30;
const MAX_FILES: usize = 100_000;

/// For trying the store without the real service: in a debug build only,
/// `LARNAX_STORE_BASE=http://127.0.0.1:8098` stands in for it.
pub(crate) fn test_base() -> Option<String> {
    if cfg!(debug_assertions)
        && let Ok(b) = std::env::var("LARNAX_STORE_BASE")
        && (b.starts_with("http://127.0.0.1") || b.starts_with("http://localhost"))
    {
        return Some(b.trim_end_matches('/').to_string());
    }
    None
}

fn api() -> String {
    test_base().unwrap_or_else(|| API.to_string())
}

/// Whether Larnax will install this kind of thing, and where it belongs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Install {
    /// A game: the Games folder.
    Games,
    /// A program: the Apps folder.
    Apps,
    /// Dashboards and BIOS files change how an Xbox starts. They are
    /// listed, but left for the owner to install by hand.
    ByHand,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct App {
    pub id: String,
    pub name: String,
    pub author: String,
    pub category: String,
    pub description: String,
}

impl App {
    pub fn install(&self) -> Install {
        match self.category.trim().to_lowercase().as_str() {
            "games" | "game" => Install::Games,
            "dashboards" | "dashboard" | "firmware" | "bios" | "bioses" => Install::ByHand,
            _ => Install::Apps,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Version {
    pub id: String,
    pub version: String,
    pub size: u64,
    /// As the store writes it.
    pub date: String,
    pub changelog: String,
    pub title_id: String,
    /// What to call the folder it goes in on the Xbox.
    pub folder: String,
    /// The files to fetch: names the store serves, or `https://` links.
    pub files: Vec<String>,
}

#[derive(Deserialize)]
struct ApiApp {
    id: String,
    #[serde(default)]
    name: String,
    #[serde(default)]
    author: String,
    #[serde(default)]
    category: String,
    #[serde(default)]
    description: String,
}

#[derive(Deserialize)]
struct ApiVersions {
    #[serde(default)]
    name: String,
    #[serde(default)]
    versions: Vec<ApiVersion>,
}

#[derive(Deserialize)]
struct ApiVersion {
    id: String,
    #[serde(default)]
    version: Option<String>,
    #[serde(default)]
    label: Option<String>,
    #[serde(default)]
    size: u64,
    #[serde(default)]
    release_date: Option<String>,
    #[serde(default)]
    changelog: Option<String>,
    #[serde(default)]
    title_id: Option<String>,
    #[serde(default)]
    folder_name: Option<String>,
    #[serde(default)]
    download_files: Vec<String>,
    #[serde(default)]
    downloads: Vec<ApiDownload>,
}

#[derive(Deserialize)]
struct ApiDownload {
    #[serde(default)]
    url: String,
}

/// An id as it may appear in a URL: the store's are URL-safe base64.
fn url_safe(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 64
        && id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
}

/// Every app in the store, by name.
pub fn list_apps(http: &impl Fetch) -> Result<Vec<App>, String> {
    let base = api();
    let mut apps: Vec<App> = Vec::new();
    for offset in (0..MAX_APPS).step_by(PAGE) {
        let url = format!("{base}/api/apps?offset={offset}&count={PAGE}");
        let text = http
            .text(&url)?
            .ok_or("the store has no list of apps")?;
        let page: Vec<ApiApp> =
            serde_json::from_str(&text).map_err(|_| "the store sent an unexpected reply")?;
        let n = page.len();
        for a in page {
            if url_safe(&a.id) && !apps.iter().any(|x| x.id == a.id) {
                apps.push(App {
                    id: a.id,
                    name: a.name.trim().to_string(),
                    author: a.author.trim().to_string(),
                    category: a.category.trim().to_string(),
                    description: a.description.trim().to_string(),
                });
            }
        }
        if n < PAGE {
            break;
        }
    }
    apps.sort_by_key(|a| a.name.to_lowercase());
    Ok(apps)
}

/// The versions of an app, as the store lists them.
pub fn versions(http: &impl Fetch, app: &str) -> Result<Vec<Version>, String> {
    if !url_safe(app) {
        return Err("that isn't a store app".into());
    }
    let url = format!("{}/api/apps/{app}/versions", api());
    let text = http.text(&url)?.ok_or("the store has no such app")?;
    let r: ApiVersions =
        serde_json::from_str(&text).map_err(|_| "the store sent an unexpected reply")?;
    Ok(r.versions
        .into_iter()
        .filter(|v| url_safe(&v.id))
        .map(|v| {
            let files = if v.download_files.is_empty() {
                v.downloads.into_iter().map(|d| d.url).collect()
            } else {
                v.download_files
            };
            let folder = folder_name(
                v.folder_name.as_deref().filter(|f| !f.trim().is_empty()),
                &r.name,
            );
            Version {
                version: v
                    .version
                    .or(v.label)
                    .filter(|s| !s.trim().is_empty())
                    .unwrap_or_else(|| "?".into()),
                id: v.id,
                size: v.size,
                date: v.release_date.unwrap_or_default(),
                changelog: v.changelog.unwrap_or_default(),
                title_id: v.title_id.unwrap_or_default(),
                folder,
                files,
            }
        })
        .collect())
}

/// A name safe to use as a folder here and on an Xbox.
fn folder_name(wanted: Option<&str>, app: &str) -> String {
    let clean = |s: &str| -> String {
        let s: String = s
            .chars()
            .map(|c| {
                if c.is_control() || "\\/:*?\"<>|".contains(c) {
                    '_'
                } else {
                    c
                }
            })
            .collect();
        s.trim().trim_start_matches('.').trim().to_string()
    };
    let name = wanted.map(clean).filter(|s| !s.is_empty());
    name.or_else(|| Some(clean(app)).filter(|s| !s.is_empty()))
        .unwrap_or_else(|| "App".into())
}

/// The address of file number `i` of a version.
fn file_url(version: &Version, i: usize) -> Result<String, String> {
    let name = &version.files[i];
    if let Some(rest) = name.strip_prefix("https://") {
        if rest.is_empty() || name.contains(char::is_whitespace) {
            return Err("the store gave a bad link".into());
        }
        return Ok(name.clone());
    }
    if name.contains("://") {
        return Err("the store gave a link that isn't secure (https)".into());
    }
    Ok(format!(
        "{}/api/Download/{}?fileIndex={i}",
        api(),
        version.id
    ))
}

/// A file name from the store, made safe to save under.
fn safe_file_name(name: &str) -> String {
    let base = name.rsplit(['/', '\\']).next().unwrap_or(name);
    let base: String = base
        .chars()
        .map(|c| {
            if c.is_control() || "\\/:*?\"<>|".contains(c) {
                '_'
            } else {
                c
            }
        })
        .collect();
    let base = base.trim().trim_start_matches('.').to_string();
    if base.is_empty() { "download".into() } else { base }
}

/// What the install is up to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Phase {
    Downloading,
    Unpacking,
}

/// Downloads a version into a folder named after the program inside
/// `stage`, unpacking zips, and returns that folder. `progress` gets the
/// phase, and the bytes downloaded so far and the version's size (0 if the
/// store doesn't say). The folder is removed first if it is there.
pub fn prepare(
    http: &impl Fetch,
    version: &Version,
    stage: &Path,
    mut progress: impl FnMut(Phase, u64, u64),
) -> Result<PathBuf, String> {
    if version.files.is_empty() {
        return Err("this version has nothing to download".into());
    }
    let out = stage.join(&version.folder);
    let _ = fs::remove_dir_all(&out);
    fs::create_dir_all(&out).map_err(|e| format!("{}: {e}", out.display()))?;
    let result = (|| {
        let mut got_total = 0u64;
        let mut unpacked = 0u64;
        let mut count = 0usize;
        for (i, name) in version.files.iter().enumerate() {
            let url = file_url(version, i)?;
            let base = safe_file_name(
                name.strip_prefix("https://")
                    .map_or(name.as_str(), |u| u.split(['?', '#']).next().unwrap_or(u)),
            );
            let saved = stage.join(format!(".dl-{}-{i}", version.id));
            let before = got_total;
            let mut file =
                fs::File::create(&saved).map_err(|e| format!("{}: {e}", saved.display()))?;
            let got = http.file(&url, &mut file, MAX_BYTES, &mut |n| {
                progress(Phase::Downloading, before + n, version.size)
            });
            drop(file);
            let got = match got {
                Ok(n) => n,
                Err(e) => {
                    let _ = fs::remove_file(&saved);
                    return Err(e);
                }
            };
            got_total += got;
            let mut head = [0u8; 8];
            let n = fs::File::open(&saved)
                .and_then(|mut f| f.read(&mut head))
                .unwrap_or(0);
            let is_zip = base.to_lowercase().ends_with(".zip");
            let page = head[..n].starts_with(b"<!DO") || head[..n].starts_with(b"<htm");
            if page || (is_zip && !head[..n].starts_with(b"PK")) {
                let _ = fs::remove_file(&saved);
                return Err(if page {
                    "the link gave a web page, not a file".into()
                } else {
                    format!("{base} isn't a zip file")
                });
            }
            if is_zip {
                progress(Phase::Unpacking, got_total, version.size);
                let r = unzip(&saved, &out, &mut unpacked, &mut count);
                let _ = fs::remove_file(&saved);
                r?;
            } else {
                count += 1;
                unpacked += got;
                if unpacked > MAX_BYTES {
                    let _ = fs::remove_file(&saved);
                    return Err("the package is too big".into());
                }
                let target = out.join(&base);
                fs::rename(&saved, &target).map_err(|e| format!("{}: {e}", target.display()))?;
            }
        }
        if count == 0 {
            return Err("the package was empty".into());
        }
        Ok(())
    })();
    match result {
        Ok(()) => Ok(out),
        Err(e) => {
            let _ = fs::remove_dir_all(&out);
            Err(e)
        }
    }
}

/// Unpacks a zip into `dest`, refusing names that climb out of it and
/// anything past the size and file limits.
fn unzip(zip_file: &Path, dest: &Path, bytes: &mut u64, count: &mut usize) -> Result<(), String> {
    let mut archive = zip::ZipArchive::new(
        fs::File::open(zip_file).map_err(|e| format!("{}: {e}", zip_file.display()))?,
    )
    .map_err(|e| format!("couldn't read the zip: {e}"))?;
    for i in 0..archive.len() {
        let mut entry = archive.by_index(i).map_err(|e| e.to_string())?;
        let name = entry.name().map_err(|e| e.to_string())?.into_owned();
        let Some(rel) = entry.enclosed_name() else {
            return Err(format!("unsafe path in the zip: {name}"));
        };
        let target = dest.join(&rel);
        if entry.is_dir() {
            fs::create_dir_all(&target).map_err(|e| format!("{}: {e}", target.display()))?;
            continue;
        }
        if entry.is_symlink() {
            continue;
        }
        *count += 1;
        if *count > MAX_FILES {
            return Err("the zip has too many files".into());
        }
        *bytes = bytes.saturating_add(entry.size());
        if *bytes > MAX_BYTES {
            return Err("the package unpacks to too much data".into());
        }
        if let Some(parent) = target.parent() {
            fs::create_dir_all(parent).map_err(|e| format!("{}: {e}", parent.display()))?;
        }
        let mut out =
            fs::File::create(&target).map_err(|e| format!("{}: {e}", target.display()))?;
        std::io::copy(&mut entry, &mut out).map_err(|e| format!("{name}: {e}"))?;
        out.flush().map_err(|e| e.to_string())?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    #[derive(Default)]
    struct Fake {
        pages: HashMap<String, String>,
        files: HashMap<String, Vec<u8>>,
    }

    impl Fetch for Fake {
        fn text(&self, url: &str) -> Result<Option<String>, String> {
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
                return Err("too big".into());
            }
            out.write_all(data).map_err(|e| e.to_string())?;
            progress(data.len() as u64);
            Ok(data.len() as u64)
        }
    }

    fn scratch() -> PathBuf {
        let d = std::env::temp_dir().join(format!("larnax-store-{}", fastrand::u64(..)));
        fs::create_dir_all(&d).unwrap();
        d
    }

    fn make_zip(files: &[(&str, &[u8])]) -> Vec<u8> {
        let mut z = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
        for (name, data) in files {
            z.start_file(*name, zip::write::SimpleFileOptions::default())
                .unwrap();
            z.write_all(data).unwrap();
        }
        z.finish().unwrap().into_inner()
    }

    fn app(category: &str) -> App {
        App {
            id: "x".into(),
            name: "n".into(),
            author: String::new(),
            category: category.into(),
            description: String::new(),
        }
    }

    #[test]
    fn categories_say_where_things_go() {
        assert_eq!(app("Games").install(), Install::Games);
        assert_eq!(app("Applications").install(), Install::Apps);
        assert_eq!(app("Emulators").install(), Install::Apps);
        assert_eq!(app("Dashboards").install(), Install::ByHand);
        assert_eq!(app("Firmware").install(), Install::ByHand);
    }

    #[test]
    fn lists_every_page_by_name() {
        let mut http = Fake::default();
        let page = |from: usize, n: usize| -> String {
            let apps: Vec<String> = (from..from + n)
                .map(|i| format!(r#"{{"id":"a{i}","name":"App {:03}","category":"Games"}}"#, 999 - i))
                .collect();
            format!("[{}]", apps.join(","))
        };
        http.pages
            .insert(format!("{API}/api/apps?offset=0&count=100"), page(0, 100));
        // A repeat of one entry on the next page, and a bad id.
        let mut second = page(100, 5);
        second.insert_str(1, r#"{"id":"a0","name":"Again"},{"id":"bad id/..","name":"Evil"},"#);
        http.pages
            .insert(format!("{API}/api/apps?offset=100&count=100"), second);
        let apps = list_apps(&http).unwrap();
        assert_eq!(apps.len(), 105);
        assert_eq!(apps[0].name, "App 895");
        assert!(apps.iter().all(|a| a.id != "a0" || a.name == "App 999"));
        assert!(!apps.iter().any(|a| a.name == "Evil"));
        // Nothing there, or something else.
        assert!(list_apps(&Fake::default()).is_err());
        let mut odd = Fake::default();
        odd.pages
            .insert(format!("{API}/api/apps?offset=0&count=100"), "{}".into());
        assert!(list_apps(&odd).unwrap_err().contains("unexpected"));
    }

    #[test]
    fn reads_versions_in_either_shape() {
        let mut http = Fake::default();
        http.pages.insert(
            format!("{API}/api/apps/ab-1_/versions"),
            r#"{"name":"Cool/App","versions":[
              {"id":"v1","size":10,"version":"1.0","release_date":"10-05-2020","changelog":"First","title_id":"32483455",
               "download_files":["Cool.zip"],"folder_name":"Cool"},
              {"id":"v2","label":"2.0","downloads":[{"url":"https://example.com/a/Cool2.zip?x=1"}]},
              {"id":"bad id","version":"3"}]}"#
                .into(),
        );
        let v = versions(&http, "ab-1_").unwrap();
        assert_eq!(v.len(), 2);
        assert_eq!((v[0].version.as_str(), v[0].folder.as_str(), v[0].size), ("1.0", "Cool", 10));
        assert_eq!(v[0].files, ["Cool.zip"]);
        // No folder name: the app's, made safe. Links come from `downloads`.
        assert_eq!((v[1].version.as_str(), v[1].folder.as_str()), ("2.0", "Cool_App"));
        assert_eq!(v[1].files, ["https://example.com/a/Cool2.zip?x=1"]);
        assert!(versions(&http, "../x").is_err());
        assert!(versions(&Fake::default(), "nope").unwrap_err().contains("no such app"));
    }

    fn version(files: &[&str]) -> Version {
        Version {
            id: "v1".into(),
            version: "1.0".into(),
            size: 100,
            date: String::new(),
            changelog: String::new(),
            title_id: String::new(),
            folder: "Cool".into(),
            files: files.iter().map(|s| s.to_string()).collect(),
        }
    }

    #[test]
    fn a_zip_is_unpacked_into_the_programs_folder() {
        let stage = scratch();
        let mut http = Fake::default();
        http.files.insert(
            format!("{API}/api/Download/v1?fileIndex=0"),
            make_zip(&[("default.xbe", b"XBEH"), ("media/a.bin", b"aaa"), ("media/", b"")]),
        );
        http.files.insert(
            "https://example.com/readme.txt".into(),
            b"hello".to_vec(),
        );
        let mut phases = Vec::new();
        let dir = prepare(
            &http,
            &version(&["Cool.zip", "https://example.com/readme.txt"]),
            &stage,
            |p, _, _| {
                if phases.last() != Some(&p) {
                    phases.push(p)
                }
            },
        )
        .unwrap();
        assert_eq!(dir, stage.join("Cool"));
        assert_eq!(fs::read(dir.join("default.xbe")).unwrap(), b"XBEH");
        assert_eq!(fs::read(dir.join("media/a.bin")).unwrap(), b"aaa");
        assert_eq!(fs::read(dir.join("readme.txt")).unwrap(), b"hello");
        assert_eq!(phases, [Phase::Downloading, Phase::Unpacking, Phase::Downloading]);
        // Only the program's folder is left in the staging area.
        let left: Vec<_> = fs::read_dir(&stage).unwrap().flatten().collect();
        assert_eq!(left.len(), 1);
        let _ = fs::remove_dir_all(stage);
    }

    #[test]
    fn bad_downloads_leave_nothing_behind() {
        let stage = scratch();
        let mut http = Fake::default();
        // A web page where a zip should be; a zip that climbs out; a zip
        // with nothing in it; a link that isn't secure; a missing file.
        http.files.insert(
            format!("{API}/api/Download/v1?fileIndex=0"),
            b"<!DOCTYPE html><html>".to_vec(),
        );
        let e = prepare(&http, &version(&["a.zip"]), &stage, |_, _, _| {}).unwrap_err();
        assert!(e.contains("web page"), "{e}");

        let evil = make_zip(&[("../escape.txt", b"x")]);
        http.files
            .insert(format!("{API}/api/Download/v1?fileIndex=0"), evil);
        let e = prepare(&http, &version(&["a.zip"]), &stage, |_, _, _| {}).unwrap_err();
        assert!(e.contains("unsafe path"), "{e}");
        assert!(!stage.join("escape.txt").exists());

        let empty = make_zip(&[]);
        http.files
            .insert(format!("{API}/api/Download/v1?fileIndex=0"), empty);
        let e = prepare(&http, &version(&["a.zip"]), &stage, |_, _, _| {}).unwrap_err();
        assert!(e.contains("empty"), "{e}");

        assert!(prepare(&http, &version(&["http://example.com/a.zip"]), &stage, |_, _, _| {})
            .unwrap_err()
            .contains("secure"));
        assert!(prepare(&http, &version(&["a.bin", "b.bin"]), &stage, |_, _, _| {}).is_err());
        assert!(prepare(&http, &version(&[]), &stage, |_, _, _| {}).is_err());
        let left: Vec<_> = fs::read_dir(&stage).unwrap().flatten().collect();
        assert!(left.is_empty(), "{:?}", left.iter().map(|e| e.file_name()).collect::<Vec<_>>());
        let _ = fs::remove_dir_all(stage);
    }

    #[test]
    fn names_from_the_store_are_made_safe() {
        assert_eq!(folder_name(Some("A:B*"), "x"), "A_B_");
        assert_eq!(folder_name(Some("..hidden"), "x"), "hidden");
        assert_eq!(folder_name(Some("  "), "App/2"), "App_2");
        assert_eq!(folder_name(None, ""), "App");
        assert_eq!(safe_file_name("../../evil.zip"), "evil.zip");
        assert_eq!(safe_file_name("a:b.zip"), "a_b.zip");
        assert_eq!(safe_file_name(""), "download");
    }
}

/// Needs the internet: reads the real store. Run by hand with
/// `cargo test -p larnax-core real_store -- --ignored`.
#[cfg(test)]
mod live {
    use super::*;

    #[test]
    #[ignore]
    fn real_store_lists_apps_and_versions() {
        let http = crate::update::Web::new();
        let apps = list_apps(&http).unwrap();
        assert!(apps.len() > 50, "{} apps", apps.len());
        let game = apps.iter().find(|a| a.install() == Install::Games).unwrap();
        let v = versions(&http, &game.id).unwrap();
        assert!(!v.is_empty() && !v[0].files.is_empty());
        eprintln!("{} apps; {} {} {:?}", apps.len(), game.name, v[0].version, v[0].files);
    }
}
