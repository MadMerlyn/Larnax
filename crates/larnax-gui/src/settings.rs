//! Settings kept between runs, in `settings.json` next to the queue.

use std::collections::HashMap;
use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use crate::pane::Endpoint;
use crate::rain::Motion;

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct PaneSettings {
    pub endpoint: Endpoint,
    pub xbins_path: String,
    pub local_path: Option<PathBuf>,
    /// The folder last shown on each FTP server, by server id.
    pub ftp_paths: HashMap<String, String>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub motion: Motion,
    pub theme: crate::theme::Theme,
    /// The light theme `System` uses when the system is in light mode.
    pub light_theme: crate::theme::Theme,
    /// The dial-in sound on the connect screen.
    pub sound: bool,
    /// Unpack downloaded archives.
    pub extract: bool,
    /// Delete an archive once it's unpacked on this computer.
    pub delete_archives: bool,
    /// Check downloads against checksum files next to them.
    pub verify: bool,
    /// Show every IRC line in the log.
    pub raw_irc: bool,
    /// Crawl Xbins in the background (while its connection is idle) for
    /// the search index.
    pub index: bool,
    /// Ask GitHub for a newer Larnax at start (at most every 20 hours).
    pub check_updates: bool,
    /// When a check last worked, in Unix seconds (0: never).
    pub last_update_check: u64,
    /// A version the user chose to skip: no badge for it or older ones.
    pub skipped_update: Option<String>,
    pub show_log: bool,
    pub panes: [PaneSettings; 2],
    pub queue_height: f32,
    /// The interface language's code, or `None` to follow the system.
    pub language: Option<String>,
}

impl Default for PaneSettings {
    fn default() -> Self {
        Self {
            endpoint: Endpoint::Local,
            xbins_path: "/".into(),
            local_path: directories::UserDirs::new()
                .and_then(|d| d.download_dir().map(|p| p.to_path_buf())),
            ftp_paths: HashMap::new(),
        }
    }
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            motion: Motion::Full,
            theme: crate::theme::Theme::Dark,
            light_theme: crate::theme::Theme::Lcd,
            sound: true,
            extract: true,
            delete_archives: false,
            verify: true,
            raw_irc: false,
            index: true,
            check_updates: true,
            last_update_check: 0,
            skipped_update: None,
            show_log: false,
            // Local folder on the left, Xbins on the right.
            panes: [
                PaneSettings::default(),
                PaneSettings {
                    endpoint: Endpoint::Xbins,
                    ..PaneSettings::default()
                },
            ],
            queue_height: 220.0,
            language: None,
        }
    }
}

fn path() -> Option<PathBuf> {
    larnax_core::config_dir().map(|d| d.join("settings.json"))
}

impl Settings {
    pub fn load() -> Self {
        path()
            .and_then(|p| std::fs::read_to_string(p).ok())
            .and_then(|t| serde_json::from_str(&t).ok())
            .unwrap_or_default()
    }

    pub fn save(&self) {
        let Some(path) = path() else { return };
        if let Some(dir) = path.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        if let Ok(text) = serde_json::to_string_pretty(self) {
            let tmp = path.with_extension("json.tmp");
            if std::fs::write(&tmp, text).is_ok() {
                let _ = std::fs::rename(&tmp, &path);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn local_folder_left_xbins_right_by_default() {
        let s = Settings::default();
        assert_eq!(s.panes[0].endpoint, Endpoint::Local);
        assert_eq!(s.panes[1].endpoint, Endpoint::Xbins);
    }

    #[test]
    fn older_settings_files_check_for_updates() {
        let s: Settings = serde_json::from_str(r#"{"index": false}"#).unwrap();
        assert!(s.check_updates);
        assert_eq!(s.last_update_check, 0);
        assert_eq!(s.skipped_update, None);
    }
}
