//! Finding FTP servers (such as softmodded Xboxes) on the local network.
//!
//! Every address in the /24 around each of this computer's private IPv4
//! addresses is tried on the FTP port. A server that answers has its
//! greeting read and is sent QUIT straight away: nothing logs in.

use std::net::{IpAddr, Ipv4Addr, SocketAddr};
use std::sync::Arc;
use std::time::Duration;

use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream;
use tokio::sync::Semaphore;
use tokio::time::timeout;

const CONNECT_TIMEOUT: Duration = Duration::from_millis(600);
const GREETING_TIMEOUT: Duration = Duration::from_millis(1500);
/// Connection attempts at once.
const PARALLEL: usize = 128;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Found {
    pub ip: Ipv4Addr,
    pub port: u16,
    /// The greeting's text, without the `220` code.
    pub greeting: String,
    /// The greeting names an Xbox dashboard or FTP server.
    pub xbox: bool,
}

/// Words in greetings from Xbox dashboards and their FTP servers.
/// Collected from what testers report; add to it as they do.
const XBOX_WORDS: &[&str] = &[
    "xbox",
    "unleashx",
    "xbmc",
    "avalaunch",
    "evox",
    "evolutionx",
    "nexgen",
    "xexmenu",
    "aurora",
    "freestyle",
    "fsd",
    "dashlaunch",
    "prometheos",
    "cerbios",
];

pub fn looks_like_xbox(greeting: &str) -> bool {
    let g = greeting.to_lowercase();
    XBOX_WORDS.iter().any(|w| {
        // Short words must be whole words ("fsd" mustn't match "fsdx");
        // longer ones may be part of one ("xbox" in "XBMC4Xbox").
        g.split(|c: char| !c.is_ascii_alphanumeric())
            .any(|part| part == *w || (w.len() >= 4 && part.contains(w)))
    })
}

/// The private IPv4 addresses of this computer (VPN and virtual adapters
/// included; link-local and loopback left out).
pub fn local_addresses() -> Vec<Ipv4Addr> {
    let mut out: Vec<Ipv4Addr> = if_addrs::get_if_addrs()
        .unwrap_or_default()
        .into_iter()
        .filter_map(|i| match i.ip() {
            IpAddr::V4(ip) if ip.is_private() && !ip.is_loopback() => Some(ip),
            _ => None,
        })
        .collect();
    out.sort();
    out.dedup();
    out
}

/// The addresses to try: each /24 around `locals`, without `locals`
/// themselves, the network and the broadcast address.
pub fn candidates(locals: &[Ipv4Addr]) -> Vec<Ipv4Addr> {
    let mut out = Vec::new();
    for ip in locals {
        let [a, b, c, _] = ip.octets();
        for d in 1..=254u8 {
            let cand = Ipv4Addr::new(a, b, c, d);
            if !locals.contains(&cand) && !out.contains(&cand) {
                out.push(cand);
            }
        }
    }
    out
}

/// Tries one address; the greeting if an FTP server answers.
pub async fn probe(ip: Ipv4Addr, port: u16) -> Option<Found> {
    let addr = SocketAddr::new(IpAddr::V4(ip), port);
    let mut stream = timeout(CONNECT_TIMEOUT, TcpStream::connect(addr))
        .await
        .ok()?
        .ok()?;
    let greeting = timeout(GREETING_TIMEOUT, read_greeting(&mut stream))
        .await
        .ok()??;
    let _ = timeout(Duration::from_millis(300), stream.write_all(b"QUIT\r\n")).await;
    Some(Found {
        ip,
        port,
        xbox: looks_like_xbox(&greeting),
        greeting,
    })
}

/// Reads a `220` greeting (one line, or several as `220-` … `220 `).
async fn read_greeting(stream: &mut TcpStream) -> Option<String> {
    let mut data = Vec::new();
    let mut buf = [0u8; 512];
    loop {
        let n = stream.read(&mut buf).await.ok()?;
        if n == 0 {
            break;
        }
        data.extend_from_slice(&buf[..n]);
        let text = String::from_utf8_lossy(&data);
        if text.lines().any(|l| l.starts_with("220 ")) || data.len() > 4096 {
            break;
        }
        // A one-line reply other than 220-…: done.
        if text.ends_with('\n') && !text.starts_with("220-") {
            break;
        }
    }
    parse_greeting(&String::from_utf8_lossy(&data))
}

/// The text of a `220` greeting; `None` if it isn't one.
pub fn parse_greeting(text: &str) -> Option<String> {
    if !text.starts_with("220") {
        return None;
    }
    let parts: Vec<&str> = text
        .lines()
        .map(|l| {
            let l = l.trim();
            l.strip_prefix("220-")
                .or_else(|| l.strip_prefix("220 "))
                .or_else(|| l.strip_prefix("220"))
                .unwrap_or(l)
                .trim()
        })
        .filter(|l| !l.is_empty())
        .collect();
    Some(parts.join(" "))
}

/// Scans the local network for FTP servers on `port`, Xbox-looking ones
/// first, then by address.
pub async fn scan(port: u16) -> Result<Vec<Found>, String> {
    let locals = local_addresses();
    if locals.is_empty() {
        return Err("this computer has no local network address".into());
    }
    let sem = Arc::new(Semaphore::new(PARALLEL));
    let mut tasks = tokio::task::JoinSet::new();
    for ip in candidates(&locals) {
        let sem = sem.clone();
        tasks.spawn(async move {
            let _permit = sem.acquire_owned().await.ok()?;
            probe(ip, port).await
        });
    }
    let mut found = Vec::new();
    while let Some(r) = tasks.join_next().await {
        if let Ok(Some(f)) = r {
            found.push(f);
        }
    }
    found.sort_by(|a, b| b.xbox.cmp(&a.xbox).then(a.ip.cmp(&b.ip)));
    Ok(found)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn greetings() {
        assert_eq!(
            parse_greeting("220 UnleashX FTP Server\r\n").as_deref(),
            Some("UnleashX FTP Server")
        );
        assert_eq!(
            parse_greeting("220-Welcome\r\n220-to XBMC\r\n220 ready\r\n").as_deref(),
            Some("Welcome to XBMC ready")
        );
        assert_eq!(parse_greeting("SSH-2.0-OpenSSH\r\n"), None);
    }

    #[test]
    fn xbox_words() {
        assert!(looks_like_xbox("UnleashX FTP Server"));
        assert!(looks_like_xbox("XBMC4Xbox FTP"));
        assert!(looks_like_xbox("Aurora FTP ready"));
        assert!(looks_like_xbox("FSD FTP"));
        assert!(!looks_like_xbox("FileZilla Server 1.8"));
        assert!(!looks_like_xbox("Pure-FTPd [privsep]"));
        assert!(!looks_like_xbox("vsFTPd 3.0.5 fsdx"));
    }

    #[test]
    fn candidates_skip_self_and_repeat_subnets() {
        let me = Ipv4Addr::new(192, 168, 1, 20);
        let also = Ipv4Addr::new(192, 168, 1, 21);
        let c = candidates(&[me, also]);
        assert_eq!(c.len(), 252);
        assert!(!c.contains(&me) && !c.contains(&also));
        assert!(!c.contains(&Ipv4Addr::new(192, 168, 1, 0)));
        assert!(!c.contains(&Ipv4Addr::new(192, 168, 1, 255)));
    }

    #[tokio::test]
    async fn probes_a_local_greeter() {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = listener.local_addr().unwrap().port();
        tokio::spawn(async move {
            let (mut s, _) = listener.accept().await.unwrap();
            s.write_all(b"220 UnleashX FTP\r\n").await.unwrap();
            let mut buf = [0u8; 16];
            let _ = s.read(&mut buf).await;
        });
        let f = probe(Ipv4Addr::LOCALHOST, port).await.unwrap();
        assert_eq!(f.greeting, "UnleashX FTP");
        assert!(f.xbox);
    }
}
