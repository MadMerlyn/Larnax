//! Larnax core: the Xbins IRC handshake, FTP access and transfers.
//! The GUI and the command-line tool are thin layers over this crate.

pub mod checksum;
pub mod engine;
pub mod extract;
pub mod fatx;
pub mod folders;
pub mod ftp;
pub mod index;
pub mod irc;
pub mod lan;
pub mod saves;
pub mod store;
pub mod update;
pub mod xbe;
pub mod xiso;

use std::path::PathBuf;

use tokio::sync::mpsc;

pub use irc::{HandshakeOptions, IrcEvent, XbinsLogin};

#[derive(Debug, thiserror::Error)]
pub enum ConnectError {
    #[error(transparent)]
    Irc(#[from] irc::IrcError),
    #[error(transparent)]
    Ftp(#[from] ftp::Error),
}

/// Where Larnax keeps its settings. `LARNAX_CONFIG_DIR` points it
/// elsewhere (for testing, or a portable setup).
pub fn config_dir() -> Option<PathBuf> {
    if let Some(dir) = std::env::var_os("LARNAX_CONFIG_DIR") {
        return Some(PathBuf::from(dir));
    }
    directories::ProjectDirs::from("org", "Team Madmen", "Larnax")
        .map(|d| d.config_dir().to_path_buf())
}

/// Where Larnax keeps files it can rebuild, such as transfers staged on
/// their way from one server to another.
pub fn cache_dir() -> PathBuf {
    directories::ProjectDirs::from("org", "Team Madmen", "Larnax")
        .map(|d| d.cache_dir().to_path_buf())
        .unwrap_or_else(|| std::env::temp_dir().join("larnax"))
}

/// A live Xbins connection: the FTP session, the login it used, and the IRC
/// connection that delivered it (kept online while this lives).
pub struct XbinsConnection {
    pub session: ftp::Session,
    pub login: XbinsLogin,
    pub irc: irc::IrcPresence,
}

/// Connects to Xbins: asks the bot on IRC for a login, then logs in to FTP.
///
/// Each login the bot hands out is good for exactly one FTP session: a
/// second session with it is refused, whether the first is still open or
/// not, and whether or not we stay on IRC (tested 2026-12-13).
pub async fn connect_xbins(
    opts: &HandshakeOptions,
    events: Option<mpsc::UnboundedSender<IrcEvent>>,
) -> Result<XbinsConnection, ConnectError> {
    let (login, irc) = irc::fetch_login(opts, events).await?;
    let session =
        ftp::Session::connect(&login.host, login.port, &login.user, &login.password).await?;
    Ok(XbinsConnection {
        session,
        login,
        irc,
    })
}
