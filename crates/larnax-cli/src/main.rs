//! larnax-cli: a command-line test bench for larnax-core.

use std::collections::VecDeque;
use std::io::Write;
use std::path::PathBuf;
use std::time::Instant;

use anyhow::{Context, Result};
use clap::{Parser, Subcommand};
use larnax_core::ftp::{self, EntryKind};
use larnax_core::{HandshakeOptions, IrcEvent, XbinsConnection};
use tokio::sync::mpsc;

#[derive(Parser)]
#[command(name = "larnax-cli", about = "Larnax command-line test bench", version)]
struct Cli {
    /// Show every IRC line sent and received.
    #[arg(long, short, global = true)]
    verbose: bool,
    #[command(subcommand)]
    cmd: Cmd,
}

#[derive(Subcommand)]
enum Cmd {
    /// Get an Xbins FTP login through IRC and check it works.
    Login {
        /// Then test whether the same login works again after these delays (seconds).
        #[arg(long, value_delimiter = ',')]
        reuse_after: Vec<u64>,
    },
    /// List a folder on Xbins.
    Ls {
        #[arg(default_value = "/")]
        path: String,
    },
    /// Download one file from Xbins (resumes a partial download).
    Get {
        remote: String,
        /// Folder to save into.
        #[arg(long, default_value = ".")]
        to: PathBuf,
    },
    /// Walk the folder tree and report how big it is.
    Crawl {
        #[arg(default_value = "/")]
        path: String,
        /// Stop descending below this depth.
        #[arg(long)]
        max_depth: Option<usize>,
        /// Write every entry as `path<TAB>size` to this file.
        #[arg(long)]
        out: Option<PathBuf>,
    },
}

#[tokio::main]
async fn main() -> Result<()> {
    let cli = Cli::parse();
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| "warn,larnax_core=info".into()),
        )
        .with_target(false)
        .init();

    let conn = connect(cli.verbose).await?;
    let mut session = conn.session;
    let login = conn.login;
    let irc = conn.irc;

    match cli.cmd {
        Cmd::Login { reuse_after } => {
            if reuse_after.is_empty() {
                session.quit().await;
                return Ok(());
            }
            let try_login = |label: String| {
                let login = login.clone();
                async move {
                    let r = ftp::Session::connect(
                        &login.host,
                        login.port,
                        &login.user,
                        &login.password,
                    )
                    .await;
                    println!(
                        "{label}: {}",
                        match &r {
                            Ok(_) => "accepted".to_string(),
                            Err(e) => format!("refused ({e})"),
                        }
                    );
                    r.ok()
                }
            };
            // A second session while the first is still open (parallel transfers).
            let second = try_login("2nd session while 1st open, IRC online".into()).await;
            if let Some(s) = second {
                s.quit().await;
            }
            session.quit().await;
            let started = Instant::now();
            for secs in reuse_after {
                let wait = std::time::Duration::from_secs(secs).saturating_sub(started.elapsed());
                tokio::time::sleep(wait).await;
                let label = format!(
                    "reuse {:>4}s after quitting FTP, IRC {}",
                    started.elapsed().as_secs(),
                    if irc.is_online() { "online" } else { "gone" }
                );
                if let Some(s) = try_login(label).await {
                    s.quit().await;
                }
            }
            drop(irc);
            tokio::time::sleep(std::time::Duration::from_secs(5)).await;
            if let Some(s) = try_login("reuse 5s after leaving IRC".into()).await {
                s.quit().await;
            }
            return Ok(());
        }
        Cmd::Ls { path } => {
            for e in session
                .list(&path)
                .await
                .with_context(|| format!("listing {path}"))?
            {
                let size = if e.kind == EntryKind::Dir {
                    "<DIR>".to_string()
                } else {
                    human(e.size)
                };
                let name = if e.kind == EntryKind::Dir {
                    format!("{}/", e.name)
                } else {
                    e.name
                };
                println!("{size:>10}  {name}");
            }
        }
        Cmd::Get { remote, to } => {
            let name = remote.rsplit('/').next().unwrap_or(&remote);
            let local = to.join(name);
            let started = Instant::now();
            let mut last = Instant::now();
            let bytes = session
                .download(&remote, &local, |done, total| {
                    if last.elapsed().as_millis() >= 250 || done == total {
                        last = Instant::now();
                        let pct = (done * 100).checked_div(total).unwrap_or(100);
                        let rate = done as f64 / started.elapsed().as_secs_f64().max(0.001);
                        print!(
                            "\r{pct:>3}%  {} / {}  {}/s   ",
                            human(done),
                            human(total),
                            human(rate as u64)
                        );
                        let _ = std::io::stdout().flush();
                    }
                })
                .await?;
            println!(
                "\nsaved {} ({}) in {:.1}s",
                local.display(),
                human(bytes),
                started.elapsed().as_secs_f64()
            );
        }
        Cmd::Crawl {
            path,
            max_depth,
            out,
        } => crawl(&mut session, &path, max_depth, out).await?,
    }
    session.quit().await;
    Ok(())
}

async fn connect(verbose: bool) -> Result<XbinsConnection> {
    let (tx, mut rx) = mpsc::unbounded_channel();
    // Runs for the life of the IRC connection; not awaited.
    tokio::spawn(async move {
        while let Some(ev) = rx.recv().await {
            match ev {
                IrcEvent::Connecting { server } => eprintln!("> {server}: connecting"),
                IrcEvent::Connected { server, after } => {
                    eprintln!("> {server}: connected in {:.1}s", after.as_secs_f64())
                }
                IrcEvent::Registered { server, nick } => {
                    eprintln!("> {server}: registered as {nick}")
                }
                IrcEvent::Joined { server } => eprintln!("> {server}: joined #xbins"),
                IrcEvent::AskedForLogin { server } => eprintln!("> {server}: sent !list"),
                IrcEvent::Failed { server, reason } => eprintln!("> {server}: gave up ({reason})"),
                IrcEvent::Raw {
                    server,
                    outgoing,
                    line,
                } if verbose => {
                    eprintln!(
                        "  {server} {} {}",
                        if outgoing { "<<" } else { ">>" },
                        line.escape_debug()
                    )
                }
                IrcEvent::Raw { .. } => {}
            }
        }
    });
    let started = Instant::now();
    let result = larnax_core::connect_xbins(&HandshakeOptions::default(), Some(tx)).await;
    let conn = result?;
    let login = &conn.login;
    eprintln!(
        "FTP ACCESS GRANTED: {}@{}:{} (password {}) in {:.1}s",
        login.user,
        login.host,
        login.port,
        mask(&login.password),
        started.elapsed().as_secs_f64()
    );
    Ok(conn)
}

async fn crawl(
    session: &mut ftp::Session,
    root: &str,
    max_depth: Option<usize>,
    out: Option<PathBuf>,
) -> Result<()> {
    let mut out = match out {
        Some(p) => Some(std::io::BufWriter::new(
            std::fs::File::create(&p).with_context(|| format!("creating {}", p.display()))?,
        )),
        None => None,
    };
    let started = Instant::now();
    let (mut dirs, mut files, mut bytes, mut errors) = (0u64, 0u64, 0u64, 0u64);
    let mut queue = VecDeque::from([(root.to_string(), 0usize)]);
    while let Some((dir, depth)) = queue.pop_front() {
        let entries = match session.list(&dir).await {
            Ok(e) => e,
            Err(e) => {
                errors += 1;
                eprintln!("\n! {dir}: {e}");
                continue;
            }
        };
        dirs += 1;
        for e in entries {
            let path = ftp::join(&dir, &e.name);
            if let Some(w) = out.as_mut() {
                let size = if e.kind == EntryKind::Dir {
                    "-".to_string()
                } else {
                    e.size.to_string()
                };
                writeln!(
                    w,
                    "{}{}\t{size}",
                    path,
                    if e.kind == EntryKind::Dir { "/" } else { "" }
                )?;
            }
            match e.kind {
                EntryKind::Dir if max_depth.is_none_or(|m| depth < m) => {
                    queue.push_back((path, depth + 1))
                }
                EntryKind::Dir => {}
                _ => {
                    files += 1;
                    bytes += e.size;
                }
            }
        }
        if dirs % 25 == 0 {
            eprint!(
                "\r{dirs} folders, {files} files, {} so far, {} folders queued   ",
                human(bytes),
                queue.len()
            );
        }
    }
    eprintln!();
    println!(
        "folders: {dirs}\nfiles:   {files}\nsize:    {} ({bytes} bytes)\nerrors:  {errors}\ntime:    {:.0}s",
        human(bytes),
        started.elapsed().as_secs_f64()
    );
    Ok(())
}

fn human(n: u64) -> String {
    const UNITS: [&str; 6] = ["B", "KB", "MB", "GB", "TB", "PB"];
    let mut v = n as f64;
    let mut i = 0;
    while v >= 1024.0 && i < UNITS.len() - 1 {
        v /= 1024.0;
        i += 1;
    }
    if i == 0 {
        format!("{n} B")
    } else {
        format!("{v:.1} {}", UNITS[i])
    }
}

fn mask(s: &str) -> String {
    match s.chars().count() {
        0..=2 => "*".repeat(s.len()),
        n => format!("{}{}", s.chars().next().unwrap(), "*".repeat(n - 1)),
    }
}
