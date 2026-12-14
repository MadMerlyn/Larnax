//! Getting the Xbins FTP login through EFnet `#xbins`.
//!
//! How the handshake works (documented by Xbins for use with any IRC client;
//! Team Resurgent's Pandora / Pandora V2 `XbinsHelper.cs` was the reference
//! for the details):
//!
//! 1. Connect to an EFnet server on port 6667 and register (`NICK` / `USER`).
//! 2. On the welcome reply (`001`), `JOIN #xbins`.
//! 3. Once the join completes, say `!list` in the channel.
//! 4. The Xbins bot replies with a private message holding the FTP address,
//!    port, user name and password, as bold (`\x02`) labels and values.
//! 5. Answer every `PING` with `PONG` meanwhile.
//!
//! This module is a fresh implementation: messages are read as whole lines,
//! every wait has a timeout, and several servers are tried at once, taking
//! the first that delivers a login.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use serde::{Deserialize, Serialize};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader, Lines};
use tokio::net::TcpStream;
use tokio::net::tcp::{OwnedReadHalf, OwnedWriteHalf};
use tokio::sync::{mpsc, oneshot};
use tokio::task::JoinSet;
use tokio::time::{Instant, timeout, timeout_at};

/// The FTP login the Xbins bot hands out.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct XbinsLogin {
    pub host: String,
    pub port: u16,
    pub user: String,
    pub password: String,
}

/// EFnet servers tried by default. The same list Pandora ships with.
pub const DEFAULT_SERVERS: &[&str] = &[
    "irc.servercentral.net",
    "irc.prison.net",
    "irc.underworld.no",
    "efnet.port80.se",
    "efnet.deic.eu",
    "irc.efnet.nl",
    "irc.swepipe.se",
    "irc.efnet.fr",
    "irc.choopa.net",
];

pub const CHANNEL: &str = "#xbins";

#[derive(Clone, Debug)]
pub struct HandshakeOptions {
    pub servers: Vec<String>,
    pub port: u16,
    /// The most servers tried at the same time.
    pub parallel: usize,
    /// If no server has even registered after this long, another server
    /// joins in. A server that is making progress is left to finish, so
    /// normally only one request reaches the bot.
    pub stagger: Duration,
    pub connect_timeout: Duration,
    /// Time allowed per server, from connecting to receiving the login.
    pub login_timeout: Duration,
}

impl Default for HandshakeOptions {
    fn default() -> Self {
        Self {
            servers: DEFAULT_SERVERS.iter().map(|s| s.to_string()).collect(),
            port: 6667,
            parallel: 3,
            stagger: Duration::from_secs(15),
            connect_timeout: Duration::from_secs(10),
            login_timeout: Duration::from_secs(60),
        }
    }
}

/// Progress reports, for a log view or the connect screen.
#[derive(Clone, Debug)]
pub enum IrcEvent {
    Connecting {
        server: String,
    },
    Connected {
        server: String,
        after: Duration,
    },
    Registered {
        server: String,
        nick: String,
    },
    Joined {
        server: String,
    },
    AskedForLogin {
        server: String,
    },
    Failed {
        server: String,
        reason: String,
    },
    /// A raw line, sent (`outgoing`) or received. For troubleshooting.
    Raw {
        server: String,
        outgoing: bool,
        line: String,
    },
}

#[derive(Debug, thiserror::Error)]
pub enum IrcError {
    #[error("no EFnet server delivered an Xbins login ({0} tried)")]
    AllServersFailed(usize),
    #[error("no servers configured")]
    NoServers,
}

/// Tries the configured servers, `parallel` at a time, and returns the first
/// login any of them delivers. The other attempts are cancelled.
pub async fn fetch_login(
    opts: &HandshakeOptions,
    events: Option<mpsc::UnboundedSender<IrcEvent>>,
) -> Result<(XbinsLogin, IrcPresence), IrcError> {
    if opts.servers.is_empty() {
        return Err(IrcError::NoServers);
    }
    let mut pending = opts.servers.clone();
    // Spread load over the list instead of always hammering the first entries.
    fastrand::shuffle(&mut pending);
    let total = pending.len();
    let mut set = JoinSet::new();
    let progressed = Arc::new(AtomicBool::new(false));

    let spawn_next = |set: &mut JoinSet<Option<(XbinsLogin, IrcPresence)>>,
                      pending: &mut Vec<String>| {
        if let Some(server) = pending.pop() {
            let opts = opts.clone();
            let events = events.clone();
            let progressed = progressed.clone();
            set.spawn(
                async move { try_server(&server, &opts, events.as_ref(), &progressed).await },
            );
        }
    };

    // Start with one server. Bring in another when one fails, or when none
    // has registered within `stagger` (up to `parallel` at once). Once a
    // server has registered it is left to finish, so usually only one asks
    // the bot.
    spawn_next(&mut set, &mut pending);
    loop {
        tokio::select! {
            done = set.join_next() => match done {
                None => return Err(IrcError::AllServersFailed(total)),
                Some(Ok(Some(found))) => {
                    set.abort_all();
                    return Ok(found);
                }
                Some(_) => spawn_next(&mut set, &mut pending),
            },
            _ = tokio::time::sleep(opts.stagger),
                if set.len() < opts.parallel.max(1) && !pending.is_empty() && !progressed.load(Ordering::Relaxed) => {
                spawn_next(&mut set, &mut pending);
            }
        }
    }
}

/// Keeps the IRC connection that delivered a login open, answering PINGs,
/// until dropped. Xbins logins may only be valid while their nick is online.
pub struct IrcPresence {
    stop: Option<oneshot::Sender<()>>,
    task: tokio::task::JoinHandle<()>,
}

impl IrcPresence {
    pub fn is_online(&self) -> bool {
        !self.task.is_finished()
    }
}

impl Drop for IrcPresence {
    fn drop(&mut self) {
        if let Some(stop) = self.stop.take() {
            let _ = stop.send(());
        }
    }
}

async fn stay_online(
    server: String,
    mut lines: Lines<BufReader<OwnedReadHalf>>,
    mut write: OwnedWriteHalf,
    mut stop: oneshot::Receiver<()>,
    events: Option<mpsc::UnboundedSender<IrcEvent>>,
) {
    let emit = |line: &str, outgoing: bool| {
        if let Some(tx) = &events {
            let _ = tx.send(IrcEvent::Raw {
                server: server.clone(),
                outgoing,
                line: line.to_string(),
            });
        }
    };
    loop {
        tokio::select! {
            _ = &mut stop => {
                emit("QUIT :thanks", true);
                let _ = write.write_all(b"QUIT :thanks\r\n").await;
                return;
            }
            line = lines.next_line() => {
                let Ok(Some(line)) = line else { return };
                emit(&line, false);
                if let Some(msg) = Message::parse(&line) && msg.command == "PING" {
                    let reply = format!("PONG :{}", msg.params.last().copied().unwrap_or(""));
                    emit(&reply, true);
                    if write.write_all(format!("{reply}\r\n").as_bytes()).await.is_err() {
                        return;
                    }
                }
            }
        }
    }
}

async fn try_server(
    server: &str,
    opts: &HandshakeOptions,
    events: Option<&mpsc::UnboundedSender<IrcEvent>>,
    progressed: &AtomicBool,
) -> Option<(XbinsLogin, IrcPresence)> {
    let emit = |e: IrcEvent| {
        if let Some(tx) = events {
            let _ = tx.send(e);
        }
    };
    let fail = |reason: String| {
        emit(IrcEvent::Failed {
            server: server.to_string(),
            reason,
        });
        None
    };

    emit(IrcEvent::Connecting {
        server: server.to_string(),
    });
    let started = Instant::now();
    let stream = match timeout(
        opts.connect_timeout,
        TcpStream::connect((server, opts.port)),
    )
    .await
    {
        Ok(Ok(s)) => s,
        Ok(Err(e)) => return fail(format!("connect: {e}")),
        Err(_) => return fail("connect: timed out".into()),
    };
    emit(IrcEvent::Connected {
        server: server.to_string(),
        after: started.elapsed(),
    });

    let deadline = Instant::now() + opts.login_timeout;
    let (read, mut write) = stream.into_split();
    let mut lines = BufReader::new(read).lines();

    let mut nick = random_word(9);
    let mut joined = false;
    let mut asked = false;

    macro_rules! send {
        ($($arg:tt)*) => {{
            let line = format!($($arg)*);
            emit(IrcEvent::Raw { server: server.to_string(), outgoing: true, line: line.clone() });
            if let Err(e) = write.write_all(format!("{line}\r\n").as_bytes()).await {
                return fail(format!("send: {e}"));
            }
        }};
    }

    send!("NICK {nick}");
    send!("USER {} 0 * :{}", random_word(8), random_word(8));

    loop {
        let line = match timeout_at(deadline, lines.next_line()).await {
            Ok(Ok(Some(l))) => l,
            Ok(Ok(None)) => return fail("server closed the connection".into()),
            Ok(Err(e)) => return fail(format!("read: {e}")),
            Err(_) => return fail("timed out waiting for the login".into()),
        };
        emit(IrcEvent::Raw {
            server: server.to_string(),
            outgoing: false,
            line: line.clone(),
        });
        let Some(msg) = Message::parse(&line) else {
            continue;
        };

        match msg.command {
            "PING" => send!("PONG :{}", msg.params.last().copied().unwrap_or("")),
            "001" => {
                progressed.store(true, Ordering::Relaxed);
                emit(IrcEvent::Registered {
                    server: server.to_string(),
                    nick: nick.clone(),
                });
                send!("JOIN {CHANNEL}");
            }
            // Nickname in use or refused: pick another.
            "432" | "433" | "436" if !joined => {
                nick = random_word(9);
                send!("NICK {nick}");
            }
            // 332 = channel topic, 366 = end of the names list. Either means
            // the join went through; 366 always arrives, the topic may not.
            "332" | "366" if !asked => {
                if !joined {
                    joined = true;
                    emit(IrcEvent::Joined {
                        server: server.to_string(),
                    });
                }
                asked = true;
                send!("PRIVMSG {CHANNEL} :!list");
                emit(IrcEvent::AskedForLogin {
                    server: server.to_string(),
                });
            }
            "PRIVMSG" | "NOTICE" => {
                if let Some(text) = msg.params.last()
                    && let Some(login) = parse_login(text)
                {
                    let (stop_tx, stop_rx) = oneshot::channel();
                    let task = tokio::spawn(stay_online(
                        server.to_string(),
                        lines,
                        write,
                        stop_rx,
                        events.cloned(),
                    ));
                    return Some((
                        login,
                        IrcPresence {
                            stop: Some(stop_tx),
                            task,
                        },
                    ));
                }
            }
            "ERROR" => {
                return fail(format!(
                    "server error: {}",
                    msg.params.last().copied().unwrap_or("")
                ));
            }
            // 471-475: can't join the channel (full, invite-only, banned, ...).
            "471" | "473" | "474" | "475" => {
                return fail(format!("could not join {CHANNEL} ({})", msg.command));
            }
            _ => {}
        }
    }
}

/// One IRC message: `[:prefix] COMMAND param param :trailing param`.
#[derive(Debug, PartialEq)]
struct Message<'a> {
    prefix: Option<&'a str>,
    command: &'a str,
    params: Vec<&'a str>,
}

impl<'a> Message<'a> {
    fn parse(line: &'a str) -> Option<Self> {
        let mut rest = line.trim_end_matches(['\r', '\n']);
        // IRCv3 message tags, if a server sends them.
        if rest.starts_with('@') {
            rest = rest.split_once(' ')?.1;
        }
        let mut prefix = None;
        if let Some(r) = rest.strip_prefix(':') {
            let (p, r) = r.split_once(' ')?;
            prefix = Some(p);
            rest = r;
        }
        let rest = rest.trim_start_matches(' ');
        let (command, mut rest) = rest.split_once(' ').unwrap_or((rest, ""));
        if command.is_empty() {
            return None;
        }
        let mut params = Vec::new();
        loop {
            rest = rest.trim_start_matches(' ');
            if rest.is_empty() {
                break;
            }
            if let Some(trailing) = rest.strip_prefix(':') {
                params.push(trailing);
                break;
            }
            match rest.split_once(' ') {
                Some((p, r)) => {
                    params.push(p);
                    rest = r;
                }
                None => {
                    params.push(rest);
                    break;
                }
            }
        }
        Some(Self {
            prefix,
            command,
            params,
        })
    }
}

/// Reads the bot's reply. The labels and values are separated by IRC bold
/// codes (`\x02`): label, value, label, value, ... with the FTP address first,
/// then the port, user name and password.
pub fn parse_login(text: &str) -> Option<XbinsLogin> {
    if !text.to_ascii_uppercase().contains("FTP ADDRESS") {
        return None;
    }
    let mut parts: Vec<String> = text
        .split('\x02')
        .map(|p| strip_formatting(p).trim().to_string())
        .filter(|p| !p.is_empty())
        .collect();
    if parts.len() < 8 {
        return None;
    }
    let port = parts[3].parse().ok()?;
    let password = std::mem::take(&mut parts[7]);
    let user = std::mem::take(&mut parts[5]);
    let host = std::mem::take(&mut parts[1]);
    Some(XbinsLogin {
        host,
        port,
        user,
        password,
    })
}

/// Removes IRC colour and style codes other than bold.
fn strip_formatting(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut chars = s.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '\x03' => {
                // \x03[fg[,bg]] with up to two digits each.
                for _ in 0..2 {
                    if chars.peek().is_some_and(|c| c.is_ascii_digit()) {
                        chars.next();
                    }
                }
                if chars.peek() == Some(&',') {
                    chars.next();
                    for _ in 0..2 {
                        if chars.peek().is_some_and(|c| c.is_ascii_digit()) {
                            chars.next();
                        }
                    }
                }
            }
            '\x0f' | '\x16' | '\x1d' | '\x1e' | '\x1f' => {}
            c => out.push(c),
        }
    }
    out
}

/// A pronounceable random word, for nicknames and user names.
fn random_word(len: usize) -> String {
    const CONSONANTS: &[u8] = b"bcdfghjklmnprstvwz";
    const VOWELS: &[u8] = b"aeiou";
    let mut word = String::with_capacity(len);
    let mut consonant = fastrand::bool();
    while word.len() < len {
        let set = if consonant { CONSONANTS } else { VOWELS };
        word.push(set[fastrand::usize(..set.len())] as char);
        consonant = !consonant;
    }
    word
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_messages() {
        let m = Message::parse(":irc.example.net 001 vokamire :Welcome to EFnet").unwrap();
        assert_eq!(m.prefix, Some("irc.example.net"));
        assert_eq!(m.command, "001");
        assert_eq!(m.params, vec!["vokamire", "Welcome to EFnet"]);

        let m = Message::parse("PING :12345").unwrap();
        assert_eq!((m.command, m.params), ("PING", vec!["12345"]));

        let m = Message::parse(":a!b@c PRIVMSG me :hello there").unwrap();
        assert_eq!(m.params, vec!["me", "hello there"]);

        let m = Message::parse("@time=x :srv 366 me #xbins :End of /NAMES list.").unwrap();
        assert_eq!(m.command, "366");
        assert!(Message::parse("").is_none());
    }

    #[test]
    fn parses_bot_login() {
        let text = "\x02FTP ADDRESS:\x02 ftp.example.org \x02PORT:\x02 21 \x02USERNAME:\x02 xbox \x02PASSWORD:\x02 s3cret \x02HAVE FUN\x02 :)";
        let login = parse_login(text).unwrap();
        assert_eq!(
            login,
            XbinsLogin {
                host: "ftp.example.org".into(),
                port: 21,
                user: "xbox".into(),
                password: "s3cret".into()
            }
        );
    }

    #[test]
    fn ignores_other_messages() {
        assert!(parse_login("hello everyone").is_none());
        assert!(
            parse_login("\x02FTP ADDRESS:\x02 host \x02PORT:\x02 notaport \x02U\x02 u \x02P\x02 p")
                .is_none()
        );
    }

    #[test]
    fn strips_colours() {
        assert_eq!(strip_formatting("\x0303,01green\x0f text"), "green text");
    }

    #[test]
    fn random_words_have_requested_length() {
        let w = random_word(9);
        assert_eq!(w.len(), 9);
        assert!(w.chars().all(|c| c.is_ascii_lowercase()));
    }
}
