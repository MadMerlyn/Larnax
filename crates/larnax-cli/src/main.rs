//! larnax-cli: a command-line test bench for larnax-core.

use std::collections::{HashMap, VecDeque};
use std::io::Write;
use std::path::PathBuf;
use std::time::{Duration, Instant};

use anyhow::{Context, Result, bail};
use clap::{Parser, Subcommand};
use larnax_core::engine::{Engine, EngineConfig, Event, Job, JobState, LaneStatus, Loc, Remote};
use larnax_core::ftp::{self, EntryKind};
use larnax_core::index::Index;
use larnax_core::{HandshakeOptions, IrcEvent};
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
    /// Download files or folders from Xbins (resumes partial downloads).
    Get {
        #[arg(required = true)]
        remote: Vec<String>,
        /// Folder to save into.
        #[arg(long, default_value = ".")]
        to: PathBuf,
        /// Test browsing during a download: list this folder...
        #[arg(long)]
        browse: Option<String>,
        /// ...this many seconds after the first download starts.
        #[arg(long, default_value_t = 5)]
        browse_after: u64,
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
        /// Also put every listing in the Xbins index the app searches
        /// (the app's own, or the one `--index-file` names).
        #[arg(long)]
        index: bool,
        #[arg(long)]
        index_file: Option<PathBuf>,
    },
    /// Search the saved Xbins index (made by the app or `crawl --index`).
    /// Doesn't use Xbins.
    Search {
        /// Words that must all appear in the path, at least one in the name.
        query: Vec<String>,
        /// Show what turned up in the last this many days instead.
        #[arg(long)]
        new_days: Option<u64>,
        #[arg(long, default_value_t = 50)]
        limit: usize,
        #[arg(long)]
        index_file: Option<PathBuf>,
    },
    /// Look for FTP servers (such as softmodded Xboxes) on the local network.
    /// Doesn't use Xbins.
    Scan {
        #[arg(long, default_value_t = 21)]
        port: u16,
    },
    /// Check GitHub for a newer Larnax. Only looks: nothing is downloaded or
    /// installed (the app does that). Doesn't use Xbins.
    Update,
    /// Show local XBE files' titles and title images. Doesn't use Xbins.
    Xbe {
        #[arg(required = true)]
        files: Vec<PathBuf>,
        /// Save each decoded title image as raw RGBA in this folder
        /// (`<file name>.<width>x<height>.rgba`).
        #[arg(long)]
        dump: Option<PathBuf>,
    },
}

#[tokio::main]
async fn main() -> Result<()> {
    let cli = Cli::parse();
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env().unwrap_or_else(|_| "warn".into()),
        )
        .with_target(false)
        .init();

    if let Cmd::Scan { port } = &cli.cmd {
        return scan(*port).await;
    }
    if let Cmd::Update = &cli.cmd {
        return tokio::task::spawn_blocking(update_check).await?;
    }
    if let Cmd::Xbe { files, dump } = &cli.cmd {
        return xbe_info(files, dump.as_deref());
    }
    if let Cmd::Search {
        query,
        new_days,
        limit,
        index_file,
    } = &cli.cmd
    {
        return search(query, *new_days, *limit, index_file.clone());
    }
    if let Cmd::Login { reuse_after } = &cli.cmd {
        return login_test(cli.verbose, reuse_after).await;
    }

    // The CLI keeps its queue in memory so it never touches the app's queue.
    let config = EngineConfig {
        handshake: HandshakeOptions::default(),
        queue_file: None,
        ..EngineConfig::default()
    };
    let (engine, events) = Engine::start(config);
    let (jobs_tx, jobs_rx) = mpsc::unbounded_channel();
    tokio::spawn(print_events(events, cli.verbose, jobs_tx));

    let result = match cli.cmd {
        Cmd::Login { .. }
        | Cmd::Scan { .. }
        | Cmd::Xbe { .. }
        | Cmd::Search { .. }
        | Cmd::Update => {
            unreachable!()
        }
        Cmd::Ls { path } => ls(&engine, &path).await,
        Cmd::Get {
            remote,
            to,
            browse,
            browse_after,
        } => get(&engine, jobs_rx, &remote, &to, browse, browse_after).await,
        Cmd::Crawl {
            path,
            max_depth,
            out,
            index,
            index_file,
        } => {
            let index = match (index, index_file.or_else(larnax_core::index::default_path)) {
                (true, Some(file)) => Some(file),
                (true, None) => bail!("no config folder for the index; give --index-file"),
                (false, _) => None,
            };
            crawl(&engine, &path, max_depth, out, index).await
        }
    };
    engine.shutdown().await;
    result
}

async fn ls(engine: &Engine, path: &str) -> Result<()> {
    let entries = engine
        .list(Remote::Xbins, path)
        .await
        .map_err(anyhow::Error::msg)
        .with_context(|| format!("listing {path}"))?;
    for e in entries {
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
    Ok(())
}

async fn get(
    engine: &Engine,
    mut jobs: mpsc::UnboundedReceiver<Job>,
    remotes: &[String],
    to: &std::path::Path,
    browse: Option<String>,
    browse_after: u64,
) -> Result<()> {
    // Look each path up in its parent folder to learn whether it is a folder, and its size.
    for remote in remotes {
        let trimmed = remote.trim_end_matches('/');
        let (parent, name) = trimmed
            .rsplit_once('/')
            .context("give a full path, like /XBOX/file.zip")?;
        let parent = if parent.is_empty() { "/" } else { parent };
        let entries = engine
            .list(Remote::Xbins, parent)
            .await
            .map_err(anyhow::Error::msg)?;
        let Some(entry) = entries.iter().find(|e| e.name == name) else {
            bail!("{remote}: not found in {parent}");
        };
        engine.enqueue(
            Loc::Remote(Remote::Xbins, trimmed.to_string()),
            entry.kind == EntryKind::Dir,
            entry.size,
            Loc::Local(to.to_path_buf()),
        );
    }

    let mut states: HashMap<u64, JobState> = HashMap::new();
    let mut browse_at: Option<Instant> = None;
    let mut browse = browse;
    let started = Instant::now();
    loop {
        let job = tokio::select! {
            j = jobs.recv() => match j { Some(j) => j, None => break },
            _ = tokio::time::sleep(Duration::from_millis(200)), if browse_at.is_some() => {
                if browse_at.is_some_and(|t| Instant::now() >= t)
                    && let Some(path) = browse.take()
                {
                    browse_at = None;
                    let t = Instant::now();
                    eprintln!("\n[browse] listing {path} during the download...");
                    match engine.list(Remote::Xbins, &path).await {
                        Ok(e) => eprintln!("[browse] {} entries in {:.1}s; download resumes", e.len(), t.elapsed().as_secs_f64()),
                        Err(e) => eprintln!("[browse] failed: {e}"),
                    }
                }
                continue;
            }
        };
        if browse.is_some()
            && browse_at.is_none()
            && matches!(job.state, JobState::Active { done, .. } if done > 0)
        {
            browse_at = Some(Instant::now() + Duration::from_secs(browse_after));
        }
        states.insert(job.id, job.state.clone());
        if states.values().all(|s| {
            matches!(
                s,
                JobState::Done(_) | JobState::Failed(_) | JobState::Cancelled
            )
        }) {
            break;
        }
    }
    let failed = states
        .values()
        .filter(|s| matches!(s, JobState::Failed(_)))
        .count();
    let done: u64 = states
        .values()
        .map(|s| if let JobState::Done(b) = s { *b } else { 0 })
        .sum();
    println!(
        "\n{} jobs, {failed} failed, {} downloaded in {:.0}s",
        states.len(),
        human(done),
        started.elapsed().as_secs_f64()
    );
    Ok(())
}

async fn print_events(
    mut events: mpsc::UnboundedReceiver<Event>,
    verbose: bool,
    jobs: mpsc::UnboundedSender<Job>,
) {
    let mut last_state: HashMap<u64, String> = HashMap::new();
    while let Some(ev) = events.recv().await {
        match ev {
            Event::Lane { lane, status, .. } => match status {
                LaneStatus::Off => eprintln!("[lane {lane}] offline"),
                LaneStatus::Connecting => eprintln!("[lane {lane}] connecting to Xbins..."),
                LaneStatus::Online { user } => {
                    eprintln!("[lane {lane}] FTP ACCESS GRANTED as {user}")
                }
                LaneStatus::Error(e) => eprintln!("[lane {lane}] {e}"),
            },
            Event::Irc { lane, event } => print_irc(lane, event, verbose),
            Event::Notice(text) => eprintln!("  {text}"),
            Event::Job(job) => {
                let label = match &job.state {
                    JobState::Active {
                        done, total, rate, ..
                    } => {
                        let pct = (done * 100).checked_div(*total).unwrap_or(100);
                        if !job.is_dir {
                            eprint!(
                                "\r  {pct:>3}%  {} / {}  {}/s  {}   ",
                                human(*done),
                                human(*total),
                                human(*rate as u64),
                                short(&job_path(&job))
                            );
                        }
                        "active".to_string()
                    }
                    JobState::Waiting => "waiting".into(),
                    JobState::Verifying { .. } => "checking checksum".into(),
                    JobState::Extracting { .. } => "unpacking".into(),
                    JobState::Retrying { attempt, error, .. } => {
                        format!("retry {attempt}: {error}")
                    }
                    JobState::Failed(e) => format!("FAILED: {e}"),
                    JobState::Done(bytes) => format!("done ({})", human(*bytes)),
                    JobState::Cancelled => "cancelled".into(),
                };
                if last_state.get(&job.id) != Some(&label) {
                    if label != "active" || job.is_dir {
                        eprintln!("\n  #{} {}: {label}", job.id, short(&job_path(&job)));
                    }
                    last_state.insert(job.id, label);
                }
                let _ = jobs.send(job);
            }
            Event::Removed(_) | Event::Paused(_) => {}
        }
    }
}

fn print_irc(lane: usize, ev: IrcEvent, verbose: bool) {
    match ev {
        IrcEvent::Connecting { server } => eprintln!("[lane {lane}] {server}: connecting"),
        IrcEvent::Connected { server, after } => eprintln!(
            "[lane {lane}] {server}: connected in {:.1}s",
            after.as_secs_f64()
        ),
        IrcEvent::Registered { server, nick } => {
            eprintln!("[lane {lane}] {server}: registered as {nick}")
        }
        IrcEvent::Joined { server } => eprintln!("[lane {lane}] {server}: joined #xbins"),
        IrcEvent::AskedForLogin { server } => eprintln!("[lane {lane}] {server}: sent !list"),
        IrcEvent::Failed { server, reason } => {
            eprintln!("[lane {lane}] {server}: gave up ({reason})")
        }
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

/// Checks how an Xbins login can be reused. Each login appears to be good for
/// exactly one FTP session (tested 2026-12-13); this keeps that checkable.
async fn login_test(verbose: bool, reuse_after: &[u64]) -> Result<()> {
    let (tx, rx) = mpsc::unbounded_channel();
    tokio::spawn(async move {
        let mut rx = rx;
        while let Some(ev) = rx.recv().await {
            print_irc(0, ev, verbose);
        }
    });
    let started = Instant::now();
    let conn = larnax_core::connect_xbins(&HandshakeOptions::default(), Some(tx)).await?;
    let login = conn.login.clone();
    eprintln!(
        "FTP ACCESS GRANTED: {}@{}:{} in {:.1}s",
        login.user,
        login.host,
        login.port,
        started.elapsed().as_secs_f64()
    );
    if reuse_after.is_empty() {
        conn.session.quit().await;
        return Ok(());
    }
    let try_login = |label: String| {
        let login = login.clone();
        async move {
            let r =
                ftp::Session::connect(&login.host, login.port, &login.user, &login.password).await;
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
    if let Some(s) = try_login("2nd session while 1st open, IRC online".into()).await {
        s.quit().await;
    }
    conn.session.quit().await;
    let started = Instant::now();
    for &secs in reuse_after {
        tokio::time::sleep(Duration::from_secs(secs).saturating_sub(started.elapsed())).await;
        let label = format!(
            "reuse {:>4}s after quitting FTP, IRC {}",
            started.elapsed().as_secs(),
            if conn.irc.is_online() {
                "online"
            } else {
                "gone"
            }
        );
        if let Some(s) = try_login(label).await {
            s.quit().await;
        }
    }
    drop(conn.irc);
    tokio::time::sleep(Duration::from_secs(5)).await;
    if let Some(s) = try_login("reuse 5s after leaving IRC".into()).await {
        s.quit().await;
    }
    Ok(())
}

async fn crawl(
    engine: &Engine,
    root: &str,
    max_depth: Option<usize>,
    out: Option<PathBuf>,
    index_file: Option<PathBuf>,
) -> Result<()> {
    let mut index = index_file.as_deref().map(Index::load);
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
        let entries = match engine.list(Remote::Xbins, &dir).await {
            Ok(e) => e,
            Err(e) => {
                errors += 1;
                eprintln!("\n! {dir}: {e}");
                continue;
            }
        };
        dirs += 1;
        if let Some(i) = index.as_mut() {
            i.update(&dir, &entries, larnax_core::index::unix_now());
        }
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
        if dirs.is_multiple_of(25) {
            eprint!(
                "\r{dirs} folders, {files} files, {} so far, {} folders queued   ",
                human(bytes),
                queue.len()
            );
        }
    }
    eprintln!();
    if let (Some(i), Some(file)) = (index.as_mut(), index_file.as_deref()) {
        i.save(file)
            .with_context(|| format!("saving {}", file.display()))?;
        eprintln!("index saved to {}", file.display());
    }
    println!(
        "folders: {dirs}\nfiles:   {files}\nsize:    {} ({bytes} bytes)\nerrors:  {errors}\ntime:    {:.0}s",
        human(bytes),
        started.elapsed().as_secs_f64()
    );
    Ok(())
}

fn search(
    query: &[String],
    new_days: Option<u64>,
    limit: usize,
    index_file: Option<PathBuf>,
) -> Result<()> {
    let file = index_file
        .or_else(larnax_core::index::default_path)
        .context("no config folder; give --index-file")?;
    if !file.exists() {
        bail!("no index at {} yet", file.display());
    }
    let loaded = Instant::now();
    let index = Index::load(&file);
    let load_time = loaded.elapsed();
    let started = Instant::now();
    let hits = match new_days {
        Some(days) => index.new_since(
            larnax_core::index::unix_now().saturating_sub(days * 86_400),
            limit,
        ),
        None => index.search(&query.join(" "), limit),
    };
    let search_time = started.elapsed();
    for h in &hits {
        let size = if h.entry.is_dir {
            "<DIR>".to_string()
        } else {
            human(h.entry.size)
        };
        println!("{size:>10}  {}", h.path());
    }
    let s = index.stats(
        larnax_core::index::unix_now(),
        larnax_core::index::REFRESH_AFTER,
    );
    eprintln!(
        "{} hits · index: {} folders, {} files, {} folders not yet listed · loaded in {} ms, searched in {} ms",
        hits.len(),
        s.folders,
        s.files,
        s.unlisted,
        load_time.as_millis(),
        search_time.as_millis()
    );
    Ok(())
}

fn short(path: &str) -> &str {
    let n = path.chars().count();
    if n <= 50 {
        path
    } else {
        &path[path.char_indices().nth(n - 50).map_or(0, |(i, _)| i)..]
    }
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

fn job_path(job: &Job) -> String {
    match &job.src {
        Loc::Remote(_, p) => p.clone(),
        Loc::Local(p) => p.display().to_string(),
        Loc::Image(p, inner) => format!("{}!/{inner}", p.display()),
    }
}

fn update_check() -> Result<()> {
    use larnax_core::update;
    let current = env!("CARGO_PKG_VERSION");
    println!("this is Larnax {current}");
    match update::check(&update::Web::new(), current, update::platform()).map_err(anyhow::Error::msg)? {
        None => println!("no newer release"),
        Some(r) => {
            println!("Larnax {} is out: {}", r.version, r.page);
            match &r.asset {
                Some(a) => println!("  {} ({}), SHA-256 {}", a.name, human(a.size), a.sha256),
                None => println!("  no file for this system with a known checksum"),
            }
        }
    }
    Ok(())
}

async fn scan(port: u16) -> Result<()> {
    use larnax_core::lan;
    let locals = lan::local_addresses();
    println!(
        "scanning port {port} around {}",
        locals
            .iter()
            .map(|ip| ip.to_string())
            .collect::<Vec<_>>()
            .join(", ")
    );
    let start = Instant::now();
    let found = lan::scan(port).await.map_err(anyhow::Error::msg)?;
    for f in &found {
        let tag = if f.busy {
            "BUSY"
        } else if f.xbox {
            "XBOX"
        } else {
            "FTP "
        };
        println!("{tag} {:<15} {}", f.ip, f.greeting);
    }
    println!(
        "{} found in {:.1}s",
        found.len(),
        start.elapsed().as_secs_f64()
    );
    Ok(())
}

fn xbe_info(files: &[PathBuf], dump: Option<&std::path::Path>) -> Result<()> {
    use larnax_core::xbe;
    for path in files {
        let data = std::fs::read(path).with_context(|| path.display().to_string())?;
        let head = &data[..data.len().min(xbe::HEAD_BYTES)];
        let Some(info) = xbe::parse(head) else {
            println!(
                "{}: not an XBE (or its certificate is past the head)",
                path.display()
            );
            continue;
        };
        let image = match info.image {
            None => "no title image".to_string(),
            Some(span) => {
                let start = span.offset as usize;
                let bytes = data.get(start..start + span.len as usize);
                let magic = bytes
                    .and_then(|b| b.get(..4))
                    .map(|m| String::from_utf8_lossy(m).into_owned())
                    .unwrap_or_default();
                match bytes.and_then(xbe::decode_image) {
                    Some(icon) => {
                        if let Some(dir) = dump {
                            let name = path
                                .file_name()
                                .map(|n| n.to_string_lossy().into_owned())
                                .unwrap_or_default();
                            let out =
                                dir.join(format!("{name}.{}x{}.rgba", icon.width, icon.height));
                            std::fs::write(&out, &icon.rgba)?;
                        }
                        format!("image {}x{} ({magic})", icon.width, icon.height)
                    }
                    None => format!(
                        "image at {:#x}, {} bytes, not decoded ({magic:?})",
                        span.offset, span.len
                    ),
                }
            }
        };
        println!(
            "{}: \"{}\" {} · {image}",
            path.display(),
            info.title,
            info.title_id_text()
        );
    }
    Ok(())
}
