//! Saved FTP servers: details in `servers.json`, passwords in the system
//! keychain (Windows Credential Manager, macOS Keychain, Secret Service).

use std::path::PathBuf;

use larnax_core::engine::FtpServer;

const SERVICE: &str = "Larnax";

fn path() -> Option<PathBuf> {
    larnax_core::config_dir().map(|d| d.join("servers.json"))
}

fn entry(id: &str) -> Option<keyring::Entry> {
    keyring::Entry::new(SERVICE, &format!("ftp-{id}")).ok()
}

pub fn new_id() -> String {
    format!("{:016x}", fastrand::u64(..))
}

/// The saved servers, with passwords filled in from the keychain where it
/// has them.
pub fn load() -> Vec<FtpServer> {
    let mut servers: Vec<FtpServer> = path()
        .and_then(|p| std::fs::read_to_string(p).ok())
        .and_then(|t| serde_json::from_str(&t).ok())
        .unwrap_or_default();
    for s in &mut servers {
        if let Some(pw) = entry(&s.id).and_then(|e| e.get_password().ok()) {
            s.password = pw;
        }
    }
    servers
}

/// Saves the list (never the passwords) to disk.
pub fn save(servers: &[FtpServer]) {
    let Some(path) = path() else { return };
    if let Some(dir) = path.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    if let Ok(text) = serde_json::to_string_pretty(servers) {
        let tmp = path.with_extension("json.tmp");
        if std::fs::write(&tmp, text).is_ok() {
            let _ = std::fs::rename(&tmp, &path);
        }
    }
}

/// Stores a password in the keychain. An empty one is removed instead.
pub fn store_password(id: &str, password: &str) -> Result<(), String> {
    let e = entry(id).ok_or("the system keychain isn't available")?;
    if password.is_empty() {
        let _ = e.delete_credential();
        Ok(())
    } else {
        e.set_password(password).map_err(|e| e.to_string())
    }
}

pub fn forget_password(id: &str) {
    if let Some(e) = entry(id) {
        let _ = e.delete_credential();
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn passwords_never_reach_the_json() {
        let s = larnax_core::engine::FtpServer {
            id: "x".into(),
            name: "My Xbox".into(),
            host: "192.168.1.40".into(),
            port: 21,
            user: "xbox".into(),
            password: "secret".into(),
            fatx: true,
        };
        let json = serde_json::to_string(&s).unwrap();
        assert!(!json.contains("secret"));
    }
}
