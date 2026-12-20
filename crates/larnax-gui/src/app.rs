//! The main window: header, two panes, queue and log, function-key bar,
//! the connect screen, and the dialogs.

use std::collections::{BTreeMap, HashMap, VecDeque};
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime};

use eframe::egui::{
    self, Align, Align2, Color32, Frame, Id, Key, Layout, Margin, Modifiers, Order, Panel, Pos2,
    Rect, RichText, ScrollArea, Sense, Stroke, StrokeKind, vec2,
};
use larnax_core::engine::{
    Check, Engine, EngineConfig, Event, FsOp, FtpServer, Job, JobId, JobState, LaneStatus, Loc,
    Remote, ServerId,
};
use larnax_core::fatx;
use larnax_core::ftp::{self, Entry};
use larnax_core::index::{self as xindex, CrawlEvent, Hit, Index, Stats};
use larnax_core::lan;
use larnax_core::saves::{self as core_saves, SaveRef, Title, Udata};
use larnax_core::store::{self as core_store, Phase};
use larnax_core::update::{self as core_update, Release};
use larnax_core::xbe::{self, XbeInfo};
use larnax_core::{HandshakeOptions, IrcEvent};

use crate::goto::{Folders, GoAction, GoTo};
use crate::pane::{self, Endpoint, EndpointMenu, Item, Pane, PaneAction, ProgramIcon, Row};
use crate::rain::{self, Motion, MotionPolicy, Rain};
use crate::saves::{Confirm, CopyPlan, Saves, SavesAction, Side, Status};
use crate::search::{self, IndexView, Search, SearchAction};
use crate::servers;
use crate::settings::{PaneSettings, Settings};
use crate::sound::Sound;
use crate::store::{self as store_ui, Store, StoreAction, StoreData, Work};
use crate::theme;
use crate::updates::{self, Stage, UpdateAction, UpdateDialog};

const LOG_CAP: usize = 2000;
const VERSION: &str = env!("CARGO_PKG_VERSION");
const QUEUE_ROW_H: f32 = 20.0;
const REVEAL_SECS: f64 = 0.9;
const LINE_DECODE_SECS: f64 = 0.5;
/// Folders and XBEs looked at for titles in one listing, at most.
const TITLE_CAP: usize = 300;
/// A folder opened from the index is listed again if its copy is older.
const REVALIDATE_SECS: u64 = 3600;

/// Where an XBE is: this computer (`None`) or a remote, and its path.
type TitleKey = (Option<Remote>, String);

enum Msg {
    Engine(Event),
    Listed {
        pane: usize,
        at: Remote,
        path: String,
        result: Result<Vec<Entry>, String>,
    },
    /// File operations on an FTP server finished: each name with its result.
    OpsDone {
        pane: usize,
        kind: OpKind,
        results: Vec<(String, Result<(), String>)>,
        select: Option<String>,
    },
    /// An XBE's title was read (or found missing) for a pane's row.
    Title {
        pane: usize,
        epoch: u64,
        key: TitleKey,
        row: String,
        info: Option<XbeInfo>,
    },
    /// An XBE's title image was read (or couldn't be) for a pane's row.
    Icon {
        pane: usize,
        epoch: u64,
        key: TitleKey,
        row: String,
        icon: Option<xbe::Icon>,
    },
    /// The LAN scan for FTP servers finished.
    Scanned(Result<Vec<lan::Found>, String>),
    /// The saved Xbins index is loaded.
    IndexLoaded(Stats),
    Crawl(CrawlEvent),
    /// Search results for the search dialog's search `generation`.
    Searched {
        generation: u64,
        hits: Vec<Hit>,
    },
    // go to folder
    /// The game and app folders on an Xbox were found (or not).
    Folders {
        server: ServerId,
        result: Result<larnax_core::folders::Found, String>,
    },
    /// A suggested folder was made (or not) before opening it in `pane`.
    GoMade {
        pane: usize,
        server: ServerId,
        path: String,
        result: Result<(), String>,
    },
    // saved games
    /// A library's read got as far as `done` games of `total`.
    SavesProgress {
        side: Side,
        generation: u64,
        done: usize,
        total: usize,
    },
    /// A library was read: the Xbox's saves folder (for the Xbox) and the
    /// games with saves.
    SavesLoaded {
        side: Side,
        generation: u64,
        result: Result<(Option<Udata>, Vec<Title>), String>,
    },
    /// Saves were queued for copying into `to`.
    SavesQueued {
        to: Side,
        result: Result<usize, String>,
    },
    /// Saves were deleted from the Xbox.
    SavesDeleted {
        n: usize,
        result: Result<(), String>,
    },
    /// Saves found in a folder were added to the library.
    SavesImported(Result<usize, String>),
    // homebrew store
    /// The store's list of programs was read (or not).
    StoreApps(Result<Vec<core_store::App>, String>),
    /// A program's versions were read (or not).
    StoreVersions {
        app: String,
        result: Result<Vec<core_store::Version>, String>,
    },
    /// Whether the program to install is already on the Xbox.
    StoreChecked {
        req: store_ui::Request,
        exists: bool,
    },
    /// An install's download got this far.
    StoreProgress { phase: Phase, got: u64, size: u64 },
    /// An install's files are ready in `dir` (inside its own `stage`
    /// folder), or why not.
    StorePrepared {
        req: store_ui::Request,
        stage: PathBuf,
        result: Result<PathBuf, String>,
    },
    // updates
    /// A look for a newer Larnax finished; `manual` from Setup's CHECK NOW.
    UpdateChecked {
        manual: bool,
        result: Result<Option<Release>, String>,
    },
    /// The new version's download got this far.
    UpdateProgress { got: u64, size: u64 },
    /// The new version is in place (the program to start), or why not.
    UpdateInstalled(Result<PathBuf, String>),
}

#[derive(Clone, Copy, PartialEq)]
enum OpKind {
    Mkdir,
    Rename,
    Delete,
}

struct LogLine {
    time: String,
    src: &'static str,
    msg: String,
    warn: bool,
}

/// The full-window connect sequence shown while the first Xbins login is
/// fetched. Never blocks: a click or Esc skips it and the connection goes on.
struct Overlay {
    rain: Rain,
    lines: Vec<(String, f64, bool)>,
    reveal_start: Option<f64>,
    failed: bool,
}

/// The add/edit form for an FTP server.
struct ServerForm {
    /// `None` for a new server.
    id: Option<ServerId>,
    name: String,
    host: String,
    port: String,
    user: String,
    password: String,
    fatx: bool,
    error: Option<String>,
    /// The LAN scan, once started.
    scan: Option<Scan>,
}

enum Scan {
    Running,
    Done(Vec<lan::Found>),
    Failed(String),
}

impl ServerForm {
    fn new() -> Self {
        Self {
            id: None,
            name: String::new(),
            host: String::new(),
            port: "21".into(),
            user: String::new(),
            password: String::new(),
            fatx: true,
            error: None,
            scan: None,
        }
    }

    fn edit(s: &FtpServer) -> Self {
        Self {
            id: Some(s.id.clone()),
            name: s.name.clone(),
            host: s.host.clone(),
            port: s.port.to_string(),
            user: s.user.clone(),
            password: s.password.clone(),
            fatx: s.fatx,
            error: None,
            scan: None,
        }
    }
}

// Only one dialog is open at a time, so the size of the biggest doesn't matter.
#[allow(clippy::large_enum_variant)]
enum Dialog {
    MkDir {
        pane: usize,
        name: String,
    },
    Rename {
        pane: usize,
        from: String,
        to: String,
    },
    Delete {
        pane: usize,
        names: Vec<String>,
    },
    /// F5 would replace these names in the other pane.
    Overwrite {
        names: Vec<String>,
    },
    Setup,
    /// The saved servers, or the form for one. `pane` shows the server once
    /// it's saved (when the dialog was opened from that pane's menu).
    Servers {
        form: Option<ServerForm>,
        pane: Option<usize>,
    },
    Search(Search),
    /// Go to a game or app folder on an Xbox (Ctrl+G).
    GoTo(GoTo),
    /// Saved games on an Xbox and on this computer (Ctrl+S).
    Saves(Saves),
    /// The homebrew store (Ctrl+B).
    Store(Store),
    /// A newer Larnax is out.
    Update(UpdateDialog),
}

enum ServerAction {
    Scan,
    Add,
    Edit(ServerId),
    Delete(ServerId),
    Save,
    Back,
}

#[derive(Clone, Copy)]
enum Cmd {
    SwitchPane,
    Rename,
    Copy,
    MkDir,
    Delete,
    Search,
    Saves,
    Store,
    Filter,
    Log,
    Setup,
    Quit,
}

const KEYS: [(&str, Cmd); 12] = [
    ("TAB", Cmd::SwitchPane),
    ("F2", Cmd::Rename),
    ("F5", Cmd::Copy),
    ("F7", Cmd::MkDir),
    ("F8", Cmd::Delete),
    ("A-F7", Cmd::Search),
    ("^S", Cmd::Saves),
    ("^B", Cmd::Store),
    ("^F", Cmd::Filter),
    ("^L", Cmd::Log),
    ("F9", Cmd::Setup),
    ("F10", Cmd::Quit),
];

impl Cmd {
    /// The label next to the key in the function-key bar.
    fn label(self) -> String {
        match self {
            Cmd::SwitchPane => t!("key-pane"),
            Cmd::Rename => t!("key-rename"),
            Cmd::Copy => t!("key-copy"),
            Cmd::MkDir => t!("key-mkdir"),
            Cmd::Delete => t!("key-delete"),
            Cmd::Search => t!("key-search"),
            Cmd::Saves => t!("key-saves"),
            Cmd::Store => t!("key-store"),
            Cmd::Filter => t!("key-filter"),
            Cmd::Log => t!("key-log"),
            Cmd::Setup => t!("key-setup"),
            Cmd::Quit => t!("key-quit"),
        }
    }
}

pub struct App {
    rt: tokio::runtime::Runtime,
    engine: Engine,
    tx: mpsc::Sender<Msg>,
    rx: mpsc::Receiver<Msg>,
    ctx: egui::Context,
    settings: Settings,
    servers: Vec<FtpServer>,
    system_reduce: bool,
    panes: [Pane; 2],
    active: usize,
    jobs: BTreeMap<JobId, Job>,
    lanes: Vec<(Remote, LaneStatus)>,
    paused: bool,
    log: VecDeque<LogLine>,
    xbins_cache: HashMap<String, (Vec<Row>, Instant)>,
    /// XBE titles read so far; `None` where there was no XBE.
    titles: HashMap<TitleKey, Option<XbeInfo>>,
    /// XBE title images read so far; `None` where there was none usable.
    icons: HashMap<TitleKey, Option<ProgramIcon>>,
    /// Bumped whenever a pane's listing changes, so a title read for the
    /// old listing stops.
    title_gen: [Arc<AtomicU64>; 2],
    header_rain: Rain,
    header_glitch_until: f64,
    overlay: Option<Overlay>,
    dialog: Option<Dialog>,
    dialog_focus: bool,
    started: bool,
    offline: bool,
    /// Tab was pressed this frame (taken out before egui's focus moves see it).
    tab: bool,
    /// The theme on screen (SYSTEM resolved to a real one).
    shown_theme: theme::Theme,
    sound: Sound,
    /// 7-Zip or WinRAR, for RAR files, if installed.
    rar_tool: Option<PathBuf>,
    /// Every Xbins listing seen, for searching and quick folder opening.
    index: Arc<Mutex<Index>>,
    /// Where the index is saved; `None` when offline (not saved).
    index_file: Option<PathBuf>,
    index_loaded: bool,
    index_stats: Stats,
    /// Turns the background crawl on and off.
    crawl_on: tokio::sync::watch::Sender<bool>,
    /// When the crawl last listed a folder (`now()` time).
    crawled_at: f64,
    /// A folder each pane shows from the index while it's listed again.
    revalidate: [Option<String>; 2],
    /// Game and app folders found on each Xbox, once per run (Ctrl+G).
    folders: HashMap<ServerId, Folders>,
    /// Saved games' names and pictures already read, for this computer's
    /// library and each Xbox (Ctrl+S).
    saves_pc_cache: core_saves::Cache,
    saves_xbox_cache: HashMap<ServerId, core_saves::Cache>,
    /// The homebrew store's list, versions and install, once per run (Ctrl+B).
    store: StoreData,
    /// The store popup's search and picks, kept while it is closed.
    store_ui: Option<Store>,
    /// A newer release, once a check has found one.
    update: Option<Release>,
    update_checking: bool,
    /// CHECK NOW's result, shown in Setup (text, and whether it's a warning).
    update_note: Option<(String, bool)>,
    /// The new version to start once the app has closed.
    restart: Option<PathBuf>,
}

impl App {
    pub fn new(cc: &eframe::CreationContext<'_>) -> Self {
        let settings = Settings::load();
        crate::i18n::apply(settings.language.as_deref());
        let settings_theme = settings
            .theme
            .resolve(cc.egui_ctx.system_theme(), settings.light_theme);
        theme::install(&cc.egui_ctx, settings_theme);
        rain::install_atlas(&cc.egui_ctx);
        let servers = servers::load();
        let rt = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(2)
            .enable_all()
            .build()
            .expect("tokio runtime");
        let (tx, rx) = mpsc::channel();
        // LARNAX_OFFLINE=1: no real IRC servers (so no bot requests), the queue
        // kept in memory, and settings not saved. For working on the UI.
        let offline = std::env::var_os("LARNAX_OFFLINE").is_some();
        let (engine, mut events) = {
            let _guard = rt.enter();
            let mut config = EngineConfig {
                handshake: HandshakeOptions::default(),
                extract: settings.extract,
                delete_archives: settings.delete_archives,
                verify: settings.verify,
                servers: servers.clone(),
                ..EngineConfig::default()
            };
            if offline {
                // A reserved test address (RFC 5737) that never answers: the
                // connect screen shows its dialling state, then gives up.
                config.handshake.servers = vec!["192.0.2.1".into()];
                config.handshake.parallel = 1;
                config.queue_file = None;
            }
            Engine::start(config)
        };
        // The Xbins index: loaded in the background, then the crawl starts.
        // Offline, it's searchable but never saved or crawled.
        let index = Arc::new(Mutex::new(Index::new()));
        let index_path = xindex::default_path();
        let index_file = if offline { None } else { index_path.clone() };
        let (crawl_on, crawl_rx) = tokio::sync::watch::channel(settings.index && !offline);
        {
            let index = index.clone();
            let index_file = index_file.clone();
            let engine = engine.clone();
            let tx = tx.clone();
            let ctx = cc.egui_ctx.clone();
            rt.spawn(async move {
                let loaded = match index_path {
                    Some(p) => tokio::task::spawn_blocking(move || Index::load(&p))
                        .await
                        .unwrap_or_default(),
                    None => Index::new(),
                };
                let stats = {
                    let mut i = index.lock().expect("index lock");
                    let early = std::mem::replace(&mut *i, loaded);
                    i.absorb(early);
                    i.stats(xindex::unix_now(), xindex::REFRESH_AFTER)
                };
                let _ = tx.send(Msg::IndexLoaded(stats));
                ctx.request_repaint();
                if offline {
                    return;
                }
                let (crawl_tx, mut crawl_events) = tokio::sync::mpsc::unbounded_channel();
                tokio::spawn(xindex::crawl(engine, index, index_file, crawl_rx, crawl_tx));
                while let Some(e) = crawl_events.recv().await {
                    if tx.send(Msg::Crawl(e)).is_err() {
                        break;
                    }
                    ctx.request_repaint();
                }
            });
        }

        let forward = tx.clone();
        let ctx = cc.egui_ctx.clone();
        rt.spawn(async move {
            while let Some(e) = events.recv().await {
                if forward.send(Msg::Engine(e)).is_err() {
                    break;
                }
                ctx.request_repaint();
            }
        });

        let make = |p: &PaneSettings| {
            // A pane left on a server that has since been deleted shows
            // the local folder instead.
            let endpoint = match &p.endpoint {
                Endpoint::Ftp(id) if !servers.iter().any(|s| &s.id == id) => Endpoint::Local,
                e => e.clone(),
            };
            Pane::new(
                endpoint,
                p.xbins_path.clone(),
                p.local_path.clone(),
                p.ftp_paths.clone(),
            )
        };
        let panes = [make(&settings.panes[0]), make(&settings.panes[1])];
        // Start on the Xbins pane, where downloads are picked.
        let active = panes
            .iter()
            .position(|p| p.endpoint == Endpoint::Xbins)
            .unwrap_or(0);
        let wants_xbins = panes.iter().any(|p| p.endpoint == Endpoint::Xbins);
        let overlay = wants_xbins.then(|| Overlay {
            rain: Rain::new(16.0),
            lines: vec![
                (format!("TEAM MADMEN // LARNAX v{VERSION}"), 0.0, false),
                (t!("connect-reaching").to_uppercase(), 0.0, false),
            ],
            reveal_start: None,
            failed: false,
        });

        Self {
            rt,
            engine,
            tx,
            rx,
            ctx: cc.egui_ctx.clone(),
            settings,
            servers,
            system_reduce: rain::system_reduce_motion(),
            panes,
            active,
            jobs: BTreeMap::new(),
            lanes: Vec::new(),
            paused: false,
            log: VecDeque::new(),
            xbins_cache: HashMap::new(),
            titles: HashMap::new(),
            icons: HashMap::new(),
            title_gen: Default::default(),
            header_rain: Rain::new(14.0),
            header_glitch_until: f64::NEG_INFINITY,
            overlay,
            dialog: None,
            dialog_focus: false,
            started: false,
            offline,
            tab: false,
            shown_theme: settings_theme,
            sound: Sound::default(),
            rar_tool: larnax_core::extract::rar_tool(),
            index,
            index_file,
            index_loaded: false,
            index_stats: Stats::default(),
            crawl_on,
            crawled_at: f64::NEG_INFINITY,
            revalidate: Default::default(),
            folders: HashMap::new(),
            saves_pc_cache: core_saves::Cache::default(),
            saves_xbox_cache: HashMap::new(),
            store: StoreData::default(),
            store_ui: None,
            update: None,
            update_checking: false,
            update_note: None,
            restart: None,
        }
    }

    fn motion(&self) -> MotionPolicy {
        MotionPolicy::new(self.settings.motion, self.system_reduce)
    }

    fn now(&self) -> f64 {
        self.ctx.input(|i| i.time)
    }

    fn log(&mut self, src: &'static str, msg: impl Into<String>, warn: bool) {
        let time = chrono::Local::now().format("%H:%M:%S").to_string();
        self.log.push_back(LogLine {
            time,
            src,
            msg: msg.into(),
            warn,
        });
        while self.log.len() > LOG_CAP {
            self.log.pop_front();
        }
    }

    fn overlay_line(&mut self, text: impl Into<String>, warn: bool) {
        let now = self.now();
        if let Some(o) = &mut self.overlay {
            o.lines.push((text.into(), now, warn));
            if warn {
                o.failed = true;
                self.sound.stop();
            }
        }
    }

    fn glitch(&mut self) {
        self.header_glitch_until = self.now() + pane::GLITCH_SECS;
    }

    fn menu(&self) -> EndpointMenu {
        EndpointMenu {
            servers: self
                .servers
                .iter()
                .map(|s| (s.id.clone(), s.name.clone()))
                .collect(),
        }
    }

    /// The name of the Xbox a pane shows, if it shows one.
    fn pane_xbox(&self, pane: usize) -> Option<String> {
        match &self.panes[pane].endpoint {
            Endpoint::Ftp(id) => self
                .servers
                .iter()
                .find(|s| &s.id == id && s.fatx)
                .map(|s| s.name.clone()),
            _ => None,
        }
    }

    fn remote_name(&self, at: &Remote) -> String {
        match at {
            Remote::Xbins => "Xbins".into(),
            Remote::Ftp(id) => self
                .servers
                .iter()
                .find(|s| &s.id == id)
                .map(|s| s.name.clone())
                .unwrap_or_else(|| "FTP".into()),
        }
    }

    /// "Xbins:/XBOX/Apps/x.zip", "My Xbox:/E/Apps", or a local path.
    fn loc_label(&self, loc: &Loc) -> String {
        match loc {
            Loc::Local(p) => p.display().to_string(),
            Loc::Remote(at, path) => format!("{}:{path}", self.remote_name(at)),
            Loc::Image(p, inner) => format!("{}!/{inner}", p.display()),
        }
    }

    // ------------------------------------------------------------ listings

    fn list_remote(&mut self, pane: usize, at: Remote, path: String, force: bool) {
        let now = self.now();
        if force {
            let inside = format!("{}/", path.trim_end_matches('/'));
            let place = Some(at.clone());
            self.titles
                .retain(|(p, k), _| *p != place || !k.starts_with(&inside));
            self.icons
                .retain(|(p, k), _| *p != place || !k.starts_with(&inside));
        }
        if !force
            && at == Remote::Xbins
            && let Some((rows, listed)) = self.xbins_cache.get(&path)
        {
            let (rows, listed) = (rows.clone(), *listed);
            let p = &mut self.panes[pane];
            p.set_remote_path(path);
            p.set_rows(rows, now);
            p.listed_at = Some(listed);
            return;
        }
        // Seen before (this run or an earlier one): show the saved listing
        // at once, and list it again quietly if it's old.
        let mut quiet = false;
        if !force && at == Remote::Xbins {
            let saved = self
                .index
                .lock()
                .expect("index lock")
                .folder(&path)
                .map(|f| {
                    let rows: Vec<Row> = f
                        .entries
                        .iter()
                        .filter_map(|e| Row::from_entry(&e.to_entry()))
                        .collect();
                    (rows, f.listed)
                });
            if let Some((rows, listed)) = saved {
                let age = xindex::unix_now().saturating_sub(listed);
                let p = &mut self.panes[pane];
                p.set_remote_path(path.clone());
                p.set_rows(rows, now);
                p.listed_at = Instant::now().checked_sub(Duration::from_secs(age));
                // At startup the first listing is what connects to Xbins.
                if age < REVALIDATE_SECS && self.overlay.is_none() {
                    return;
                }
                self.revalidate[pane] = Some(path.clone());
                quiet = true;
            }
        }
        if !quiet {
            self.panes[pane].loading = Some(path.clone());
        }
        let engine = self.engine.clone();
        let tx = self.tx.clone();
        let ctx = self.ctx.clone();
        self.rt.spawn(async move {
            let result = engine.list(at.clone(), &path).await;
            let _ = tx.send(Msg::Listed {
                pane,
                at,
                path,
                result,
            });
            ctx.request_repaint();
        });
    }

    /// Shows the titles of the programs in a pane's listing: each folder's
    /// `default.xbe` and each `.xbe` file. Known ones show at once; the rest
    /// are read in the background, one at a time, local folders and Xbox
    /// servers only (never Xbins, and not other FTP servers).
    fn start_titles(&mut self, pane: usize) {
        let epoch = self.title_gen[pane].fetch_add(1, Ordering::Relaxed) + 1;
        let p = &self.panes[pane];
        let place: Option<Remote> = match &p.endpoint {
            Endpoint::Xbins => return,
            Endpoint::Ftp(_) if self.pane_xbox(pane).is_none() => return,
            Endpoint::Ftp(id) => Some(Remote::Ftp(id.clone())),
            Endpoint::Local => None,
        };
        let local_dir = match &place {
            None => match p.local_dir() {
                Some(d) => Some(d),
                None => return, // the drive list
            },
            Some(_) => None,
        };
        let remote_dir = p.remote_path();
        let wanted: Vec<(String, String)> = p
            .rows
            .iter()
            .filter(|r| r.is_dir || r.name.to_lowercase().ends_with(".xbe"))
            .take(TITLE_CAP)
            .map(|r| {
                let path = match &local_dir {
                    Some(d) if r.is_dir => d.join(&r.name).join("default.xbe"),
                    Some(d) => d.join(&r.name),
                    None if r.is_dir => {
                        return (
                            r.name.clone(),
                            ftp::join(&ftp::join(&remote_dir, &r.name), "default.xbe"),
                        );
                    }
                    None => return (r.name.clone(), ftp::join(&remote_dir, &r.name)),
                };
                (r.name.clone(), path.to_string_lossy().into_owned())
            })
            .collect();
        let mut todo = Vec::new();
        // Known titles whose icons are still to read: (row, path, where).
        let mut icon_todo = Vec::new();
        for (row, path) in wanted {
            let key = (place.clone(), path.clone());
            match self.titles.get(&key) {
                Some(Some(info)) => {
                    self.panes[pane].titles.insert(row.clone(), info.clone());
                    match (self.icons.get(&key), info.image) {
                        (Some(Some(icon)), _) => {
                            self.panes[pane].icons.insert(row, icon.clone());
                        }
                        (None, Some(span)) => icon_todo.push((row, path, span)),
                        _ => {}
                    }
                }
                Some(None) => {}
                None => todo.push((row, path)),
            }
        }
        if todo.is_empty() && icon_todo.is_empty() {
            return;
        }
        let current = self.title_gen[pane].clone();
        let engine = self.engine.clone();
        let tx = self.tx.clone();
        let ctx = self.ctx.clone();
        self.rt.spawn(async move {
            // Titles first, for the whole listing; then the icons, which
            // are a second, larger read each.
            for (row, path) in todo {
                if current.load(Ordering::Relaxed) != epoch {
                    return;
                }
                let head = match &place {
                    Some(at) => {
                        match engine.read_head(at.clone(), &path, xbe::HEAD_BYTES).await {
                            Ok(h) => h,
                            // The server is unhappy (or gone): leave the rest.
                            Err(_) => return,
                        }
                    }
                    None => {
                        let p = path.clone();
                        tokio::task::spawn_blocking(move || read_local_head(&p))
                            .await
                            .ok()
                            .flatten()
                    }
                };
                let info = head.as_deref().and_then(xbe::parse);
                if let Some(span) = info.as_ref().and_then(|i| i.image) {
                    icon_todo.push((row.clone(), path.clone(), span));
                }
                let _ = tx.send(Msg::Title {
                    pane,
                    epoch,
                    key: (place.clone(), path),
                    row,
                    info,
                });
                ctx.request_repaint();
            }
            for (row, path, span) in icon_todo {
                if current.load(Ordering::Relaxed) != epoch {
                    return;
                }
                let data = match &place {
                    Some(at) => {
                        match engine
                            .read_range(at.clone(), &path, span.offset, span.len as usize)
                            .await
                        {
                            Ok(d) => d,
                            Err(_) => return,
                        }
                    }
                    None => {
                        let p = path.clone();
                        tokio::task::spawn_blocking(move || read_local_range(&p, span))
                            .await
                            .ok()
                            .flatten()
                    }
                };
                let icon = data.as_deref().and_then(xbe::decode_image);
                let _ = tx.send(Msg::Icon {
                    pane,
                    epoch,
                    key: (place.clone(), path),
                    row,
                    icon,
                });
                ctx.request_repaint();
            }
        });
    }

    fn load_local(&mut self, pane: usize, dir: Option<PathBuf>, select: Option<String>) {
        let now = self.now();
        match pane::read_local(dir.as_deref()) {
            Ok(rows) => {
                let p = &mut self.panes[pane];
                p.local_path = dir;
                p.pending_select = select;
                p.set_rows(rows, now);
                self.start_titles(pane);
            }
            Err(e) => {
                let shown = dir
                    .as_ref()
                    .map(|d| d.display().to_string())
                    .unwrap_or_default();
                self.log("FS", format!("{shown}: {e}"), true);
                self.panes[pane].fail(e, now);
            }
        }
    }

    /// Lists whatever the pane shows again, selecting `select` (or keeping
    /// the selection).
    fn refresh_selecting(&mut self, pane: usize, select: Option<String>) {
        let keep = select.or_else(|| self.selected_name(pane));
        self.panes[pane].pending_select = keep.clone();
        match self.panes[pane].endpoint.remote() {
            Some(at) => {
                let path = self.panes[pane].remote_path();
                self.list_remote(pane, at, path, true);
            }
            None => {
                let dir = self.panes[pane].local_path.clone();
                if let Some(d) = &dir {
                    let inside = d.join("").to_string_lossy().into_owned();
                    self.titles
                        .retain(|(p, k), _| p.is_some() || !k.starts_with(&inside));
                    self.icons
                        .retain(|(p, k), _| p.is_some() || !k.starts_with(&inside));
                }
                self.load_local(pane, dir, keep);
            }
        }
    }

    fn refresh(&mut self, pane: usize) {
        self.refresh_selecting(pane, None);
    }

    fn selected_name(&self, pane: usize) -> Option<String> {
        match self.panes[pane].selected_item() {
            Some(Item::Row(i)) => Some(self.panes[pane].rows[i].name.clone()),
            _ => None,
        }
    }

    fn show_endpoint(&mut self, pane: usize, endpoint: Endpoint) {
        let p = &mut self.panes[pane];
        p.endpoint = endpoint;
        p.marked.clear();
        p.filter.clear();
        p.error = None;
        p.loading = None;
        p.rows.clear();
        match self.panes[pane].endpoint.remote() {
            Some(at) => {
                let path = self.panes[pane].remote_path();
                self.list_remote(pane, at, path, false);
            }
            None => {
                let dir = self.panes[pane].local_path.clone();
                self.load_local(pane, dir, None);
            }
        }
    }

    fn open(&mut self, pane: usize, item: Item) {
        let p = &self.panes[pane];
        let remote = p.endpoint.remote();
        match (remote, item) {
            (Some(at), Item::Up) => {
                let (parent, name) = pane::remote_parent(&p.remote_path());
                self.panes[pane].pending_select = name;
                self.list_remote(pane, at, parent, false);
            }
            (None, Item::Up) => {
                if let Some(dir) = p.local_path.clone() {
                    let (parent, name) = pane::local_parent(&dir);
                    self.load_local(pane, parent, name);
                }
            }
            (remote, Item::Row(i)) => {
                let row = p.rows[i].clone();
                if !row.is_dir {
                    let hint = if remote.is_some() {
                        t!("hint-copy-file")
                    } else {
                        t!("hint-open-file")
                    };
                    self.log("UI", format!("{}: {hint}", row.name), false);
                    return;
                }
                match remote {
                    Some(at) => {
                        let path = ftp::join(&p.remote_path(), &row.name);
                        self.list_remote(pane, at, path, false);
                    }
                    None => {
                        let dir = pane::local_child(p.local_path.as_deref(), &row.name);
                        self.load_local(pane, Some(dir), None);
                    }
                }
            }
        }
    }

    // ------------------------------------------------------------ messages

    fn drain(&mut self) {
        while let Ok(msg) = self.rx.try_recv() {
            match msg {
                Msg::Engine(e) => self.engine_event(e),
                Msg::Listed {
                    pane,
                    at,
                    path,
                    result,
                } => self.listed(pane, at, path, result),
                Msg::OpsDone {
                    pane,
                    kind,
                    results,
                    select,
                } => self.ops_done(pane, kind, results, select),
                Msg::Title {
                    pane,
                    epoch,
                    key,
                    row,
                    info,
                } => {
                    if self.title_gen[pane].load(Ordering::Relaxed) == epoch
                        && let Some(info) = &info
                    {
                        self.panes[pane].titles.insert(row, info.clone());
                    }
                    self.titles.insert(key, info);
                }
                Msg::Icon {
                    pane,
                    epoch,
                    key,
                    row,
                    icon,
                } => {
                    let icon = icon.map(|i| ProgramIcon::new(&self.ctx, &key.1, &i));
                    if self.title_gen[pane].load(Ordering::Relaxed) == epoch
                        && let Some(icon) = &icon
                    {
                        self.panes[pane].icons.insert(row, icon.clone());
                    }
                    self.icons.insert(key, icon);
                }
                Msg::IndexLoaded(stats) => {
                    self.index_loaded = true;
                    self.index_stats = stats;
                    let now = self.now();
                    if let Some(Dialog::Search(s)) = &mut self.dialog {
                        s.edited_at = Some(now);
                    }
                    if stats.folders > 0 {
                        self.log(
                            "IDX",
                            format!(
                                "Xbins index: {} folders, {} files",
                                stats.folders, stats.files
                            ),
                            false,
                        );
                    }
                }
                Msg::Crawl(e) => self.crawl_event(e),
                Msg::Searched { generation, hits } => {
                    if let Some(Dialog::Search(s)) = &mut self.dialog {
                        s.results(generation, hits);
                    }
                }
                Msg::Folders { server, result } => self.folders_found(server, result),
                Msg::GoMade {
                    pane,
                    server,
                    path,
                    result,
                } => self.go_made(pane, server, path, result),
                Msg::SavesProgress {
                    side,
                    generation,
                    done,
                    total,
                } => {
                    if let Some(Dialog::Saves(s)) = &mut self.dialog {
                        s.progress(side, generation, done, total);
                    }
                }
                Msg::SavesLoaded {
                    side,
                    generation,
                    result,
                } => self.saves_loaded(side, generation, result),
                Msg::SavesQueued { to, result } => self.saves_queued(to, result),
                Msg::SavesDeleted { n, result } => self.saves_deleted(n, result),
                Msg::SavesImported(result) => self.saves_imported(result),
                Msg::StoreApps(result) => {
                    self.store.list = match result {
                        Ok(apps) => {
                            self.log("STO", format!("homebrew store: {} programs", apps.len()), false);
                            store_ui::List::Ready(apps)
                        }
                        Err(e) => {
                            self.log("STO", format!("homebrew store: {e}"), true);
                            store_ui::List::Failed(e)
                        }
                    };
                }
                Msg::StoreVersions { app, result } => {
                    let v = match result {
                        Ok(v) => store_ui::Versions::Ready(v),
                        Err(e) => store_ui::Versions::Failed(e),
                    };
                    self.store.versions.insert(app, v);
                }
                Msg::StoreChecked { req, exists } => self.store_checked(req, exists),
                Msg::StoreProgress { phase, got, size } => {
                    if let Work::Preparing { phase: p, got: g, size: s, .. } = &mut self.store.work {
                        (*p, *g, *s) = (phase, got, size);
                    }
                }
                Msg::StorePrepared { req, stage, result } => self.store_prepared(req, stage, result),
                Msg::UpdateChecked { manual, result } => self.update_checked(manual, result),
                Msg::UpdateProgress { got, size } => {
                    if let Some(Dialog::Update(u)) = &mut self.dialog
                        && matches!(u.stage, Stage::Downloading { .. })
                    {
                        u.stage = Stage::Downloading { got, size };
                    }
                }
                Msg::UpdateInstalled(result) => self.update_installed(result),
                Msg::Scanned(result) => {
                    if let Some(Dialog::Servers {
                        form: Some(form), ..
                    }) = &mut self.dialog
                    {
                        form.scan = Some(match result {
                            Ok(found) => Scan::Done(found),
                            Err(e) => Scan::Failed(e),
                        });
                    }
                }
            }
        }
    }

    fn listed(
        &mut self,
        pane: usize,
        at: Remote,
        path: String,
        result: Result<Vec<Entry>, String>,
    ) {
        let now = self.now();
        let waiting = self.panes[pane].endpoint.remote().as_ref() == Some(&at)
            && self.panes[pane].loading.as_deref() == Some(path.as_str());
        // A folder shown from the index, listed again: update it in place.
        let quiet = self.revalidate[pane].as_deref() == Some(path.as_str());
        if quiet {
            self.revalidate[pane] = None;
        }
        let quiet = quiet
            && !waiting
            && self.panes[pane].endpoint == Endpoint::Xbins
            && self.panes[pane].loading.is_none()
            && self.panes[pane].xbins_path == path;
        match result {
            Ok(entries) => {
                let rows: Vec<Row> = entries.iter().filter_map(Row::from_entry).collect();
                if at == Remote::Xbins {
                    self.xbins_cache
                        .insert(path.clone(), (rows.clone(), Instant::now()));
                    self.index.lock().expect("index lock").update(
                        &path,
                        &entries,
                        xindex::unix_now(),
                    );
                }
                if waiting {
                    let p = &mut self.panes[pane];
                    p.set_remote_path(path);
                    p.set_rows(rows, now);
                    self.start_titles(pane);
                    // Once connected to an Xbox, find its game and app folders.
                    if let Remote::Ftp(id) = &at
                        && self.pane_xbox(pane).is_some()
                        && !self.folders.contains_key(id)
                    {
                        self.find_folders(id.clone());
                    }
                } else if quiet {
                    let same = {
                        let key = |r: &Row| (r.name.clone(), r.is_dir, r.size);
                        let mut a: Vec<_> = rows.iter().map(key).collect();
                        let mut b: Vec<_> = self.panes[pane].rows.iter().map(key).collect();
                        a.sort();
                        b.sort();
                        a == b
                    };
                    if same {
                        self.panes[pane].listed_at = Some(Instant::now());
                    } else {
                        let keep = self.selected_name(pane);
                        let p = &mut self.panes[pane];
                        p.pending_select = keep;
                        p.set_rows(rows, now);
                    }
                }
                if at == Remote::Xbins
                    && let Some(o) = &mut self.overlay
                    && o.reveal_start.is_none()
                {
                    o.lines
                        .push((t!("connect-open").to_uppercase(), now, false));
                    o.reveal_start = Some(now + 0.4);
                    if self.settings.sound {
                        self.sound.reveal();
                    }
                }
            }
            Err(e) => {
                let name = self.remote_name(&at);
                self.log("FTP", format!("{name}: listing {path}: {e}"), true);
                if at == Remote::Xbins {
                    self.overlay_line(
                        t!("connect-listing-failed", error = e.clone()).to_uppercase(),
                        true,
                    );
                }
                self.glitch();
                if waiting {
                    self.panes[pane].fail(e, now);
                }
            }
        }
    }

    fn crawl_event(&mut self, e: CrawlEvent) {
        match e {
            CrawlEvent::Listed { stats, .. } => {
                if self.crawled_at == f64::NEG_INFINITY {
                    self.log("IDX", "indexing Xbins while the connection is idle", false);
                }
                self.crawled_at = self.now();
                self.index_stats = stats;
            }
            CrawlEvent::Failed { path, error } => {
                self.log("IDX", format!("listing {path}: {error}"), true);
            }
            CrawlEvent::UpToDate(stats) => {
                self.index_stats = stats;
                self.log(
                    "IDX",
                    format!(
                        "Xbins index up to date: {} folders, {} files",
                        stats.folders, stats.files
                    ),
                    false,
                );
            }
        }
    }

    fn refresh_index_stats(&mut self) {
        self.index_stats = self
            .index
            .lock()
            .expect("index lock")
            .stats(xindex::unix_now(), xindex::REFRESH_AFTER);
    }

    fn index_view(&self) -> IndexView {
        IndexView {
            loaded: self.index_loaded,
            stats: self.index_stats,
            crawling: self.now() - self.crawled_at < 5.0,
            crawl_on: self.settings.index && !self.offline,
            now: xindex::unix_now(),
        }
    }

    /// Starts the search dialog's search once typing has settled.
    fn run_search(&mut self, now: f64) {
        let Some(Dialog::Search(s)) = &mut self.dialog else {
            return;
        };
        if !s.due(now) {
            if s.edited_at.is_some() {
                self.ctx.request_repaint_after(Duration::from_millis(50));
            }
            return;
        }
        s.edited_at = None;
        s.generation += 1;
        let generation = s.generation;
        let query = s.query.clone();
        let new_only = s.new_only;
        if query.trim().is_empty() && !new_only {
            s.results(generation, Vec::new());
            return;
        }
        s.searching = true;
        let index = self.index.clone();
        let tx = self.tx.clone();
        let ctx = self.ctx.clone();
        self.rt.spawn_blocking(move || {
            let hits = {
                let i = index.lock().expect("index lock");
                if new_only {
                    let since = xindex::unix_now().saturating_sub(search::NEW_DAYS * 86_400);
                    let words: Vec<String> =
                        query.split_whitespace().map(str::to_lowercase).collect();
                    i.new_since(since, usize::MAX)
                        .into_iter()
                        .filter(|h| {
                            let path = h.path().to_lowercase();
                            words.iter().all(|w| path.contains(w.as_str()))
                        })
                        .take(search::LIMIT)
                        .collect()
                } else {
                    i.search(&query, search::LIMIT)
                }
            };
            let _ = tx.send(Msg::Searched { generation, hits });
            ctx.request_repaint();
        });
    }

    /// Shows an Xbins folder, selecting `name` in it: in the active pane if
    /// it shows Xbins, else the other one if that does, else the active
    /// pane switches to Xbins.
    fn go_to_xbins(&mut self, folder: String, name: Option<String>) {
        let pane = if self.panes[self.active].endpoint == Endpoint::Xbins {
            self.active
        } else if self.panes[1 - self.active].endpoint == Endpoint::Xbins {
            1 - self.active
        } else {
            self.active
        };
        self.active = pane;
        let p = &mut self.panes[pane];
        if p.endpoint != Endpoint::Xbins {
            p.endpoint = Endpoint::Xbins;
            p.rows.clear();
        }
        p.marked.clear();
        p.filter.clear();
        p.error = None;
        p.loading = None;
        p.pending_select = name;
        self.list_remote(pane, Remote::Xbins, folder, false);
    }

    /// Queues a search hit into the pane that doesn't show Xbins (the
    /// inactive one if neither does).
    fn copy_hit(&mut self, hit: &Hit) {
        let dst = [1 - self.active, self.active]
            .into_iter()
            .find(|&i| self.panes[i].endpoint != Endpoint::Xbins);
        let Some(to) = dst.and_then(|i| self.pane_loc(i)) else {
            self.log("UI", t!("search-no-target"), true);
            self.glitch();
            return;
        };
        let src = Loc::Remote(Remote::Xbins, hit.path());
        self.engine
            .enqueue(src, hit.entry.is_dir, hit.entry.size, to.clone());
        let label = self.loc_label(&to);
        self.log("UI", t!("queued-items", n = 1, target = label), false);
    }

    fn ops_done(
        &mut self,
        pane: usize,
        kind: OpKind,
        results: Vec<(String, Result<(), String>)>,
        select: Option<String>,
    ) {
        let now = self.now();
        let effects = self.motion().effects;
        let mut fell = false;
        for (name, r) in results {
            match r {
                Ok(()) => {
                    let verb = match kind {
                        OpKind::Mkdir => "made",
                        OpKind::Rename => "renamed",
                        OpKind::Delete => "deleted",
                    };
                    self.log("FTP", format!("{verb} {name}"), false);
                    if kind == OpKind::Delete && effects {
                        self.panes[pane].start_fall(name, now);
                        fell = true;
                    }
                }
                Err(e) => {
                    self.log("FTP", format!("{name}: {e}"), true);
                    self.panes[pane].glitch(now);
                }
            }
        }
        // Deleted names fall away first; the listing refreshes after.
        if !fell {
            self.refresh_selecting(pane, select);
        }
    }

    fn engine_event(&mut self, e: Event) {
        match e {
            Event::Job(job) => self.job_event(job),
            Event::Removed(id) => {
                self.jobs.remove(&id);
            }
            Event::Paused(p) => self.paused = p,
            Event::Notice(text) => self.log("FS", text, false),
            Event::Lane { lane, at, status } => {
                if self.lanes.len() <= lane {
                    self.lanes
                        .resize(lane + 1, (Remote::Xbins, LaneStatus::Off));
                }
                let name = self.remote_name(&at);
                let xbins = at == Remote::Xbins;
                match &status {
                    LaneStatus::Off => self.log("FTP", format!("{name} lane {lane} closed"), false),
                    LaneStatus::Connecting if xbins => self.log(
                        "IRC",
                        format!("lane {lane}: asking the bot for a login"),
                        false,
                    ),
                    LaneStatus::Connecting => {
                        self.log("FTP", format!("connecting to {name}"), false)
                    }
                    LaneStatus::Online { user } => {
                        self.log("FTP", format!("{name} lane {lane} online as {user}"), false);
                        if xbins {
                            self.overlay_line(
                                t!("connect-logged-in", user = user.clone()).to_uppercase(),
                                false,
                            );
                        }
                    }
                    LaneStatus::Error(err) => {
                        self.log("FTP", format!("{name} lane {lane}: {err}"), true);
                        if xbins {
                            self.overlay_line(
                                t!("connect-failed", error = err.clone()).to_uppercase(),
                                true,
                            );
                        }
                        self.glitch();
                    }
                }
                self.lanes[lane] = (at, status);
            }
            Event::Irc { lane, event } => self.irc_event(lane, event),
        }
    }

    fn irc_event(&mut self, lane: usize, event: IrcEvent) {
        // English for the log; the connect screen gets the translation.
        let (line, shown, warn) = match event {
            IrcEvent::Connecting { server } => (
                format!("dialing {server}"),
                t!("connect-dialing", server = server.clone()),
                false,
            ),
            IrcEvent::Connected { server, after } => {
                let seconds = format!("{:.1}", after.as_secs_f64());
                (
                    format!("{server} answered ({seconds}s)"),
                    t!(
                        "connect-answered",
                        server = server.clone(),
                        seconds = seconds
                    ),
                    false,
                )
            }
            IrcEvent::Registered { server, nick } => (
                format!("registered on {server} as {nick}"),
                t!(
                    "connect-registered",
                    server = server.clone(),
                    nick = nick.clone()
                ),
                false,
            ),
            IrcEvent::Joined { server } => (
                format!("joined #xbins on {server}"),
                t!("connect-joined", server = server.clone()),
                false,
            ),
            IrcEvent::AskedForLogin { server } => (
                format!("asked the bot for a login on {server}"),
                t!("connect-asked", server = server.clone()),
                false,
            ),
            IrcEvent::Failed { server, reason } => {
                (format!("{server}: {reason}"), String::new(), true)
            }
            IrcEvent::Raw {
                server,
                outgoing,
                line,
            } => {
                if self.settings.raw_irc {
                    let dir = if outgoing { ">>" } else { "<<" };
                    self.log("IRC", format!("[{lane}] {server} {dir} {line}"), false);
                }
                return;
            }
        };
        self.log("IRC", format!("[{lane}] {line}"), warn);
        // A failed server is normal while others are still trying.
        if !warn {
            self.overlay_line(shown.to_uppercase(), false);
        }
    }

    fn job_event(&mut self, job: Job) {
        let before = self
            .jobs
            .get(&job.id)
            .map(|j| std::mem::discriminant(&j.state));
        let changed = before != Some(std::mem::discriminant(&job.state));
        if changed {
            let name = job.src.name();
            match &job.state {
                JobState::Done(bytes) if !job.is_dir => {
                    self.log(
                        "FTP",
                        format!(
                            "done {name} ({}) → {}",
                            theme::size(*bytes),
                            self.loc_label(&job.dst)
                        ),
                        false,
                    );
                }
                JobState::Failed(err) => {
                    self.log("FTP", format!("{name} failed: {err}"), true);
                    self.glitch();
                }
                JobState::Retrying { attempt, error, .. } => self.log(
                    "FTP",
                    format!(
                        "{name}: {error}; retry {attempt}/{}",
                        larnax_core::engine::MAX_ATTEMPTS
                    ),
                    true,
                ),
                _ => {}
            }
            // A pane showing the folder something just landed in refreshes.
            if matches!(job.state, JobState::Done(_)) {
                for i in 0..2 {
                    if self.pane_shows_parent_of(i, &job.dst) {
                        self.refresh(i);
                    }
                }
            }
            // So does an open saves library, once the queue is done with it.
            if matches!(job.state, JobState::Done(_) | JobState::Failed(_)) {
                self.saves_job_finished(&job.dst);
            }
        }
        self.jobs.insert(job.id, job);
    }

    /// "x.zip  Xbins → My Xbox:/E/Apps" for the queue.
    fn route(&self, job: &Job) -> String {
        let from = match job.src.remote() {
            Some(at) => self.remote_name(at),
            None => "local".into(),
        };
        let to = match &job.dst {
            Loc::Local(p) => p
                .parent()
                .map(|d| d.display().to_string())
                .unwrap_or_default(),
            Loc::Remote(at, p) => format!("{}:{}", self.remote_name(at), pane::remote_parent(p).0),
            Loc::Image(p, _) => p.display().to_string(),
        };
        let slash = if job.is_dir { "/" } else { "" };
        format!("{}{slash}  {from} → {to}", job.src.name())
    }

    fn pane_shows_parent_of(&self, pane: usize, loc: &Loc) -> bool {
        let p = &self.panes[pane];
        if p.loading.is_some() {
            return false;
        }
        match loc {
            Loc::Local(path) => {
                path.parent().is_some() && p.local_dir().as_deref() == path.parent()
            }
            Loc::Remote(at, path) => {
                p.endpoint.remote().as_ref() == Some(at)
                    && pane::remote_parent(path).0 == p.remote_path()
            }
            Loc::Image(..) => false,
        }
    }

    // ------------------------------------------------------------ commands

    fn run(&mut self, cmd: Cmd) {
        let a = self.active;
        match cmd {
            Cmd::SwitchPane => self.active = 1 - self.active,
            Cmd::Filter => self.panes[a].focus_filter = true,
            Cmd::Log => self.settings.show_log = !self.settings.show_log,
            Cmd::Setup => {
                self.refresh_index_stats();
                self.open_dialog(Dialog::Setup);
            }
            Cmd::Search => {
                self.refresh_index_stats();
                let now = self.now();
                self.open_dialog(Dialog::Search(Search::new(now)));
            }
            Cmd::Saves => self.open_saves(),
            Cmd::Store => self.open_store(),
            Cmd::Quit => self.ctx.send_viewport_cmd(egui::ViewportCommand::Close),
            Cmd::Copy => self.copy(false),
            Cmd::MkDir => {
                if self.writable(a) {
                    self.open_dialog(Dialog::MkDir {
                        pane: a,
                        name: String::new(),
                    });
                }
            }
            Cmd::Rename => {
                if self.writable(a)
                    && let Some(name) = self.selected_name(a)
                {
                    self.open_dialog(Dialog::Rename {
                        pane: a,
                        from: name.clone(),
                        to: name,
                    });
                }
            }
            Cmd::Delete => {
                if self.writable(a) {
                    let names: Vec<String> = self.panes[a]
                        .targets()
                        .into_iter()
                        .map(|r| r.name)
                        .collect();
                    if !names.is_empty() {
                        self.open_dialog(Dialog::Delete { pane: a, names });
                    }
                }
            }
        }
    }

    fn open_dialog(&mut self, d: Dialog) {
        self.dialog = Some(d);
        self.dialog_focus = true;
    }

    /// Whether files in this pane can be changed; says why not if they can't.
    fn writable(&mut self, pane: usize) -> bool {
        let now = self.now();
        let p = &self.panes[pane];
        let why = match p.endpoint {
            Endpoint::Xbins => Some(t!("why-xbins-read-only")),
            Endpoint::Local if p.local_dir().is_none() => Some(t!("why-pick-folder")),
            Endpoint::Local | Endpoint::Ftp(_) => None,
        };
        if let Some(why) = why {
            self.log("UI", why, true);
            self.panes[pane].glitch(now);
            return false;
        }
        true
    }

    /// The folder a pane shows, as a place jobs can name.
    fn pane_loc(&self, pane: usize) -> Option<Loc> {
        let p = &self.panes[pane];
        match p.endpoint.remote() {
            Some(at) => Some(Loc::Remote(at, p.remote_path())),
            None => p.local_dir().map(Loc::Local),
        }
    }

    /// Copies the active pane's selection to the other pane. Unless
    /// `confirmed`, names the destination already shows ask first: the
    /// engine replaces files of the same name without asking.
    fn copy(&mut self, confirmed: bool) {
        let (src, dst) = (self.active, 1 - self.active);
        let now = self.now();
        let targets = self.panes[src].targets();
        if targets.is_empty() {
            return;
        }
        let problem = match (&self.panes[src].endpoint, &self.panes[dst].endpoint) {
            (_, Endpoint::Xbins) => Some(t!("why-xbins-read-only")),
            (Endpoint::Local, Endpoint::Local) => Some(t!("why-local-to-local")),
            _ if self.pane_loc(src).is_none() || self.pane_loc(dst).is_none() => {
                Some(t!("why-open-folders"))
            }
            _ => None,
        };
        if let Some(problem) = problem {
            self.log("UI", problem, true);
            self.panes[src].glitch(now);
            return;
        }
        if !confirmed {
            // On an Xbox the copy lands under its FATX name, and FATX (like
            // Windows) ignores case.
            let xbox = self.pane_xbox(dst).is_some();
            let there: std::collections::HashSet<String> = self.panes[dst]
                .rows
                .iter()
                .map(|r| r.name.to_lowercase())
                .collect();
            let names: Vec<String> = targets
                .iter()
                .filter(|r| {
                    let name = if xbox {
                        fatx::name(&r.name)
                    } else {
                        r.name.clone()
                    };
                    there.contains(&name.to_lowercase())
                })
                .map(|r| r.name.clone())
                .collect();
            if !names.is_empty() {
                self.open_dialog(Dialog::Overwrite { names });
                return;
            }
        }
        let from = self.pane_loc(src).expect("checked above");
        let to = self.pane_loc(dst).expect("checked above");
        for r in &targets {
            let item = match &from {
                Loc::Local(dir) => Loc::Local(dir.join(&r.name)),
                Loc::Remote(at, path) => Loc::Remote(at.clone(), ftp::join(path, &r.name)),
                Loc::Image(..) => from.join(&r.name),
            };
            self.engine.enqueue(item, r.is_dir, r.size, to.clone());
        }
        let n = targets.len();
        let label = self.loc_label(&to);
        self.log("UI", t!("queued-items", n = n, target = label), false);
        self.panes[src].marked.clear();
    }

    /// Runs file operations on an FTP server in the background, one after
    /// another; the result comes back as [`Msg::OpsDone`].
    fn ftp_ops(
        &mut self,
        pane: usize,
        kind: OpKind,
        ops: Vec<(String, FsOp)>,
        select: Option<String>,
    ) {
        let Some(at) = self.panes[pane].endpoint.remote() else {
            return;
        };
        let engine = self.engine.clone();
        let tx = self.tx.clone();
        let ctx = self.ctx.clone();
        self.rt.spawn(async move {
            let mut results = Vec::new();
            for (name, op) in ops {
                results.push((name, engine.op(at.clone(), op).await));
            }
            let _ = tx.send(Msg::OpsDone {
                pane,
                kind,
                results,
                select,
            });
            ctx.request_repaint();
        });
    }

    fn mkdir(&mut self, pane: usize, name: &str) {
        if self.panes[pane].endpoint.remote().is_some() {
            let path = ftp::join(&self.panes[pane].remote_path(), name);
            let ops = vec![(name.to_string(), FsOp::Mkdir(path))];
            self.ftp_ops(pane, OpKind::Mkdir, ops, Some(name.into()));
            return;
        }
        let Some(dir) = self.panes[pane].local_dir() else {
            return;
        };
        match std::fs::create_dir(dir.join(name)) {
            Ok(()) => {
                self.log("FS", format!("made {}", dir.join(name).display()), false);
                self.load_local(pane, self.panes[pane].local_path.clone(), Some(name.into()));
            }
            Err(e) => self.log("FS", format!("mkdir {name}: {e}"), true),
        }
    }

    fn rename(&mut self, pane: usize, from: &str, to: &str) {
        if self.panes[pane].endpoint.remote().is_some() {
            let base = self.panes[pane].remote_path();
            let op = FsOp::Rename {
                from: ftp::join(&base, from),
                to: ftp::join(&base, to),
            };
            let ops = vec![(format!("{from} → {to}"), op)];
            self.ftp_ops(pane, OpKind::Rename, ops, Some(to.into()));
            return;
        }
        let Some(dir) = self.panes[pane].local_dir() else {
            return;
        };
        match std::fs::rename(dir.join(from), dir.join(to)) {
            Ok(()) => {
                self.log("FS", format!("renamed {from} → {to}"), false);
                self.load_local(pane, self.panes[pane].local_path.clone(), Some(to.into()));
            }
            Err(e) => self.log("FS", format!("rename {from}: {e}"), true),
        }
    }

    fn delete(&mut self, pane: usize, names: &[String]) {
        if self.panes[pane].endpoint.remote().is_some() {
            let base = self.panes[pane].remote_path();
            let ops = names
                .iter()
                .map(|n| {
                    let is_dir = self.panes[pane]
                        .rows
                        .iter()
                        .any(|r| &r.name == n && r.is_dir);
                    let op = FsOp::Delete {
                        path: ftp::join(&base, n),
                        is_dir,
                    };
                    (n.clone(), op)
                })
                .collect();
            self.panes[pane].marked.clear();
            self.ftp_ops(pane, OpKind::Delete, ops, None);
            return;
        }
        let Some(dir) = self.panes[pane].local_dir() else {
            return;
        };
        let now = self.now();
        let effects = self.motion().effects;
        for name in names {
            let path = dir.join(name);
            let result = if path.is_dir() {
                std::fs::remove_dir_all(&path)
            } else {
                std::fs::remove_file(&path)
            };
            match result {
                Ok(()) => {
                    self.log("FS", format!("deleted {}", path.display()), false);
                    if effects {
                        self.panes[pane].start_fall(name.clone(), now);
                    }
                }
                Err(e) => self.log("FS", format!("delete {name}: {e}"), true),
            }
        }
        self.panes[pane].marked.clear();
        if !effects {
            self.refresh(pane);
        }
    }

    // ------------------------------------------------------------ servers

    /// Looks for FTP servers on the local network for the server form.
    fn start_scan(&mut self) {
        let tx = self.tx.clone();
        let ctx = self.ctx.clone();
        self.rt.spawn(async move {
            let _ = tx.send(Msg::Scanned(lan::scan(21).await));
            ctx.request_repaint();
        });
    }

    /// Saves the form; returns an error to show if it isn't valid.
    fn save_server(&mut self, form: &ServerForm, pane: Option<usize>) -> Result<(), String> {
        let host = form.host.trim();
        if host.is_empty() {
            return Err(t!("server-error-address"));
        }
        let port: u16 = form
            .port
            .trim()
            .parse()
            .map_err(|_| t!("server-error-port"))?;
        let name = if form.name.trim().is_empty() {
            host.to_string()
        } else {
            form.name.trim().to_string()
        };
        let server = FtpServer {
            id: form.id.clone().unwrap_or_else(servers::new_id),
            name,
            host: host.to_string(),
            port,
            user: form.user.trim().to_string(),
            password: form.password.clone(),
            fatx: form.fatx,
        };
        if self.offline {
            // Offline runs leave the keychain alone.
        } else if let Err(e) = servers::store_password(&server.id, &server.password) {
            // Still usable this session; it just won't be remembered.
            self.log("UI", t!("password-not-saved", error = e.to_string()), true);
        }
        let id = server.id.clone();
        match self.servers.iter_mut().find(|s| s.id == id) {
            Some(s) => *s = server,
            None => self.servers.push(server),
        }
        self.servers_changed();
        if let Some(pane) = pane {
            self.show_endpoint(pane, Endpoint::Ftp(id));
        }
        Ok(())
    }

    fn delete_server(&mut self, id: &str) {
        self.servers.retain(|s| s.id != id);
        if !self.offline {
            servers::forget_password(id);
        }
        self.servers_changed();
        for i in 0..2 {
            if self.panes[i].endpoint == Endpoint::Ftp(id.to_string()) {
                self.show_endpoint(i, Endpoint::Local);
            }
            self.panes[i].ftp_paths.remove(id);
        }
    }

    fn servers_changed(&mut self) {
        if !self.offline {
            servers::save(&self.servers);
        }
        self.engine.set_servers(self.servers.clone());
    }

    // ------------------------------------------------------------ input

    fn keys(&mut self) {
        if self.dialog.is_some() {
            return;
        }
        if let Some(o) = &self.overlay {
            let failed = o.failed;
            let (skip, retry) = self.ctx.input_mut(|i| {
                (
                    i.consume_key(Modifiers::NONE, Key::Escape),
                    failed && i.consume_key(Modifiers::NONE, Key::R),
                )
            });
            if skip {
                self.overlay = None;
                self.sound.stop();
            } else if retry {
                if let Some(o) = &mut self.overlay {
                    o.failed = false;
                }
                self.overlay_line(t!("connect-retrying").to_uppercase(), false);
                if self.settings.sound {
                    self.sound.dial_in();
                }
                for i in 0..2 {
                    if self.panes[i].endpoint == Endpoint::Xbins {
                        let path = self.panes[i].xbins_path.clone();
                        self.list_remote(i, Remote::Xbins, path, true);
                    }
                }
            }
            return;
        }

        let typing = self.ctx.egui_wants_keyboard_input();
        let mut cmds = Vec::new();
        let mut nav: Vec<Key> = Vec::new();
        let mut goto = false;
        self.ctx.input_mut(|i| {
            for (key, cmd) in [
                (Key::F2, Cmd::Rename),
                (Key::F5, Cmd::Copy),
                (Key::F7, Cmd::MkDir),
                (Key::F8, Cmd::Delete),
                (Key::F9, Cmd::Setup),
                (Key::F10, Cmd::Quit),
            ] {
                if i.consume_key(Modifiers::NONE, key) {
                    cmds.push(cmd);
                }
            }
            if i.consume_key(Modifiers::ALT, Key::F7) {
                cmds.push(Cmd::Search);
            }
            if i.consume_key(Modifiers::COMMAND, Key::S) {
                cmds.push(Cmd::Saves);
            }
            if i.consume_key(Modifiers::COMMAND, Key::B) {
                cmds.push(Cmd::Store);
            }
            if i.consume_key(Modifiers::COMMAND, Key::F) {
                cmds.push(Cmd::Filter);
            }
            if i.consume_key(Modifiers::COMMAND, Key::L) {
                cmds.push(Cmd::Log);
            }
            goto = i.consume_key(Modifiers::COMMAND, Key::G);
            if i.consume_key(Modifiers::COMMAND, Key::R) {
                nav.push(Key::F5); // refresh, handled below
            }
            if i.consume_key(Modifiers::NONE, Key::Escape) {
                nav.push(Key::Escape);
            }
            let keys = [
                Key::ArrowUp,
                Key::ArrowDown,
                Key::PageUp,
                Key::PageDown,
                Key::Home,
                Key::End,
                Key::Enter,
                Key::Backspace,
                Key::Space,
                Key::Insert,
            ];
            if typing {
                // In the filter box, arrows and Enter still drive the list.
                for k in [Key::ArrowUp, Key::ArrowDown, Key::Enter] {
                    if i.consume_key(Modifiers::NONE, k) {
                        nav.push(k);
                    }
                }
            } else {
                for k in keys {
                    if i.consume_key(Modifiers::NONE, k) {
                        nav.push(k);
                    }
                }
                // Del works like F8, but not while typing in a text box,
                // where it deletes a character.
                if i.consume_key(Modifiers::NONE, Key::Delete) {
                    cmds.push(Cmd::Delete);
                }
            }
        });
        if std::mem::take(&mut self.tab) {
            // Tab leaves the filter box too, and goes to the other pane.
            self.ctx.memory_mut(|m| {
                if let Some(id) = m.focused() {
                    m.surrender_focus(id);
                }
            });
            cmds.push(Cmd::SwitchPane);
        }
        for cmd in cmds {
            self.run(cmd);
        }
        if goto {
            self.open_goto(self.active);
        }
        let a = self.active;
        for k in nav {
            match k {
                Key::F5 => self.refresh(a),
                Key::ArrowUp => self.panes[a].move_selection(-1),
                Key::ArrowDown => self.panes[a].move_selection(1),
                Key::PageUp => {
                    let n = self.panes[a].page_rows();
                    self.panes[a].move_selection(-n)
                }
                Key::PageDown => {
                    let n = self.panes[a].page_rows();
                    self.panes[a].move_selection(n)
                }
                Key::Home => self.panes[a].move_selection(isize::MIN / 2),
                Key::End => self.panes[a].move_selection(isize::MAX / 2),
                Key::Enter => {
                    if let Some(item) = self.panes[a].selected_item() {
                        self.open(a, item);
                    }
                }
                Key::Backspace => {
                    if !self.panes[a].at_root() {
                        self.open(a, Item::Up);
                    }
                }
                Key::Space | Key::Insert => self.panes[a].toggle_mark(),
                Key::Escape => {
                    let p = &mut self.panes[a];
                    if !p.filter.is_empty() {
                        p.filter.clear();
                    } else {
                        p.marked.clear();
                    }
                    self.ctx.memory_mut(|m| {
                        if let Some(id) = m.focused() {
                            m.surrender_focus(id);
                        }
                    });
                }
                _ => {}
            }
        }
    }

    // ------------------------------------------------------------ drawing

    fn header(&mut self, ui: &mut egui::Ui, motion: &MotionPolicy, dt: f32, now: f64) {
        let rect = ui.max_rect();
        let painter = ui.painter().clone();
        painter.rect_filled(rect, 0.0, theme::p().bg);
        let rate: f64 = self
            .jobs
            .values()
            .filter_map(|j| match j.state {
                JobState::Active { rate, .. } => Some(rate),
                _ => None,
            })
            .sum();
        if motion.rain {
            if motion.animate {
                // The rain quickens with the download speed.
                let speed = 1.0 + (rate / 4_000_000.0).min(3.0) as f32;
                self.header_rain.step(rect, dt, speed);
            }
            self.header_rain
                .paint(&painter, rect, 0.6 * motion.strength);
        }
        let glitching = now < self.header_glitch_until;
        let jitter = if glitching && motion.effects {
            vec2(fastrand::f32() * 6.0 - 3.0, 0.0)
        } else {
            vec2(0.0, 0.0)
        };

        // Title box.
        let title_font = theme::bold(22.0);
        let title = "L A R N A X";
        let left = Pos2::new(rect.left() + 20.0, rect.center().y) + jitter;
        let title_w = painter
            .layout_no_wrap(title.into(), title_font.clone(), theme::p().bright)
            .size()
            .x;
        let sub = format!("v{VERSION} // TEAM MADMEN");
        let sub_w = painter
            .layout_no_wrap(sub.clone(), theme::font(13.0), theme::p().dim)
            .size()
            .x;
        let tbox = Rect::from_min_size(
            Pos2::new(left.x, left.y - 18.0),
            vec2(title_w + sub_w + 44.0, 36.0),
        );
        painter.rect_filled(tbox, 0.0, theme::p().bg.gamma_multiply(0.85));
        painter.rect_stroke(
            tbox,
            0.0,
            Stroke::new(1.0, theme::p().line),
            StrokeKind::Inside,
        );
        let glow = theme::p().green.gamma_multiply(0.25);
        // A soft glow round the title on a dark screen; none on a light one.
        let glow_dirs: &[egui::Vec2] = if theme::p().glow {
            &[
                vec2(-1.0, 0.0),
                vec2(1.0, 0.0),
                vec2(0.0, -1.0),
                vec2(0.0, 1.0),
            ]
        } else {
            &[]
        };
        for &d in glow_dirs {
            painter.text(
                Pos2::new(tbox.left() + 14.0, tbox.center().y) + d,
                Align2::LEFT_CENTER,
                title,
                title_font.clone(),
                glow,
            );
        }
        painter.text(
            Pos2::new(tbox.left() + 14.0, tbox.center().y),
            Align2::LEFT_CENTER,
            title,
            title_font,
            if glitching {
                theme::p().amber
            } else {
                theme::p().bright
            },
        );
        painter.text(
            Pos2::new(tbox.left() + 30.0 + title_w, tbox.center().y + 2.0),
            Align2::LEFT_CENTER,
            sub,
            theme::font(13.0),
            theme::p().dim,
        );

        // Status box.
        let (dot, state, color) = self.xbins_state(now);
        let active = self
            .jobs
            .values()
            .filter(|j| {
                matches!(
                    j.state,
                    JobState::Active { .. }
                        | JobState::Verifying { .. }
                        | JobState::Extracting { .. }
                )
            })
            .count();
        let open = self
            .jobs
            .values()
            .filter(|j| !j.state.is_finished() && !matches!(j.state, JobState::Failed(_)))
            .count();
        let parts = [
            (format!("{dot} {state}"), color),
            (format!("▼ {}", theme::rate(rate)), theme::p().mid),
            (
                format!(
                    "Q {active}/{open}{}",
                    if self.paused {
                        format!(" {}", t!("status-paused"))
                    } else {
                        String::new()
                    }
                ),
                if self.paused {
                    theme::p().amber
                } else {
                    theme::p().mid
                },
            ),
        ];
        let mut parts = parts.to_vec();
        if self.index_loaded {
            let n = (self.index_stats.folders + self.index_stats.files) as u64;
            let crawling = now - self.crawled_at < 5.0;
            let (text, color) = if crawling {
                let dot = if (now * 2.0) as i64 % 2 == 0 {
                    "●"
                } else {
                    "○"
                };
                (
                    format!("IDX {} {dot}", search::compact(n)),
                    theme::p().green,
                )
            } else {
                (format!("IDX {}", search::compact(n)), theme::p().mid)
            };
            parts.push((text, color));
        }
        let font = theme::font(13.0);
        let widths: Vec<f32> = parts
            .iter()
            .map(|(t, c)| painter.layout_no_wrap(t.clone(), font.clone(), *c).size().x)
            .collect();
        let total: f32 = widths.iter().sum::<f32>() + 20.0 * (parts.len() - 1) as f32 + 28.0;
        // A newer Larnax: a badge left of the status box (or in its place
        // when the window is too narrow for both).
        let badge = self
            .update
            .as_ref()
            .filter(|r| updates::badge_shows(Some(r), self.settings.skipped_update.as_deref()))
            .map(|r| updates::Badge::new(&painter, &r.version));
        let right = rect.right() - 20.0;
        let (show_status, badge_left) = updates::header_slots(
            tbox.right(),
            right,
            total,
            badge.as_ref().map(|b| b.width()),
        );
        let sbox = Rect::from_min_size(
            Pos2::new(right - total, rect.center().y - 15.0),
            vec2(total, 30.0),
        );
        if let (Some(b), Some(left)) = (&badge, badge_left) {
            let r = Rect::from_min_size(
                Pos2::new(left, rect.center().y - updates::BADGE_H / 2.0),
                vec2(b.width(), updates::BADGE_H),
            );
            let resp = ui
                .interact(r, Id::unique("update-badge"), Sense::click())
                .on_hover_cursor(egui::CursorIcon::PointingHand)
                .on_hover_text(t!("update-badge-tip"));
            b.paint(&painter, r, resp.hovered());
            if resp.clicked()
                && self.dialog.is_none()
                && let Some(release) = self.update.clone()
            {
                self.open_dialog(Dialog::Update(UpdateDialog::new(release)));
            }
        }
        if show_status {
            painter.rect_filled(sbox, 0.0, theme::p().bg.gamma_multiply(0.85));
            painter.rect_stroke(
                sbox,
                0.0,
                Stroke::new(1.0, theme::p().line),
                StrokeKind::Inside,
            );
            let mut x = sbox.left() + 14.0;
            for ((t, c), w) in parts.iter().zip(widths) {
                painter.text(
                    Pos2::new(x, sbox.center().y),
                    Align2::LEFT_CENTER,
                    t,
                    font.clone(),
                    *c,
                );
                x += w + 20.0;
            }
        }
        painter.hline(
            rect.x_range(),
            rect.bottom() - 0.5,
            Stroke::new(1.0, theme::p().xbox),
        );
    }

    fn xbins_state(&self, now: f64) -> (&'static str, String, Color32) {
        if self
            .lanes
            .iter()
            .any(|(at, l)| *at == Remote::Xbins && matches!(l, LaneStatus::Online { .. }))
        {
            ("●", t!("status-online"), theme::p().green)
        } else if self
            .lanes
            .iter()
            .any(|(at, l)| *at == Remote::Xbins && *l == LaneStatus::Connecting)
        {
            let dot = if (now * 2.0) as i64 % 2 == 0 {
                "●"
            } else {
                "○"
            };
            (dot, t!("status-connecting"), theme::p().bright)
        } else if self
            .lanes
            .iter()
            .any(|(at, l)| *at == Remote::Xbins && matches!(l, LaneStatus::Error(_)))
        {
            ("●", t!("status-error"), theme::p().amber)
        } else {
            ("○", t!("status-off"), theme::p().dim)
        }
    }

    fn panes_ui(&mut self, ui: &mut egui::Ui, motion: &MotionPolicy, dt: f32, now: f64) {
        let area = ui.max_rect();
        let gap = 12.0;
        let w = ((area.width() - gap) / 2.0).max(100.0);
        let mut actions: [Vec<PaneAction>; 2] = [Vec::new(), Vec::new()];
        let menu = self.menu();
        for i in 0..2 {
            self.panes[i].fatx_target = self.pane_xbox(1 - i);
            self.panes[i].free_space = self.pane_free(i);
        }
        for i in 0..2 {
            let rect = Rect::from_min_size(
                Pos2::new(area.left() + i as f32 * (w + gap), area.top()),
                vec2(w, area.height()),
            );
            let active = self.active == i;
            self.panes[i].show(ui, i, rect, active, &menu, motion, now, dt, &mut actions[i]);
        }
        for (i, list) in actions.into_iter().enumerate() {
            for a in list {
                match a {
                    PaneAction::Focus => self.active = i,
                    PaneAction::Open(item) => {
                        self.active = i;
                        self.open(i, item);
                    }
                    PaneAction::SetEndpoint(e) => self.show_endpoint(i, e),
                    PaneAction::AddServer => self.open_dialog(Dialog::Servers {
                        form: Some(ServerForm::new()),
                        pane: Some(i),
                    }),
                    PaneAction::ManageServers => self.open_dialog(Dialog::Servers {
                        form: None,
                        pane: None,
                    }),
                    PaneAction::PickFolder => {
                        let start = self.panes[i].local_dir();
                        let mut dialog = rfd::FileDialog::new();
                        if let Some(d) = start {
                            dialog = dialog.set_directory(d);
                        }
                        if let Some(dir) = dialog.pick_folder() {
                            self.load_local(i, Some(dir), None);
                        }
                    }
                }
            }
        }
        // Names that finished falling away leave the listing.
        for i in 0..2 {
            if self.panes[i].finish_falls(now) {
                self.refresh(i);
            }
        }
    }

    fn queue_ui(&mut self, ui: &mut egui::Ui) {
        let counts = QueueCounts::of(self.jobs.values());
        ui.horizontal(|ui| {
            ui.label(
                RichText::new(t!("queue-title"))
                    .font(theme::bold(13.0))
                    .color(theme::p().green),
            );
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let log_label = if self.settings.show_log {
                    format!("{} ▾", t!("queue-log"))
                } else {
                    format!("{} ▸", t!("queue-log"))
                };
                if ui.button(log_label).clicked() {
                    self.settings.show_log = !self.settings.show_log;
                }
                if ui
                    .add_enabled(counts.done > 0, egui::Button::new(t!("queue-clear-done")))
                    .clicked()
                {
                    self.engine.clear_finished();
                }
                if ui
                    .add_enabled(
                        counts.failed > 0,
                        egui::Button::new(t!("queue-retry-failed")),
                    )
                    .clicked()
                {
                    self.engine.retry_failed();
                }
                let pause = if self.paused {
                    t!("queue-resume-all")
                } else {
                    t!("queue-pause-all")
                };
                if ui.button(pause).clicked() {
                    self.engine.set_paused(!self.paused);
                }
                // The counts take what the buttons leave, cut short with "…".
                ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                    ui.add(
                        egui::Label::new(RichText::new(counts.summary()).color(theme::p().dim))
                            .truncate(),
                    );
                });
            });
        });
        let sep = ui.cursor().top();
        ui.painter().hline(
            ui.max_rect().x_range(),
            sep,
            Stroke::new(1.0, theme::p().line),
        );
        ui.add_space(4.0);

        let log_h = if self.settings.show_log {
            (ui.available_height() * 0.45).max(90.0)
        } else {
            0.0
        };
        let list_h = (ui.available_height() - log_h).max(QUEUE_ROW_H);
        let jobs: Vec<JobId> = self.jobs.keys().copied().collect();
        let mut cancel = None;
        ui.allocate_ui(vec2(ui.available_width(), list_h), |ui| {
            if jobs.is_empty() {
                ui.label(RichText::new(format!("  {}", t!("queue-empty"))).color(theme::p().dim));
                return;
            }
            ui.spacing_mut().item_spacing.y = 0.0;
            ScrollArea::vertical()
                .id_salt("queue")
                .auto_shrink([false, false])
                .show_rows(ui, QUEUE_ROW_H, jobs.len(), |ui, range| {
                    for id in &jobs[range] {
                        if let Some(job) = self.jobs.get(id)
                            && queue_row(ui, job, &self.route(job), renamed(job).as_deref())
                        {
                            cancel = Some(*id);
                        }
                    }
                });
        });
        if let Some(id) = cancel {
            self.engine.cancel(id);
        }

        if self.settings.show_log {
            let top = ui.cursor().top();
            ui.painter().hline(
                ui.max_rect().x_range(),
                top,
                Stroke::new(1.0, theme::p().line),
            );
            let rect = Rect::from_min_max(Pos2::new(ui.max_rect().left(), top), ui.max_rect().max);
            ui.painter().rect_filled(rect, 0.0, theme::p().bg);
            ui.add_space(4.0);
            ui.spacing_mut().item_spacing.y = 0.0;
            ScrollArea::vertical()
                .id_salt("log")
                .auto_shrink([false, false])
                .stick_to_bottom(true)
                .show_rows(ui, 18.0, self.log.len() + 1, |ui, range| {
                    let font = theme::font(12.0);
                    for i in range {
                        let (rect, resp) = ui
                            .allocate_exact_size(vec2(ui.available_width(), 18.0), Sense::hover());
                        let painter = ui.painter().with_clip_rect(rect.intersect(ui.clip_rect()));
                        let y = rect.center().y;
                        let Some(l) = self.log.get(i) else {
                            painter.text(
                                Pos2::new(rect.left(), y),
                                Align2::LEFT_CENTER,
                                "_█",
                                font.clone(),
                                theme::p().green,
                            );
                            continue;
                        };
                        painter.text(
                            Pos2::new(rect.left(), y),
                            Align2::LEFT_CENTER,
                            &l.time,
                            font.clone(),
                            theme::p().dim,
                        );
                        painter.text(
                            Pos2::new(rect.left() + 76.0, y),
                            Align2::LEFT_CENTER,
                            l.src,
                            font.clone(),
                            theme::p().green,
                        );
                        painter.text(
                            Pos2::new(rect.left() + 116.0, y),
                            Align2::LEFT_CENTER,
                            &l.msg,
                            font.clone(),
                            if l.warn {
                                theme::p().amber
                            } else {
                                theme::p().mid
                            },
                        );
                        resp.on_hover_text(&l.msg);
                    }
                });
        }
    }

    fn keybar(&mut self, ui: &mut egui::Ui) {
        let rect = ui.max_rect();
        let painter = ui.painter().clone();
        // Each cell's natural width: the key, a gap, the label, a margin.
        let cells: Vec<(f32, f32, String)> = KEYS
            .iter()
            .map(|(k, cmd)| {
                let label = cmd.label();
                let kw = painter
                    .layout_no_wrap(k.to_string(), theme::bold(13.0), theme::p().bg)
                    .size()
                    .x
                    + 16.0;
                let lw = painter
                    .layout_no_wrap(label.clone(), theme::font(13.0), theme::p().bright)
                    .size()
                    .x;
                (kw, kw + 10.0 + lw + 12.0, label)
            })
            .collect();
        let widths = key_widths(&cells.iter().map(|c| c.1).collect::<Vec<_>>(), rect.width());
        let mut clicked = None;
        let mut x = rect.left();
        for (i, ((k, cmd), (kw, _, label))) in KEYS.iter().zip(cells).enumerate() {
            let cell =
                Rect::from_min_size(Pos2::new(x, rect.top()), vec2(widths[i], rect.height()));
            x += widths[i];
            let resp = ui.interact(cell, Id::unique(("key", i)), Sense::click());
            let key_rect = Rect::from_min_size(cell.min, vec2(kw, cell.height()));
            painter.rect_filled(
                key_rect,
                0.0,
                if resp.hovered() {
                    theme::p().green
                } else {
                    theme::p().xbox
                },
            );
            painter.text(
                key_rect.center(),
                Align2::CENTER_CENTER,
                k,
                theme::bold(13.0),
                theme::p().bg,
            );
            // A label that still doesn't fit ends in "…" rather than mid-letter.
            let room = (cell.right() - key_rect.right() - 14.0).max(0.0);
            let mut job = egui::text::LayoutJob::single_section(
                label,
                egui::TextFormat::simple(theme::font(13.0), theme::p().bright),
            );
            job.wrap = egui::text::TextWrapping::truncate_at_width(room);
            let galley = painter.layout_job(job);
            painter.with_clip_rect(cell).galley(
                Pos2::new(
                    key_rect.right() + 10.0,
                    cell.center().y - galley.size().y / 2.0,
                ),
                galley,
                theme::p().bright,
            );
            if resp.clicked() {
                clicked = Some(*cmd);
            }
        }
        if let Some(cmd) = clicked {
            self.run(cmd);
        }
    }

    fn overlay_ui(&mut self, ctx: &egui::Context, motion: &MotionPolicy, dt: f32, now: f64) {
        let Some(o) = &mut self.overlay else { return };
        let reveal = match o.reveal_start {
            Some(start) if !motion.animate && now >= start => 1.0,
            Some(start) => (((now - start) / REVEAL_SECS) as f32).clamp(0.0, 1.0),
            None => 0.0,
        };
        if reveal >= 1.0 {
            self.overlay = None;
            return;
        }
        let screen = ctx.content_rect();
        let mut skip = false;
        egui::Area::new(Id::unique("connect-overlay"))
            .order(Order::Foreground)
            .fixed_pos(screen.min)
            .show(ctx, |ui| {
                let resp = ui.allocate_rect(screen, Sense::click());
                skip = resp.clicked();
                if motion.rain && motion.animate {
                    o.rain.step(screen, dt, 1.3);
                }
                // The scene splits down the middle and slides apart.
                let ease = reveal * reveal * (3.0 - 2.0 * reveal);
                let shift = screen.width() * 0.5 * ease;
                let mid = screen.center().x;
                let halves = [
                    (
                        Rect::from_min_max(screen.min, Pos2::new(mid, screen.bottom())),
                        -shift,
                    ),
                    (
                        Rect::from_min_max(Pos2::new(mid, screen.top()), screen.max),
                        shift,
                    ),
                ];
                for (clip, dx) in halves {
                    let painter = ui.painter().with_clip_rect(clip.translate(vec2(dx, 0.0)));
                    paint_overlay(&painter, screen.translate(vec2(dx, 0.0)), o, motion, now);
                }
            });
        if skip {
            self.overlay = None;
            self.sound.stop();
        }
    }

    fn dialog_ui(&mut self, ctx: &egui::Context) {
        let Some(mut dialog) = self.dialog.take() else {
            return;
        };
        let focus = std::mem::take(&mut self.dialog_focus);
        let mut done = false;
        let mut apply = false;
        let mut server_action = None;
        // On an Xbox, new names must fit FATX; the dialog says why not.
        let xbox = match &dialog {
            Dialog::MkDir { pane, .. } | Dialog::Rename { pane, .. } => self.pane_xbox(*pane),
            _ => None,
        };
        // Deleting on an Xbox system drive (C, X, Y, Z) gets an extra warning.
        let system_delete = match &dialog {
            Dialog::Delete { pane, .. } => {
                self.pane_xbox(*pane).is_some()
                    && xbox_system_path(&self.panes[*pane].remote_path())
            }
            _ => false,
        };
        let fatx_note = |ui: &mut egui::Ui, name: &str| {
            if xbox.is_some()
                && let Some(why) = fatx::problem(name.trim())
            {
                ui.label(RichText::new(format!("⚠ {why}")).color(theme::p().amber));
            }
        };
        let cancel_text = t!("dialog-cancel");
        let index_view = self.index_view();
        let now = self.now();
        let mut search_action = None;
        let mut go_action = None;
        let go_state = match &dialog {
            Dialog::GoTo(g) => self.folders.get(&g.server).cloned(),
            _ => None,
        };
        let go_name = match &dialog {
            Dialog::GoTo(g) => self.remote_name(&Remote::Ftp(g.server.clone())),
            _ => String::new(),
        };
        let mut saves_action = None;
        // Esc and clicks outside belong to a confirm dialog over the popup.
        let saves_confirming = matches!(&dialog, Dialog::Saves(s) if s.confirm.is_some());
        // Nor can an update that's downloading or restarting be closed.
        let update_busy = matches!(&dialog, Dialog::Update(u) if u.stage.busy());
        // The store's data is lent to the popup while it draws; Esc doesn't
        // close it while an install is under way or REPLACE? is showing.
        let is_store = matches!(dialog, Dialog::Store(_));
        let store_target = if is_store { self.store_target() } else { None };
        let store_data = if is_store {
            std::mem::take(&mut self.store)
        } else {
            StoreData::default()
        };
        let store_busy = is_store
            && (store_data.work.busy() || matches!(&dialog, Dialog::Store(s) if s.confirm.is_some()));
        let mut store_action = None;
        let mut update_action = None;
        let mut check_now = false;
        let frame = Frame::NONE
            .fill(theme::p().panel)
            .stroke(Stroke::new(1.0, theme::p().green))
            .inner_margin(Margin::same(18));
        let resp = egui::Modal::new(Id::unique("dialog"))
            .frame(frame)
            .backdrop_color(Color32::from_black_alpha(170))
            .show(ctx, |ui| {
                ui.set_width(if matches!(dialog, Dialog::Search(_)) {
                    (ctx.content_rect().width() - 120.0).clamp(420.0, 900.0)
                } else if matches!(dialog, Dialog::Saves(_) | Dialog::Store(_)) {
                    (ctx.content_rect().width() - 80.0).max(560.0)
                } else if matches!(dialog, Dialog::GoTo(_) | Dialog::Update(_)) {
                    520.0
                } else {
                    420.0
                });
                match &mut dialog {
                    Dialog::GoTo(g) => {
                        go_action = g.ui(ui, &go_name, go_state.as_ref());
                    }
                    Dialog::Saves(s) => {
                        saves_action = s.ui(ui);
                    }
                    Dialog::Store(s) => {
                        store_action = s.ui(ui, &store_data, store_target.as_ref(), focus);
                    }
                    Dialog::Update(u) => {
                        update_action = u.ui(ui, VERSION, core_update::can_install());
                    }
                    Dialog::Search(s) => {
                        search_action = s.ui(ui, focus, &index_view, now);
                    }
                    Dialog::MkDir { name, .. } => {
                        title(ui, &t!("dialog-mkdir"));
                        let r =
                            ui.add(egui::TextEdit::singleline(name).desired_width(f32::INFINITY));
                        if focus {
                            r.request_focus();
                        }
                        apply |= r.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
                        fatx_note(ui, name);
                        let (ok, cancel) = buttons(ui, &t!("dialog-make"), &cancel_text);
                        apply |= ok;
                        done |= cancel;
                    }
                    Dialog::Rename { from, to, .. } => {
                        title(ui, &t!("dialog-rename"));
                        ui.label(RichText::new(from.as_str()).color(theme::p().dim));
                        let r = ui.add(egui::TextEdit::singleline(to).desired_width(f32::INFINITY));
                        if focus {
                            r.request_focus();
                        }
                        apply |= r.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
                        fatx_note(ui, to);
                        let (ok, cancel) = buttons(ui, &t!("dialog-rename"), &cancel_text);
                        apply |= ok;
                        done |= cancel;
                    }
                    Dialog::Delete { names, .. } => {
                        title(ui, &t!("dialog-delete"));
                        let what = if names.len() == 1 {
                            names[0].clone()
                        } else {
                            t!("dialog-delete-items", n = names.len())
                        };
                        ui.label(
                            RichText::new(t!("dialog-delete-confirm", what = what))
                                .color(theme::p().amber),
                        );
                        if system_delete {
                            ui.label(
                                RichText::new(format!("⚠ {}", t!("dialog-delete-system")))
                                    .color(theme::p().amber),
                            );
                        }
                        apply |= ui.input(|i| i.key_pressed(Key::Enter));
                        let (ok, cancel) = buttons(ui, &t!("dialog-delete"), &cancel_text);
                        apply |= ok;
                        done |= cancel;
                    }
                    Dialog::Overwrite { names } => {
                        title(ui, &t!("dialog-overwrite"));
                        let what = if names.len() == 1 {
                            names[0].clone()
                        } else {
                            t!("dialog-delete-items", n = names.len())
                        };
                        ui.label(
                            RichText::new(t!("dialog-overwrite-confirm", what = what))
                                .color(theme::p().amber),
                        );
                        apply |= ui.input(|i| i.key_pressed(Key::Enter));
                        let (ok, cancel) = buttons(ui, &t!("dialog-overwrite"), &cancel_text);
                        apply |= ok;
                        done |= cancel;
                    }
                    Dialog::Setup => {
                        title(ui, &t!("setup-title"));
                        ui.label(RichText::new(t!("setup-language")).color(theme::p().dim));
                        let current = match &self.settings.language {
                            None => t!("setup-language-system"),
                            Some(code) => crate::i18n::LANGUAGES
                                .iter()
                                .find(|(c, _)| c == code)
                                .map(|(_, name)| name.to_string())
                                .unwrap_or_else(|| code.clone()),
                        };
                        let mut chosen = None;
                        egui::ComboBox::from_id_salt("language")
                            .selected_text(current)
                            .width(220.0)
                            .show_ui(ui, |ui| {
                                if ui
                                    .selectable_label(
                                        self.settings.language.is_none(),
                                        t!("setup-language-system"),
                                    )
                                    .clicked()
                                {
                                    chosen = Some(None);
                                }
                                for (code, name) in crate::i18n::LANGUAGES {
                                    let on = self.settings.language.as_deref() == Some(code);
                                    if ui.selectable_label(on, *name).clicked() {
                                        chosen = Some(Some(code.to_string()));
                                    }
                                }
                            });
                        if let Some(language) = chosen {
                            crate::i18n::apply(language.as_deref());
                            self.settings.language = language;
                        }
                        ui.label(
                            RichText::new(t!("setup-language-note"))
                                .color(theme::p().dim)
                                .font(theme::font(12.0)),
                        );
                        ui.add_space(8.0);
                        ui.label(RichText::new(t!("setup-theme")).color(theme::p().dim));
                        ui.horizontal(|ui| {
                            for t in theme::Theme::ALL {
                                if ui
                                    .selectable_label(self.settings.theme == t, t.label())
                                    .clicked()
                                {
                                    // Applied by the frame loop, which follows
                                    // the system for SYSTEM.
                                    self.settings.theme = t;
                                    if t.is_light() {
                                        self.settings.light_theme = t;
                                    }
                                }
                            }
                        });
                        ui.add_space(8.0);
                        ui.label(RichText::new(t!("setup-motion")).color(theme::p().dim));
                        ui.horizontal(|ui| {
                            for m in Motion::ALL {
                                ui.selectable_value(&mut self.settings.motion, m, m.label());
                            }
                        });
                        if self.system_reduce {
                            ui.label(
                                RichText::new(t!("setup-reduce-motion"))
                                    .color(theme::p().dim)
                                    .font(theme::font(12.0)),
                            );
                        }
                        ui.add_space(8.0);
                        ui.horizontal(|ui| {
                            ui.checkbox(&mut self.settings.sound, t!("setup-sound"));
                            if ui.small_button(t!("setup-test")).clicked() {
                                self.sound.dial_in();
                            }
                        });
                        ui.add_space(8.0);
                        ui.label(RichText::new(t!("setup-archives")).color(theme::p().dim));
                        let before = (self.settings.extract, self.settings.delete_archives);
                        ui.checkbox(&mut self.settings.extract, t!("setup-extract"));
                        ui.add_enabled(
                            self.settings.extract,
                            egui::Checkbox::new(
                                &mut self.settings.delete_archives,
                                t!("setup-delete-archives"),
                            ),
                        );
                        if before != (self.settings.extract, self.settings.delete_archives) {
                            self.engine
                                .set_extract(self.settings.extract, self.settings.delete_archives);
                        }
                        ui.add_space(8.0);
                        ui.label(RichText::new(t!("setup-checksums")).color(theme::p().dim));
                        if ui
                            .checkbox(&mut self.settings.verify, t!("setup-verify"))
                            .changed()
                        {
                            self.engine.set_verify(self.settings.verify);
                        }
                        let rar = match &self.rar_tool {
                            Some(tool) => t!("setup-rar-tool", tool = tool.display().to_string()),
                            None => t!("setup-rar-missing"),
                        };
                        ui.label(
                            RichText::new(rar)
                                .color(theme::p().dim)
                                .font(theme::font(12.0)),
                        );
                        ui.add_space(8.0);
                        ui.label(RichText::new(t!("setup-index")).color(theme::p().dim));
                        ui.add_enabled_ui(!self.offline, |ui| {
                            if ui
                                .checkbox(&mut self.settings.index, t!("setup-index-crawl"))
                                .changed()
                            {
                                self.crawl_on.send_replace(self.settings.index);
                            }
                        });
                        let s = self.index_stats;
                        ui.horizontal(|ui| {
                            ui.label(
                                RichText::new(t!(
                                    "search-stats",
                                    folders = search::group(s.folders as u64),
                                    files = search::group(s.files as u64),
                                    size = theme::size(s.bytes)
                                ))
                                .color(theme::p().dim)
                                .font(theme::font(12.0)),
                            );
                            if ui
                                .add_enabled(
                                    s.folders > 0,
                                    egui::Button::new(t!("setup-index-clear")).small(),
                                )
                                .clicked()
                            {
                                self.clear_index();
                            }
                        });
                        ui.label(
                            RichText::new(t!("setup-index-note"))
                                .color(theme::p().dim)
                                .font(theme::font(12.0)),
                        );
                        ui.add_space(8.0);
                        ui.checkbox(&mut self.settings.raw_irc, t!("setup-raw-irc"));
                        ui.add_space(8.0);
                        ui.label(RichText::new(t!("setup-updates")).color(theme::p().dim));
                        ui.horizontal(|ui| {
                            ui.checkbox(
                                &mut self.settings.check_updates,
                                t!("setup-updates-check"),
                            );
                            let label = if self.update_checking {
                                t!("setup-updates-checking")
                            } else {
                                t!("setup-updates-now")
                            };
                            check_now = ui
                                .add_enabled(
                                    !self.update_checking,
                                    egui::Button::new(label).small(),
                                )
                                .clicked();
                        });
                        if let Some((text, warn)) = &self.update_note {
                            ui.add(
                                egui::Label::new(
                                    RichText::new(if *warn {
                                        format!("⚠ {text}")
                                    } else {
                                        text.clone()
                                    })
                                    .color(if *warn {
                                        theme::p().amber
                                    } else {
                                        theme::p().green
                                    })
                                    .font(theme::font(12.0)),
                                )
                                .wrap(),
                            );
                        }
                        ui.label(
                            RichText::new(t!("setup-updates-note"))
                                .color(theme::p().dim)
                                .font(theme::font(12.0)),
                        );
                        ui.add_space(8.0);
                        if ui.button(t!("dialog-close")).clicked() {
                            done = true;
                        }
                    }
                    Dialog::Servers {
                        form: Some(form), ..
                    } => {
                        title(
                            ui,
                            &if form.id.is_some() {
                                t!("server-edit-title")
                            } else {
                                t!("server-add-title")
                            },
                        );
                        egui::Grid::new("server-form")
                            .num_columns(2)
                            .spacing([12.0, 8.0])
                            .show(ui, |ui| {
                                let field =
                                    |ui: &mut egui::Ui,
                                     label: &str,
                                     text: &mut String,
                                     hint: &str,
                                     secret: bool| {
                                        ui.label(RichText::new(label).color(theme::p().dim));
                                        let r = ui.add(
                                            egui::TextEdit::singleline(text)
                                                .hint_text(
                                                    RichText::new(hint).color(theme::p().line),
                                                )
                                                .password(secret)
                                                .desired_width(280.0),
                                        );
                                        ui.end_row();
                                        r
                                    };
                                let r = field(
                                    ui,
                                    &t!("server-name"),
                                    &mut form.name,
                                    &t!("server-default-name"),
                                    false,
                                );
                                if focus {
                                    r.request_focus();
                                }
                                field(
                                    ui,
                                    &t!("server-address"),
                                    &mut form.host,
                                    "192.168.1.40",
                                    false,
                                );
                                field(ui, &t!("server-port"), &mut form.port, "21", false);
                                field(ui, &t!("server-user"), &mut form.user, "anonymous", false);
                                field(ui, &t!("server-password"), &mut form.password, "", true);
                            });
                        ui.checkbox(&mut form.fatx, t!("server-fatx"));
                        if form.id.is_none() {
                            ui.add_space(4.0);
                            if let Some(a) = scan_section(ui, form) {
                                server_action = Some(a);
                            }
                        }
                        ui.label(
                            RichText::new(t!("server-help"))
                                .color(theme::p().dim)
                                .font(theme::font(12.0)),
                        );
                        if let Some(e) = &form.error {
                            ui.label(RichText::new(format!("⚠ {e}")).color(theme::p().amber));
                        }
                        let (ok, cancel) = buttons(ui, &t!("dialog-save"), &cancel_text);
                        if ok || ui.input(|i| i.key_pressed(Key::Enter)) {
                            server_action = Some(ServerAction::Save);
                        }
                        if cancel {
                            server_action = Some(ServerAction::Back);
                        }
                    }
                    Dialog::Servers { form: None, .. } => {
                        title(ui, &t!("servers-title"));
                        if self.servers.is_empty() {
                            ui.label(RichText::new(t!("servers-none")).color(theme::p().dim));
                        }
                        for srv in &self.servers {
                            ui.horizontal(|ui| {
                                ui.label(
                                    RichText::new(srv.name.to_uppercase()).color(theme::p().bright),
                                );
                                ui.label(
                                    RichText::new(format!("{}:{}", srv.host, srv.port))
                                        .color(theme::p().dim),
                                );
                                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                    if ui.small_button(t!("servers-delete")).clicked() {
                                        server_action = Some(ServerAction::Delete(srv.id.clone()));
                                    }
                                    if ui.small_button(t!("servers-edit")).clicked() {
                                        server_action = Some(ServerAction::Edit(srv.id.clone()));
                                    }
                                });
                            });
                        }
                        ui.add_space(10.0);
                        ui.horizontal(|ui| {
                            if ui.button(t!("servers-add")).clicked() {
                                server_action = Some(ServerAction::Add);
                            }
                            if ui.button(t!("dialog-close")).clicked() {
                                done = true;
                            }
                        });
                    }
                }
            });
        if is_store {
            self.store = store_data;
        }
        if resp.should_close() && !saves_confirming && !update_busy && !store_busy {
            done = true;
        }
        if check_now {
            self.check_for_update(true);
        }
        if let Dialog::Update(u) = &mut dialog
            && let Some(action) = update_action
        {
            match action {
                UpdateAction::Install { confirmed } => {
                    let transfers = self.open_jobs();
                    if !confirmed && transfers > 0 {
                        u.stage = Stage::Confirm { transfers };
                    } else {
                        self.install_update(u);
                    }
                }
                UpdateAction::Back => u.stage = Stage::Ready,
                UpdateAction::OpenPage => ctx.open_url(egui::OpenUrl::new_tab(&u.release.page)),
                UpdateAction::Skip => {
                    self.log("UPD", format!("skipping Larnax {}", u.release.version), false);
                    self.settings.skipped_update = Some(u.release.version.clone());
                    self.save_settings();
                    done = true;
                }
                UpdateAction::Later => done = true,
            }
        }
        if let Dialog::Saves(s) = &mut dialog
            && let Some(a) = s.confirm_ui(ctx)
        {
            saves_action = Some(a);
        }
        if matches!(saves_action, Some(SavesAction::Close)) {
            done = true;
        }
        if let Dialog::Store(s) = &mut dialog
            && let Some(a) = s.confirm_ui(ctx)
        {
            store_action = Some(a);
        }
        if matches!(store_action, Some(StoreAction::Close)) {
            done = true;
        }
        match search_action {
            Some(SearchAction::GoTo(hit)) => {
                let name = hit.entry.name.clone();
                self.go_to_xbins(hit.folder, Some(name));
                done = true;
            }
            Some(SearchAction::Copy(hit)) => self.copy_hit(&hit),
            Some(SearchAction::Close) => done = true,
            None => {}
        }
        if let Dialog::GoTo(g) = &dialog {
            match go_action {
                Some(GoAction::Open(folder)) => {
                    self.go_to_folder(g.pane, &g.server, folder);
                    done = true;
                }
                Some(GoAction::Refresh) => self.find_folders(g.server.clone()),
                Some(GoAction::Close) => done = true,
                None => {}
            }
        }
        if let Dialog::Servers { form, pane } = &mut dialog
            && let Some(action) = server_action
        {
            match action {
                ServerAction::Scan => {
                    if let Some(f) = form.as_mut() {
                        f.scan = Some(Scan::Running);
                        self.start_scan();
                    }
                }
                ServerAction::Add => *form = Some(ServerForm::new()),
                ServerAction::Edit(id) => {
                    *form = self
                        .servers
                        .iter()
                        .find(|s| s.id == id)
                        .map(ServerForm::edit);
                }
                ServerAction::Delete(id) => self.delete_server(&id),
                // Opened from a pane's "+ ADD" the dialog closes; from the
                // list, it goes back to the list.
                ServerAction::Back => {
                    if pane.is_some() {
                        done = true;
                    } else {
                        *form = None;
                    }
                }
                ServerAction::Save => {
                    if let Some(f) = form.as_mut() {
                        match self.save_server(f, *pane) {
                            Ok(()) if pane.is_some() => done = true,
                            Ok(()) => *form = None,
                            Err(e) => f.error = Some(e),
                        }
                    }
                }
            }
            self.dialog_focus = true;
        }
        if apply {
            done = self.apply_dialog(&dialog) || done;
        }
        if !done {
            self.dialog = Some(dialog);
            if let Some(a) = saves_action {
                self.saves_action(a);
            }
            if let Some(a) = store_action {
                self.store_action(a);
            }
            self.store_fetch_versions();
        } else if let Dialog::Store(mut s) = dialog {
            // Kept for next time; an install under way still finishes.
            s.confirm = None;
            self.store_ui = Some(s);
        }
    }

    /// Carries out a dialog; false keeps it open (the name was bad).
    fn apply_dialog(&mut self, dialog: &Dialog) -> bool {
        let xbox = match dialog {
            Dialog::MkDir { pane, .. } | Dialog::Rename { pane, .. } => {
                self.pane_xbox(*pane).is_some()
            }
            _ => false,
        };
        let bad = |s: &str| {
            let s = s.trim();
            s.is_empty()
                || s == "."
                || s == ".."
                || s.contains(['/', '\\'])
                || (xbox && fatx::problem(s).is_some())
        };
        match dialog {
            Dialog::MkDir { pane, name } => {
                if bad(name) {
                    return false;
                }
                self.mkdir(*pane, name.trim());
            }
            Dialog::Rename { pane, from, to } => {
                if bad(to) {
                    return false;
                }
                if to.trim() != from {
                    self.rename(*pane, from, to.trim());
                }
            }
            Dialog::Delete { pane, names } => self.delete(*pane, names),
            Dialog::Overwrite { .. } => self.copy(true),
            Dialog::Setup
            | Dialog::Servers { .. }
            | Dialog::Search(_)
            | Dialog::GoTo(_)
            | Dialog::Saves(_)
            | Dialog::Store(_)
            | Dialog::Update(_) => {}
        }
        true
    }

    fn clear_index(&mut self) {
        self.index.lock().expect("index lock").clear();
        self.xbins_cache.clear();
        self.index_stats = Stats::default();
        self.log("IDX", "Xbins index cleared", false);
        if let Some(file) = self.index_file.clone() {
            let index = self.index.clone();
            self.rt.spawn_blocking(move || {
                let _ = xindex::save_shared(&index, &file);
            });
        }
    }

    fn save_settings(&mut self) {
        if self.offline {
            return;
        }
        for i in 0..2 {
            let p = &self.panes[i];
            self.settings.panes[i] = PaneSettings {
                endpoint: p.endpoint.clone(),
                ftp_paths: p.ftp_paths.clone(),
                xbins_path: p.xbins_path.clone(),
                local_path: p.local_path.clone(),
            };
        }
        self.settings.save();
    }
}

// ------------------------------------------------------------ go to folder

impl App {
    /// The server a pane shows, if it's an Xbox.
    fn pane_xbox_id(&self, pane: usize) -> Option<ServerId> {
        match &self.panes[pane].endpoint {
            Endpoint::Ftp(id) if self.pane_xbox(pane).is_some() => Some(id.clone()),
            _ => None,
        }
    }

    /// Bytes free on the drive a pane's folder is on, when it's an Xbox's
    /// and its greeting said.
    fn pane_free(&self, pane: usize) -> Option<u64> {
        let id = self.pane_xbox_id(pane)?;
        let path = self.panes[pane].remote_path();
        self.folders.get(&id)?.free_at(&path)
    }

    /// Ctrl+G: the game and app folders on the Xbox a pane shows.
    fn open_goto(&mut self, pane: usize) {
        let Some(id) = self.pane_xbox_id(pane) else {
            let now = self.now();
            self.log("UI", t!("goto-why-xbox"), true);
            self.panes[pane].glitch(now);
            return;
        };
        if matches!(self.folders.get(&id), None | Some(Folders::Failed(_))) {
            self.find_folders(id.clone());
        }
        self.open_dialog(Dialog::GoTo(GoTo::new(pane, id)));
    }

    /// Looks for an Xbox's game and app folders in the background.
    fn find_folders(&mut self, id: ServerId) {
        if matches!(self.folders.get(&id), Some(Folders::Searching)) {
            return;
        }
        self.folders.insert(id.clone(), Folders::Searching);
        let engine = self.engine.clone();
        let tx = self.tx.clone();
        let ctx = self.ctx.clone();
        self.rt.spawn(async move {
            let result = engine.find_folders(Remote::Ftp(id.clone())).await;
            let _ = tx.send(Msg::Folders { server: id, result });
            ctx.request_repaint();
        });
    }

    fn folders_found(&mut self, id: ServerId, result: Result<larnax_core::folders::Found, String>) {
        let name = self.remote_name(&Remote::Ftp(id.clone()));
        let state = match result {
            Ok(found) => {
                let free: Vec<String> = found
                    .free
                    .iter()
                    .map(|(d, b)| format!("{d}: {}", theme::size(*b)))
                    .collect();
                let free = if free.is_empty() {
                    String::new()
                } else {
                    format!("; free {}", free.join(", "))
                };
                self.log(
                    "FTP",
                    format!("{name}: {} game and app folders{free}", found.folders.len()),
                    false,
                );
                Folders::Found(found)
            }
            Err(e) => {
                self.log("FTP", format!("{name}: finding folders: {e}"), true);
                Folders::Failed(e)
            }
        };
        self.folders.insert(id, state);
    }

    /// Opens a found folder in a pane; one that doesn't exist yet is made
    /// first.
    fn go_to_folder(&mut self, pane: usize, id: &ServerId, folder: larnax_core::folders::Folder) {
        if self.pane_xbox_id(pane).as_ref() != Some(id) {
            return;
        }
        let at = Remote::Ftp(id.clone());
        if folder.exists {
            self.list_remote(pane, at, folder.path, false);
            return;
        }
        let path = folder.path;
        self.panes[pane].loading = Some(path.clone());
        let engine = self.engine.clone();
        let tx = self.tx.clone();
        let ctx = self.ctx.clone();
        let server = id.clone();
        self.rt.spawn(async move {
            let made = engine.op(at.clone(), FsOp::Mkdir(path.clone())).await;
            let ok = made.is_ok();
            let _ = tx.send(Msg::GoMade {
                pane,
                server,
                path: path.clone(),
                result: made,
            });
            ctx.request_repaint();
            if ok {
                let result = engine.list(at.clone(), &path).await;
                let _ = tx.send(Msg::Listed {
                    pane,
                    at,
                    path,
                    result,
                });
                ctx.request_repaint();
            }
        });
    }

    fn go_made(&mut self, pane: usize, id: ServerId, path: String, result: Result<(), String>) {
        let name = self.remote_name(&Remote::Ftp(id.clone()));
        match result {
            Ok(()) => {
                self.log("FTP", format!("{name}: made {path}"), false);
                if let Some(Folders::Found(found)) = self.folders.get_mut(&id) {
                    for f in found.folders.iter_mut().filter(|f| f.path == path) {
                        f.exists = true;
                    }
                }
            }
            Err(e) => {
                self.log("FTP", format!("{name}: mkdir {path}: {e}"), true);
                let now = self.now();
                if self.panes[pane].loading.as_deref() == Some(path.as_str()) {
                    self.panes[pane].fail(e, now);
                } else {
                    self.panes[pane].glitch(now);
                }
            }
        }
    }
}

// ------------------------------------------------------------ saved games

impl App {
    /// The Xbox the saves popup shows: the active pane's, else the other
    /// pane's, else the first Xbox server that is connected.
    fn saves_xbox(&self) -> Option<ServerId> {
        self.pane_xbox_id(self.active)
            .or_else(|| self.pane_xbox_id(1 - self.active))
            .or_else(|| {
                self.servers
                    .iter()
                    .filter(|s| s.fatx)
                    .find(|s| {
                        let at = Remote::Ftp(s.id.clone());
                        self.lanes
                            .iter()
                            .any(|(l, st)| *l == at && matches!(st, LaneStatus::Online { .. }))
                    })
                    .map(|s| s.id.clone())
            })
    }

    /// Ctrl+S: the saves popup, reading both libraries.
    fn open_saves(&mut self) {
        let xbox = self.saves_xbox().map(|id| {
            let name = self.remote_name(&Remote::Ftp(id.clone()));
            (id, name)
        });
        let pc_dir = larnax_core::config_dir().map(|d| d.join("saves"));
        self.open_dialog(Dialog::Saves(Saves::new(pc_dir, xbox)));
        self.saves_load(Side::Pc);
        self.saves_load(Side::Xbox);
    }

    /// Reads a library in the background (what the cache has isn't read
    /// again).
    fn saves_load(&mut self, side: Side) {
        let Some(Dialog::Saves(s)) = &mut self.dialog else {
            return;
        };
        let pc_dir = s.pc_dir.clone();
        let xbox = s.xbox.clone();
        let lib = s.lib_mut(side);
        lib.generation += 1;
        lib.reload_after_queue = false;
        let generation = lib.generation;
        let tx = self.tx.clone();
        let ctx = self.ctx.clone();
        let progress = {
            let tx = tx.clone();
            let ctx = ctx.clone();
            move |done: usize, total: usize| {
                let _ = tx.send(Msg::SavesProgress {
                    side,
                    generation,
                    done,
                    total,
                });
                ctx.request_repaint();
            }
        };
        match side {
            Side::Pc => {
                let Some(dir) = pc_dir else {
                    lib.status = Status::Failed(t!("saves-no-library"));
                    return;
                };
                lib.status = Status::Loading(0, 0);
                let cache = self.saves_pc_cache.clone();
                self.rt.spawn(async move {
                    let result = match tokio::fs::create_dir_all(&dir).await {
                        Err(e) => Err(format!("{}: {e}", dir.display())),
                        Ok(()) => {
                            let mut src = core_saves::LocalSource::new(&dir);
                            core_saves::load(&mut src, &cache, progress)
                                .await
                                .map(|t| (None, t))
                        }
                    };
                    let _ = tx.send(Msg::SavesLoaded {
                        side,
                        generation,
                        result,
                    });
                    ctx.request_repaint();
                });
            }
            Side::Xbox => {
                let Some((id, _)) = xbox else {
                    lib.status = Status::NoXbox;
                    return;
                };
                lib.status = Status::Loading(0, 0);
                let cache = self.saves_xbox_cache.entry(id.clone()).or_default().clone();
                let engine = self.engine.clone();
                self.rt.spawn(async move {
                    let at = Remote::Ftp(id);
                    let result = match core_saves::find_udata(&engine, &at).await {
                        Err(e) => Err(e),
                        Ok(u) if !u.exists => Ok((Some(u), Vec::new())),
                        Ok(u) => {
                            let mut src =
                                core_saves::RemoteSource::new(engine.clone(), at, u.path.clone());
                            core_saves::load(&mut src, &cache, progress)
                                .await
                                .map(|t| (Some(u), t))
                        }
                    };
                    let _ = tx.send(Msg::SavesLoaded {
                        side,
                        generation,
                        result,
                    });
                    ctx.request_repaint();
                });
            }
        }
    }

    fn saves_loaded(
        &mut self,
        side: Side,
        generation: u64,
        result: Result<(Option<Udata>, Vec<Title>), String>,
    ) {
        let error = result.as_ref().err().cloned();
        let Some(Dialog::Saves(s)) = &mut self.dialog else {
            return;
        };
        if !s.loaded(side, generation, result) {
            return;
        }
        if let Some(e) = error {
            let src = match side {
                Side::Pc => "FS",
                Side::Xbox => "FTP",
            };
            self.log(src, format!("reading saved games: {e}"), true);
            self.glitch();
        }
    }

    /// Reads the libraries again from scratch.
    fn saves_refresh(&mut self) {
        // An Xbox opened since the popup was takes the empty side.
        let xbox = self.saves_xbox().map(|id| {
            let name = self.remote_name(&Remote::Ftp(id.clone()));
            (id, name)
        });
        let Some(Dialog::Saves(s)) = &mut self.dialog else {
            return;
        };
        if s.xbox.is_none() {
            s.xbox = xbox;
        }
        s.forget_pictures();
        self.saves_pc_cache.clear();
        if let Some((id, _)) = &s.xbox
            && let Some(c) = self.saves_xbox_cache.get(id)
        {
            c.clear();
        }
        self.saves_load(Side::Pc);
        self.saves_load(Side::Xbox);
    }

    fn saves_action(&mut self, action: SavesAction) {
        let Some(Dialog::Saves(s)) = &mut self.dialog else {
            return;
        };
        match action {
            SavesAction::Close => {}
            SavesAction::Refresh => self.saves_refresh(),
            SavesAction::Copy(from) => {
                if !s.can_copy(from) {
                    return;
                }
                if let Some(plan) = s.plan_copy(from) {
                    if plan.needs_asking() {
                        s.confirm = Some(Confirm::Copy(plan));
                    } else {
                        self.saves_copy(plan);
                    }
                }
            }
            SavesAction::Delete(side) => s.confirm = s.plan_delete(side),
            SavesAction::AddFromFolder => self.saves_pick_folder(),
            SavesAction::Go(Confirm::Copy(plan)) => self.saves_copy(plan),
            SavesAction::Go(Confirm::Delete { side, items, .. }) => self.saves_delete(side, items),
            SavesAction::Go(Confirm::Import { found, game, .. }) => self.saves_import(found, game),
        }
    }

    /// Queues a copy: the engine does it like any other.
    fn saves_copy(&mut self, plan: CopyPlan) {
        let Some(Dialog::Saves(s)) = &mut self.dialog else {
            return;
        };
        let (Some((id, _)), Some(udata), Some(dir)) = (
            s.xbox.clone(),
            s.lib(Side::Xbox).udata.clone(),
            s.pc_dir.clone(),
        ) else {
            return;
        };
        s.lib_mut(plan.to.other()).selected.clear();
        let engine = self.engine.clone();
        let tx = self.tx.clone();
        let ctx = self.ctx.clone();
        let to = plan.to;
        let items = plan.items;
        self.rt.spawn(async move {
            let at = Remote::Ftp(id);
            let result = match to {
                Side::Pc => match tokio::fs::create_dir_all(&dir).await {
                    Err(e) => Err(format!("{}: {e}", dir.display())),
                    Ok(()) => core_saves::fetch(&engine, &at, &udata, &dir, &items).await,
                },
                Side::Xbox => core_saves::send(&engine, &at, &udata, &dir, &items).await,
            };
            let _ = tx.send(Msg::SavesQueued { to, result });
            ctx.request_repaint();
        });
    }

    fn saves_queued(&mut self, to: Side, result: Result<usize, String>) {
        match result {
            Ok(n) => self.log("UI", t!("saves-queued", n = n), false),
            Err(e) => {
                let dir = match to {
                    Side::Pc => "to the PC",
                    Side::Xbox => "to the Xbox",
                };
                self.log("FTP", format!("copying saved games {dir}: {e}"), true);
                self.glitch();
            }
        }
    }

    /// A queue job finished: if it landed in a library the popup shows,
    /// that library is read again once nothing more is on its way there.
    fn saves_job_finished(&mut self, dst: &Loc) {
        let Some(Dialog::Saves(s)) = &mut self.dialog else {
            return;
        };
        let xbox = s.xbox_target();
        let side = crate::saves::side_of(
            dst,
            s.pc_dir.as_deref(),
            xbox.as_ref().map(|(at, p)| (at, p.as_str())),
        );
        if let Some(side) = side {
            s.lib_mut(side).reload_after_queue = true;
        }
    }

    /// Reads a library again once the queue has finished copying into it.
    fn saves_tick(&mut self) {
        let Some(Dialog::Saves(s)) = &self.dialog else {
            return;
        };
        let xbox = s.xbox_target();
        let xbox = xbox.as_ref().map(|(at, p)| (at, p.as_str()));
        let mut due = Vec::new();
        for side in Side::BOTH {
            let lib = s.lib(side);
            if !lib.reload_after_queue || matches!(lib.status, Status::Loading(..)) {
                continue;
            }
            let busy = self.jobs.values().any(|j| {
                !j.state.is_finished()
                    && !matches!(j.state, JobState::Failed(_))
                    && crate::saves::side_of(&j.dst, s.pc_dir.as_deref(), xbox) == Some(side)
            });
            if !busy {
                due.push(side);
            }
        }
        for side in due {
            self.saves_load(side);
        }
    }

    fn saves_delete(&mut self, side: Side, items: Vec<SaveRef>) {
        let Some(Dialog::Saves(s)) = &mut self.dialog else {
            return;
        };
        s.lib_mut(side).selected.clear();
        match side {
            Side::Xbox => {
                let (Some((id, _)), Some(udata)) = (s.xbox.clone(), s.lib(Side::Xbox).udata.clone())
                else {
                    return;
                };
                let engine = self.engine.clone();
                let tx = self.tx.clone();
                let ctx = self.ctx.clone();
                let n = items.len();
                self.rt.spawn(async move {
                    let at = Remote::Ftp(id);
                    let result = core_saves::delete_on_xbox(&engine, &at, &udata, &items).await;
                    let _ = tx.send(Msg::SavesDeleted { n, result });
                    ctx.request_repaint();
                });
            }
            Side::Pc => {
                let Some(dir) = s.pc_dir.clone() else {
                    return;
                };
                let mut n = 0;
                for i in &items {
                    let game = dir.join(&i.title);
                    let path = game.join(&i.save);
                    match std::fs::remove_dir_all(&path) {
                        Ok(()) => n += 1,
                        Err(e) => self.log("FS", format!("delete {}: {e}", path.display()), true),
                    }
                    // A game with no saves left goes too (its name and
                    // picture are only there for the saves).
                    let empty = std::fs::read_dir(&game).is_ok_and(|mut r| {
                        !r.any(|e| e.is_ok_and(|e| e.file_type().is_ok_and(|t| t.is_dir())))
                    });
                    if empty {
                        let _ = std::fs::remove_dir_all(&game);
                    }
                }
                self.log("FS", t!("saves-deleted", n = n), false);
                self.saves_load(Side::Pc);
            }
        }
    }

    fn saves_deleted(&mut self, n: usize, result: Result<(), String>) {
        match result {
            Ok(()) => self.log("FTP", t!("saves-deleted", n = n), false),
            Err(e) => {
                self.log("FTP", format!("deleting saved games: {e}"), true);
                self.glitch();
            }
        }
        self.saves_load(Side::Xbox);
    }

    /// ADD FROM FOLDER: picks a folder and looks in it for saves.
    fn saves_pick_folder(&mut self) {
        let Some(from) = rfd::FileDialog::new().pick_folder() else {
            return;
        };
        let found = core_saves::find_saves(&from);
        if found.is_empty() {
            self.log(
                "UI",
                t!("saves-import-none", path = from.display().to_string()),
                true,
            );
            return;
        }
        if let Some(Dialog::Saves(s)) = &mut self.dialog {
            s.confirm = Some(Confirm::Import {
                from,
                found,
                game: String::new(),
            });
        }
    }

    fn saves_import(&mut self, found: Vec<core_saves::Found>, game: String) {
        let Some(Dialog::Saves(s)) = &self.dialog else {
            return;
        };
        let Some(dir) = s.pc_dir.clone() else {
            return;
        };
        let game = game.trim().to_uppercase();
        let items: Vec<(core_saves::Found, Option<String>)> = found
            .into_iter()
            .map(|f| {
                let chosen = f.title.is_none().then(|| game.clone());
                (f, chosen)
            })
            .collect();
        let tx = self.tx.clone();
        let ctx = self.ctx.clone();
        self.rt.spawn_blocking(move || {
            let result = core_saves::import(&dir, &items);
            let _ = tx.send(Msg::SavesImported(result));
            ctx.request_repaint();
        });
    }

    fn saves_imported(&mut self, result: Result<usize, String>) {
        match result {
            Ok(n) => self.log("FS", t!("saves-imported", n = n), false),
            Err(e) => {
                self.log("FS", format!("adding saved games: {e}"), true);
                self.glitch();
            }
        }
        self.saves_load(Side::Pc);
    }
}

// ------------------------------------------------------------ homebrew store

/// Where store installs are downloaded and unpacked before the queue
/// sends them; each install has a folder of its own in it.
fn store_stage_dir() -> Option<PathBuf> {
    larnax_core::config_dir().map(|d| d.join("store-stage"))
}

impl App {
    /// The Xbox a store install goes to (as for the saves popup), with
    /// the folders found on it; finds them if that hasn't been done.
    fn store_target(&mut self) -> Option<store_ui::Target> {
        let id = self.saves_xbox()?;
        if !self.folders.contains_key(&id) {
            self.find_folders(id.clone());
        }
        Some(store_ui::Target {
            name: self.remote_name(&Remote::Ftp(id.clone())),
            folders: self.folders.get(&id).cloned(),
            server: id,
        })
    }

    /// Ctrl+B: the store popup; the list is read the first time.
    fn open_store(&mut self) {
        let s = self.store_ui.take().unwrap_or_default();
        self.open_dialog(Dialog::Store(s));
        if matches!(
            self.store.list,
            store_ui::List::NotLoaded | store_ui::List::Failed(_)
        ) {
            self.store_load();
        }
    }

    /// Reads the store's list on a blocking thread.
    fn store_load(&mut self) {
        if matches!(self.store.list, store_ui::List::Loading) {
            return;
        }
        self.store.list = store_ui::List::Loading;
        self.store.versions.clear();
        let tx = self.tx.clone();
        let ctx = self.ctx.clone();
        self.rt.spawn(async move {
            let result = tokio::task::spawn_blocking(|| {
                core_store::list_apps(&core_update::Web::new())
            })
            .await
            .unwrap_or_else(|e| Err(e.to_string()));
            let _ = tx.send(Msg::StoreApps(result));
            ctx.request_repaint();
        });
    }

    /// The picked program's versions, read once.
    fn store_fetch_versions(&mut self) {
        let Some(Dialog::Store(s)) = &self.dialog else {
            return;
        };
        if let Some(id) = &s.selected
            && matches!(self.store.list, store_ui::List::Ready(_))
            && !self.store.versions.contains_key(id)
        {
            let id = id.clone();
            self.store_versions(id);
        }
    }

    fn store_versions(&mut self, app: String) {
        self.store
            .versions
            .insert(app.clone(), store_ui::Versions::Loading);
        let tx = self.tx.clone();
        let ctx = self.ctx.clone();
        self.rt.spawn(async move {
            let id = app.clone();
            let result = tokio::task::spawn_blocking(move || {
                core_store::versions(&core_update::Web::new(), &id)
            })
            .await
            .unwrap_or_else(|e| Err(e.to_string()));
            let _ = tx.send(Msg::StoreVersions { app, result });
            ctx.request_repaint();
        });
    }

    fn store_action(&mut self, action: StoreAction) {
        match action {
            StoreAction::Close => {}
            StoreAction::Reload => self.store_load(),
            StoreAction::RetryVersions(id) => self.store_versions(id),
            StoreAction::Install(req) => self.store_check(req),
            StoreAction::Replace(req) => self.store_prepare(req),
        }
    }

    /// INSTALL TO XBOX: first looks whether the program's folder is there.
    fn store_check(&mut self, req: store_ui::Request) {
        if self.store.work.busy() {
            return;
        }
        self.store.note = None;
        self.store.work = Work::Checking(req.name.clone());
        let engine = self.engine.clone();
        let tx = self.tx.clone();
        let ctx = self.ctx.clone();
        self.rt.spawn(async move {
            let at = Remote::Ftp(req.server.clone());
            // A folder that can't be listed isn't there yet: the queue
            // makes it.
            let exists = match engine.list(at, &req.target).await {
                Ok(entries) => entries.iter().any(|e| {
                    e.kind == ftp::EntryKind::Dir && e.name.eq_ignore_ascii_case(&req.folder)
                }),
                Err(_) => false,
            };
            let _ = tx.send(Msg::StoreChecked { req, exists });
            ctx.request_repaint();
        });
    }

    fn store_checked(&mut self, req: store_ui::Request, exists: bool) {
        if !matches!(self.store.work, Work::Checking(_)) {
            return;
        }
        self.store.work = Work::Idle;
        if !exists {
            self.store_prepare(req);
            return;
        }
        if let Some(Dialog::Store(s)) = &mut self.dialog {
            s.confirm = Some(req);
        } else {
            // The popup was closed meanwhile: nothing is replaced unasked.
            let text = t!("store-replace-skipped", name = req.name.clone());
            self.log("STO", text.clone(), true);
            self.store.note = Some((text, true));
        }
    }

    /// Downloads and unpacks the version on a blocking thread, then queues
    /// it. Carries on (and queues) if the popup is closed.
    fn store_prepare(&mut self, req: store_ui::Request) {
        if self.store.work.busy() {
            return;
        }
        let Some(root) = store_stage_dir() else {
            self.store.note = Some((t!("store-no-folder"), true));
            return;
        };
        let stage = root.join(format!("{}-{:08x}", xindex::unix_now(), fastrand::u32(..)));
        self.store.note = None;
        self.store.work = Work::Preparing {
            name: req.name.clone(),
            phase: Phase::Downloading,
            got: 0,
            size: req.version.size,
        };
        self.log(
            "STO",
            format!("downloading {} {}", req.name, req.version.version),
            false,
        );
        let tx = self.tx.clone();
        let ctx = self.ctx.clone();
        self.rt.spawn(async move {
            let version = req.version.clone();
            let dir = stage.clone();
            let (ptx, pctx) = (tx.clone(), ctx.clone());
            let result = tokio::task::spawn_blocking(move || {
                let mut last = None;
                core_store::prepare(&core_update::Web::new(), &version, &dir, |phase, got, size| {
                    if store_ui::progress_due(last, phase, got, size) {
                        last = Some((phase, got));
                        let _ = ptx.send(Msg::StoreProgress { phase, got, size });
                        pctx.request_repaint();
                    }
                })
            })
            .await
            .unwrap_or_else(|e| Err(e.to_string()));
            if result.is_err() {
                let _ = tokio::fs::remove_dir_all(&stage).await;
            }
            let _ = tx.send(Msg::StorePrepared { req, stage, result });
            ctx.request_repaint();
        });
    }

    fn store_prepared(&mut self, req: store_ui::Request, stage: PathBuf, result: Result<PathBuf, String>) {
        self.store.work = Work::Idle;
        match result {
            Ok(dir) => {
                let to = Loc::Remote(Remote::Ftp(req.server.clone()), req.target.clone());
                // The staging folder goes once the queue has sent it all.
                self.engine.enqueue_staged(Loc::Local(dir), 0, to, stage);
                let text = t!("store-queued", name = req.name.clone());
                self.log("STO", text.clone(), false);
                self.store.note = Some((text, false));
            }
            Err(e) => {
                self.log("STO", format!("{} not installed: {e}", req.name), true);
                self.store.note = Some((
                    t!("store-not-installed", name = req.name.clone(), error = e),
                    true,
                ));
            }
        }
    }
}

// ---------------------------------------------------------------- updates

/// Where a new version is downloaded to before it's installed.
fn update_dir() -> Option<PathBuf> {
    larnax_core::config_dir().map(|d| d.join("update"))
}

impl App {
    /// Once, at start: tidies up after an earlier update, and looks for a
    /// newer release if it's time to.
    fn start_updates(&mut self) {
        if let (Ok(exe), Some(dir)) = (std::env::current_exe(), update_dir()) {
            self.rt.spawn_blocking(move || {
                core_update::clean_up(&exe, &dir);
                // Straight after an update the old program may still be
                // closing, and can't be deleted until it has: try again
                // for a little while (beside the program only).
                let mut old = exe.clone().into_os_string();
                old.push(".old");
                let old = PathBuf::from(old);
                for _ in 0..5 {
                    if !old.exists() {
                        break;
                    }
                    std::thread::sleep(Duration::from_secs(2));
                    core_update::clean_up(&exe, &dir.join("nothing-to-remove"));
                }
            });
        }
        // What an earlier run left from store installs, except what the
        // saved queue still has to send.
        if let Some(stage) = store_stage_dir() {
            let queue = if self.offline {
                None
            } else {
                EngineConfig::default().queue_file
            };
            self.rt.spawn_blocking(move || store_ui::clean_stage(&stage, queue.as_deref()));
        }
        if updates::check_due(
            self.settings.check_updates,
            self.offline,
            self.settings.last_update_check,
            xindex::unix_now(),
        ) {
            self.check_for_update(false);
        }
    }

    /// Asks GitHub for the newest release, on a blocking thread.
    fn check_for_update(&mut self, manual: bool) {
        if self.update_checking {
            return;
        }
        self.update_checking = true;
        if manual {
            self.update_note = None;
        }
        let tx = self.tx.clone();
        let ctx = self.ctx.clone();
        self.rt.spawn_blocking(move || {
            let result = core_update::check(
                &core_update::Web::new(),
                VERSION,
                core_update::platform(),
            );
            let _ = tx.send(Msg::UpdateChecked { manual, result });
            ctx.request_repaint();
        });
    }

    fn update_checked(&mut self, manual: bool, result: Result<Option<Release>, String>) {
        self.update_checking = false;
        let found = match result {
            Ok(found) => found,
            Err(e) => {
                // Quietly: a failed check never pops up, and doesn't count.
                self.log("UPD", format!("update check failed: {e}"), false);
                if manual {
                    self.update_note = Some((e, true));
                }
                return;
            }
        };
        self.settings.last_update_check = xindex::unix_now();
        match &found {
            Some(r) => self.log("UPD", format!("Larnax {} is out: {}", r.version, r.page), false),
            None if manual => {
                self.log("UPD", format!("Larnax {VERSION} is the newest version"), false);
                self.update_note = Some((t!("update-newest").to_uppercase(), false));
            }
            None => {}
        }
        self.update = found;
        self.save_settings();
        // CHECK NOW from Setup: the dialog replaces Setup.
        if manual
            && matches!(self.dialog, None | Some(Dialog::Setup))
            && let Some(r) = self.update.clone()
        {
            self.open_dialog(Dialog::Update(UpdateDialog::new(r)));
        }
    }

    /// Transfers in the queue that haven't finished (or failed).
    fn open_jobs(&self) -> usize {
        self.jobs
            .values()
            .filter(|j| !j.state.is_finished() && !matches!(j.state, JobState::Failed(_)))
            .count()
    }

    /// Downloads the new version and puts it in place, on a blocking thread.
    fn install_update(&mut self, u: &mut UpdateDialog) {
        if u.stage.busy() || !updates::install_offered(core_update::can_install(), &u.release) {
            return;
        }
        let Some(asset) = u.release.asset.clone() else {
            return;
        };
        let Some(dir) = update_dir() else {
            u.stage = Stage::Failed(t!("update-no-folder"));
            return;
        };
        u.stage = Stage::Downloading {
            got: 0,
            size: asset.size,
        };
        self.log("UPD", format!("downloading {}", asset.name), false);
        let tx = self.tx.clone();
        let ctx = self.ctx.clone();
        self.rt.spawn_blocking(move || {
            let result = (|| {
                let exe = std::env::current_exe()
                    .map_err(|e| format!("can't find the running program: {e}"))?;
                let mut sent = 0;
                let zip = core_update::download(
                    &core_update::Web::new(),
                    &asset,
                    &dir,
                    |got, size| {
                        if updates::progress_step(sent, got, size) {
                            sent = got;
                            let _ = tx.send(Msg::UpdateProgress { got, size });
                            ctx.request_repaint();
                        }
                    },
                )?;
                core_update::install_zip(&zip, &exe)?;
                Ok(exe)
            })();
            let _ = tx.send(Msg::UpdateInstalled(result));
            ctx.request_repaint();
        });
    }

    fn update_installed(&mut self, result: Result<PathBuf, String>) {
        match result {
            Ok(exe) => {
                self.log("UPD", "new version installed; restarting", false);
                if let Some(Dialog::Update(u)) = &mut self.dialog {
                    u.stage = Stage::Restarting;
                }
                // on_exit saves everything, then starts it.
                self.restart = Some(exe);
                self.ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            }
            Err(e) => {
                self.log("UPD", format!("update not installed: {e}"), true);
                if let Some(Dialog::Update(u)) = &mut self.dialog {
                    u.stage = Stage::Failed(e);
                }
            }
        }
    }
}

impl eframe::App for App {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        if !self.started {
            self.started = true;
            if self.overlay.is_some() && self.settings.sound {
                self.sound.dial_in();
            }
            for i in 0..2 {
                let e = self.panes[i].endpoint.clone();
                self.show_endpoint(i, e);
            }
            self.start_updates();
            // Debug builds: LARNAX_TEST_SEARCH=<words> opens the search
            // dialog at startup, for screenshots (posted keys can't hold Alt).
            if cfg!(debug_assertions)
                && let Ok(query) = std::env::var("LARNAX_TEST_SEARCH")
            {
                self.overlay = None;
                self.run(Cmd::Search);
                if let Some(Dialog::Search(s)) = &mut self.dialog {
                    s.query = query;
                }
            }
        }
        let want = self
            .settings
            .theme
            .resolve(ctx.system_theme(), self.settings.light_theme);
        if want != self.shown_theme {
            self.shown_theme = want;
            theme::apply(&ctx, want);
        }
        self.drain();
        self.keys();
        let frame_now = ctx.input(|i| i.time);
        self.run_search(frame_now);
        self.saves_tick();
        let motion = self.motion();
        let (now, dt) = ctx.input(|i| (i.time, i.stable_dt.min(0.1)));

        Panel::top("header")
            .exact_size(72.0)
            .frame(Frame::NONE.fill(theme::p().bg))
            .show(ui, |ui| self.header(ui, &motion, dt, now));
        Panel::bottom("keys")
            .exact_size(30.0)
            .frame(Frame::NONE.fill(theme::p().bar))
            .show(ui, |ui| self.keybar(ui));
        let queue = Panel::bottom("queue")
            .resizable(true)
            .default_size(self.settings.queue_height)
            .size_range(90.0..=800.0)
            .frame(
                Frame::NONE
                    .fill(theme::p().panel)
                    .stroke(Stroke::new(1.0, theme::p().line))
                    .inner_margin(Margin::symmetric(12, 8))
                    .outer_margin(Margin {
                        left: 12,
                        right: 12,
                        top: 0,
                        bottom: 12,
                    }),
            )
            .show(ui, |ui| self.queue_ui(ui));
        self.settings.queue_height = queue.response.rect.height();
        egui::CentralPanel::default()
            .frame(
                Frame::NONE
                    .fill(theme::p().bg)
                    .inner_margin(Margin::same(12)),
            )
            .show(ui, |ui| self.panes_ui(ui, &motion, dt, now));

        self.overlay_ui(&ctx, &motion, dt, now);
        self.dialog_ui(&ctx);

        let moving = self.overlay.is_some()
            || (motion.rain && motion.animate)
            || self.panes.iter().any(|p| p.animating(now))
            || now < self.header_glitch_until;
        if moving {
            ctx.request_repaint_after(Duration::from_millis(40));
        } else if self
            .jobs
            .values()
            .any(|j| matches!(j.state, JobState::Retrying { .. }))
        {
            ctx.request_repaint_after(Duration::from_secs(1));
        }
    }

    /// Tab switches panes, Norton style, so egui never sees it (it would
    /// move keyboard focus between widgets instead). In a dialog, Tab moves
    /// between its fields as usual.
    fn raw_input_hook(&mut self, _ctx: &egui::Context, raw: &mut egui::RawInput) {
        raw.events.retain(|e| match e {
            egui::Event::Key {
                key: Key::Tab,
                pressed,
                modifiers,
                ..
            } if modifiers.is_none() && self.dialog.is_none() => {
                if *pressed && self.overlay.is_none() {
                    self.tab = true;
                }
                false
            }
            _ => true,
        });
    }

    fn clear_color(&self, _visuals: &egui::Visuals) -> [f32; 4] {
        theme::p().bg.to_normalized_gamma_f32()
    }

    fn on_exit(&mut self) {
        self.save_settings();
        if let Some(file) = &self.index_file {
            let _ = xindex::save_shared(&self.index, file);
        }
        let engine = self.engine.clone();
        self.rt.block_on(async move {
            let _ = tokio::time::timeout(Duration::from_secs(3), engine.shutdown()).await;
        });
        // An update was installed: start the new version, now that the
        // queue and settings are saved, with the same arguments (and the
        // same working folder and environment, which it inherits).
        if let Some(exe) = self.restart.take()
            && let Err(e) = std::process::Command::new(&exe)
                .args(std::env::args_os().skip(1))
                .spawn()
        {
            eprintln!("couldn't start {}: {e}", exe.display());
        }
    }
}

// ---------------------------------------------------------------- helpers

#[derive(Default)]
struct QueueCounts {
    active: usize,
    waiting: usize,
    retrying: usize,
    failed: usize,
    done: usize,
}

impl QueueCounts {
    fn of<'a>(jobs: impl Iterator<Item = &'a Job>) -> Self {
        let mut c = Self::default();
        for j in jobs {
            match j.state {
                JobState::Active { .. }
                | JobState::Verifying { .. }
                | JobState::Extracting { .. } => c.active += 1,
                JobState::Waiting => c.waiting += 1,
                JobState::Retrying { .. } => c.retrying += 1,
                JobState::Failed(_) => c.failed += 1,
                JobState::Done(_) | JobState::Cancelled => c.done += 1,
            }
        }
        c
    }

    fn summary(&self) -> String {
        t!(
            "queue-summary",
            active = self.active,
            waiting = self.waiting,
            retrying = self.retrying,
            failed = self.failed,
            done = self.done
        )
    }
}

/// The name a job's copy gets, when it isn't the original (an Xbox needed
/// a shorter or cleaner one).
fn renamed(job: &Job) -> Option<String> {
    let (from, to) = (job.src.name(), job.dst.name());
    (from != to && job.dst.remote().is_some())
        .then(|| format!("  {}", t!("job-renamed", name = to)))
}

/// The function-key cells' widths: each its natural width, sharing out any
/// room to spare evenly; when there isn't enough, shorter cells keep theirs
/// and the longest ones give up room until it fits.
fn key_widths(natural: &[f32], total: f32) -> Vec<f32> {
    let n = natural.len() as f32;
    let sum: f32 = natural.iter().sum();
    if sum <= total {
        let extra = (total - sum) / n;
        return natural.iter().map(|w| w + extra).collect();
    }
    // Find the cap c with sum(min(w, c)) == total.
    let mut sorted = natural.to_vec();
    sorted.sort_by(f32::total_cmp);
    let mut rest = total;
    let mut left = n;
    let mut cap = total / n;
    for w in &sorted {
        let even = rest / left;
        if *w <= even {
            rest -= w;
            left -= 1.0;
        } else {
            cap = even;
            break;
        }
    }
    natural.iter().map(|w| w.min(cap)).collect()
}

/// A queue state's word: ACTIVE, WAIT and so on.
fn state_label(state: &JobState) -> String {
    match state {
        JobState::Active { .. } => t!("job-active"),
        JobState::Verifying { .. } => t!("job-check"),
        JobState::Extracting { .. } => t!("job-unpack"),
        JobState::Waiting => t!("job-wait"),
        JobState::Retrying { .. } => t!("job-retry"),
        JobState::Failed(_) => t!("job-failed"),
        JobState::Done(_) => t!("job-done"),
        JobState::Cancelled => t!("job-cancelled"),
    }
}

/// Room for the widest state word in the current language, and a gap.
fn state_column_width(ui: &egui::Ui) -> f32 {
    let words = [
        t!("job-active"),
        t!("job-check"),
        t!("job-unpack"),
        t!("job-wait"),
        t!("job-retry"),
        t!("job-failed"),
        t!("job-done"),
        t!("job-cancelled"),
    ];
    let widest = words
        .into_iter()
        .map(|w| {
            ui.painter()
                .layout_no_wrap(w, theme::bold(13.0), Color32::WHITE)
                .size()
                .x
        })
        .fold(0.0, f32::max);
    (widest + 18.0).max(86.0)
}

/// Draws one queue line; true if its cancel button was clicked.
fn queue_row(ui: &mut egui::Ui, job: &Job, route: &str, warn: Option<&str>) -> bool {
    let (rect, resp) =
        ui.allocate_exact_size(vec2(ui.available_width(), QUEUE_ROW_H), Sense::hover());
    match &job.check {
        Check::Passed(how) => {
            resp.on_hover_text(t!("job-checked", how = how.clone()));
        }
        Check::Failed(why) => {
            resp.on_hover_text(t!("job-checksum-failed", why = why.clone()));
        }
        Check::NotYet | Check::Unlisted => {}
    }
    let painter = ui.painter();
    let font = theme::font(13.0);
    let label = state_label(&job.state);
    let (fg, bar) = match &job.state {
        JobState::Active { .. } => (theme::p().green, theme::p().green),
        JobState::Verifying { .. } | JobState::Extracting { .. } => {
            (theme::p().bright, theme::p().bright)
        }
        JobState::Waiting => (theme::p().green, theme::p().green),
        JobState::Retrying { .. } => (theme::p().amber, theme::p().amber),
        JobState::Failed(_) => (theme::p().orange, theme::p().orange),
        JobState::Done(_) | JobState::Cancelled => (theme::p().dim, theme::p().dim),
    };
    let (pct, info) = match &job.state {
        JobState::Active { .. } if job.is_dir => (0.0, t!("job-listing")),
        JobState::Verifying { done, total } => {
            let pct = if *total > 0 {
                *done as f32 / *total as f32
            } else {
                0.0
            };
            (pct, t!("job-checking"))
        }
        JobState::Extracting { done, total } => {
            let pct = if *total > 0 {
                *done as f32 / *total as f32
            } else {
                0.0
            };
            let info = if *total > 0 {
                t!("job-unpacking-size", size = theme::size(*total))
            } else {
                t!("job-unpacking")
            };
            (pct, info)
        }
        JobState::Active {
            done,
            total,
            rate,
            upload,
            ..
        } => {
            let pct = if *total > 0 {
                *done as f32 / *total as f32
            } else {
                0.0
            };
            let eta = if *rate > 1.0 && total > done {
                format!(
                    "  {}",
                    t!(
                        "job-eta",
                        time = theme::duration(((total - done) as f64 / rate) as u64)
                    )
                )
            } else {
                String::new()
            };
            let arrow = if *upload { "↑" } else { "↓" };
            (pct, format!("{arrow} {}{eta}", theme::rate(*rate)))
        }
        JobState::Waiting => (0.0, t!("job-queued")),
        JobState::Retrying {
            attempt, retry_at, ..
        } => {
            let secs = retry_at
                .duration_since(SystemTime::now())
                .map(|d| d.as_secs())
                .unwrap_or(0);
            let attempt: u32 = attempt + 1;
            (
                0.0,
                t!(
                    "job-attempt",
                    attempt = attempt,
                    max = larnax_core::engine::MAX_ATTEMPTS,
                    seconds = secs
                ),
            )
        }
        JobState::Failed(e) => (0.0, e.clone()),
        JobState::Done(_) if job.is_dir => (1.0, t!("job-folder-queued")),
        JobState::Done(bytes) => {
            let check = match &job.check {
                Check::Passed(how) => {
                    format!(" ✓ {}", how.split(' ').next().unwrap_or_default())
                }
                _ => String::new(),
            };
            (
                1.0,
                format!("{}{check}", t!("job-done-size", size = theme::size(*bytes))),
            )
        }
        JobState::Cancelled => (0.0, t!("job-cancelled-info")),
    };

    let x = rect.left();
    let cy = rect.center().y;
    let info_w = 190.0;
    let pct_w = 48.0;
    let bar_w = (rect.width() * 0.22).clamp(80.0, 220.0);
    let cancel_w = 24.0;
    let info_x = rect.right() - cancel_w - 8.0 - info_w;
    let pct_x = info_x - 14.0;
    let bar_r = Rect::from_min_size(
        Pos2::new(pct_x - pct_w - 14.0 - bar_w, cy - 5.0),
        vec2(bar_w, 10.0),
    );
    let state_w = state_column_width(ui);
    let name_r = Rect::from_min_max(
        Pos2::new(x + state_w, rect.top()),
        Pos2::new(bar_r.left() - 14.0, rect.bottom()),
    );

    painter.text(
        Pos2::new(x, cy),
        Align2::LEFT_CENTER,
        label,
        theme::bold(13.0),
        fg,
    );
    let name = route.to_string();
    let drawn = painter.with_clip_rect(name_r).text(
        Pos2::new(name_r.left(), cy),
        Align2::LEFT_CENTER,
        name,
        font.clone(),
        fg,
    );
    if let Some(warn) = warn {
        painter.with_clip_rect(name_r).text(
            Pos2::new(drawn.right(), cy),
            Align2::LEFT_CENTER,
            warn,
            font.clone(),
            theme::p().amber,
        );
    }
    painter.rect_filled(bar_r, 0.0, theme::p().bg);
    painter.rect_stroke(
        bar_r,
        0.0,
        Stroke::new(1.0, theme::p().line),
        StrokeKind::Inside,
    );
    if pct > 0.0 {
        let fill = Rect::from_min_size(
            bar_r.min,
            vec2(bar_r.width() * pct.min(1.0), bar_r.height()),
        );
        painter.rect_filled(fill, 0.0, bar);
    }
    painter.text(
        Pos2::new(pct_x, cy),
        Align2::RIGHT_CENTER,
        format!("{}%", (pct * 100.0) as u32),
        font.clone(),
        fg,
    );
    let info_r = Rect::from_min_size(Pos2::new(info_x, rect.top()), vec2(info_w, rect.height()));
    let info_color = match job.state {
        JobState::Failed(_) => theme::p().orange,
        JobState::Retrying { .. } => theme::p().amber,
        _ => theme::p().mid,
    };
    painter.with_clip_rect(info_r).text(
        Pos2::new(info_x, cy),
        Align2::LEFT_CENTER,
        info,
        font,
        info_color,
    );

    if job.state.is_finished() {
        return false;
    }
    let cancel_r = Rect::from_min_size(
        Pos2::new(rect.right() - cancel_w, rect.top()),
        vec2(cancel_w, rect.height()),
    );
    let resp = ui
        .interact(cancel_r, Id::unique(("cancel", job.id)), Sense::click())
        .on_hover_text(t!("queue-cancel"));
    painter.text(
        cancel_r.center(),
        Align2::CENTER_CENTER,
        "✕",
        theme::font(13.0),
        if resp.hovered() {
            theme::p().orange
        } else {
            theme::p().dim
        },
    );
    if let JobState::Retrying { error, .. } | JobState::Failed(error) = &job.state {
        ui.interact(name_r, Id::unique(("err", job.id)), Sense::hover())
            .on_hover_text(error);
    }
    resp.clicked()
}

fn paint_overlay(
    painter: &egui::Painter,
    screen: Rect,
    o: &mut Overlay,
    motion: &MotionPolicy,
    now: f64,
) {
    painter.rect_filled(screen, 0.0, theme::p().bg);
    if motion.rain {
        o.rain.paint(painter, screen, 0.8 * motion.strength);
    }
    let c = screen.center();
    let block = Rect::from_center_size(c, vec2(screen.width().min(760.0), 300.0));
    painter.rect_filled(block.expand(16.0), 0.0, theme::p().bg.gamma_multiply(0.9));
    painter.rect_stroke(
        block.expand(16.0),
        0.0,
        Stroke::new(
            1.0,
            if o.failed {
                theme::p().amber
            } else {
                theme::p().xbox
            },
        ),
        StrokeKind::Inside,
    );
    let title = "L A R N A X";
    let title_text = if motion.effects {
        rain::decode(title, (now / 1.2) as f32)
    } else {
        title.to_string()
    };
    painter.text(
        Pos2::new(c.x, block.top() + 20.0),
        Align2::CENTER_CENTER,
        title_text,
        theme::bold(40.0),
        theme::p().bright,
    );
    painter.text(
        Pos2::new(c.x, block.top() + 58.0),
        Align2::CENTER_CENTER,
        t!("connect-motto").to_uppercase(),
        theme::font(13.0),
        theme::p().dim,
    );
    let shown = o.lines.len().saturating_sub(8);
    let mut y = block.top() + 96.0;
    let n = o.lines.len();
    for (k, (text, at, warn)) in o.lines[shown..].iter().enumerate() {
        let progress = if motion.effects {
            ((now - at) / LINE_DECODE_SECS) as f32
        } else {
            1.0
        };
        let cursor = if shown + k == n - 1 && (now * 2.0) as i64 % 2 == 0 {
            " █"
        } else {
            ""
        };
        painter.text(
            Pos2::new(block.left() + 8.0, y),
            Align2::LEFT_TOP,
            format!("> {}{cursor}", rain::decode(text, progress)),
            theme::font(13.0),
            if *warn {
                theme::p().amber
            } else {
                theme::p().green
            },
        );
        y += 20.0;
    }
    let hint = if o.failed {
        t!("connect-hint-failed")
    } else {
        t!("connect-hint")
    }
    .to_uppercase();
    painter.text(
        Pos2::new(c.x, block.bottom()),
        Align2::CENTER_BOTTOM,
        hint,
        theme::font(11.0),
        theme::p().dim,
    );
}

pub(crate) fn title(ui: &mut egui::Ui, text: &str) {
    ui.label(
        RichText::new(text)
            .font(theme::bold(16.0))
            .color(theme::p().bright),
    );
    ui.add_space(6.0);
}

fn buttons(ui: &mut egui::Ui, ok: &str, cancel: &str) -> (bool, bool) {
    ui.add_space(10.0);
    let mut r = (false, false);
    ui.horizontal(|ui| {
        r.0 = ui.button(ok).clicked();
        r.1 = ui.button(cancel).clicked();
    });
    r
}

/// The first bytes of a local file, if it can be read.
fn read_local_head(path: &str) -> Option<Vec<u8>> {
    use std::io::Read;
    let mut data = Vec::with_capacity(xbe::HEAD_BYTES);
    std::fs::File::open(path)
        .ok()?
        .take(xbe::HEAD_BYTES as u64)
        .read_to_end(&mut data)
        .ok()?;
    Some(data)
}

/// A run of bytes from a local file, if it can be read.
fn read_local_range(path: &str, span: xbe::Span) -> Option<Vec<u8>> {
    use std::io::{Read, Seek, SeekFrom};
    let mut file = std::fs::File::open(path).ok()?;
    file.seek(SeekFrom::Start(span.offset)).ok()?;
    let mut data = Vec::with_capacity(span.len as usize);
    file.take(span.len as u64).read_to_end(&mut data).ok()?;
    Some(data)
}

/// The SCAN LAN button and its results in the add-server form. Picking a
/// result fills the form in; nothing is saved until SAVE.
fn scan_section(ui: &mut egui::Ui, form: &mut ServerForm) -> Option<ServerAction> {
    let mut action = None;
    let small = theme::font(12.0);
    ui.horizontal(|ui| {
        let running = matches!(form.scan, Some(Scan::Running));
        if ui
            .add_enabled(!running, egui::Button::new(t!("scan-button")))
            .on_hover_text(t!("scan-tooltip"))
            .clicked()
        {
            action = Some(ServerAction::Scan);
        }
        let note = match &form.scan {
            None => t!("scan-idle"),
            Some(Scan::Running) => t!("scan-running"),
            Some(Scan::Done(f)) if f.is_empty() => t!("scan-none"),
            Some(Scan::Done(f)) => t!("scan-found", n = f.len()),
            Some(Scan::Failed(e)) => format!("⚠ {e}"),
        };
        ui.label(
            RichText::new(note)
                .color(theme::p().dim)
                .font(small.clone()),
        );
    });
    let mut pick = None;
    if let Some(Scan::Done(found)) = &form.scan
        && !found.is_empty()
    {
        ScrollArea::vertical()
            .id_salt("scan-results")
            .max_height(140.0)
            .show(ui, |ui| {
                for f in found {
                    let tag = if f.xbox { "XBOX " } else { "FTP  " };
                    let text = format!("{tag} {:<15}  {}", f.ip, f.greeting);
                    let color = if f.xbox {
                        theme::p().bright
                    } else {
                        theme::p().mid
                    };
                    let host = f.ip.to_string();
                    let chosen = form.host == host;
                    if ui
                        .selectable_label(
                            chosen,
                            RichText::new(text).color(color).font(small.clone()),
                        )
                        .clicked()
                    {
                        pick = Some(f.clone());
                    }
                }
            });
    }
    if let Some(f) = pick {
        form.host = f.ip.to_string();
        form.port = f.port.to_string();
        form.fatx = f.xbox;
        if form.name.trim().is_empty() || form.name == t!("server-default-name") {
            form.name = if f.xbox {
                t!("server-default-name")
            } else {
                String::new()
            };
        }
        if f.xbox && form.user.trim().is_empty() {
            form.user = "xbox".into();
            form.password = "xbox".into();
        }
    }
    action
}

/// Whether an Xbox FTP path is on a system drive (C, X, Y or Z), where
/// deleting the wrong file can stop the Xbox from starting.
fn xbox_system_path(path: &str) -> bool {
    let Some(rest) = path.strip_prefix('/') else {
        return false;
    };
    let mut chars = rest.chars();
    let Some(drive) = chars.next() else {
        return false;
    };
    if !matches!(drive.to_ascii_uppercase(), 'C' | 'X' | 'Y' | 'Z') {
        return false;
    }
    let tail = chars.as_str();
    let tail = tail.strip_prefix(':').unwrap_or(tail);
    tail.is_empty() || tail.starts_with('/')
}

#[cfg(test)]
mod system_path_tests {
    use super::xbox_system_path;

    #[test]
    fn system_drives_match() {
        for p in [
            "/C",
            "/c/",
            "/C:",
            "/C:/xboxdashdata",
            "/X/",
            "/y:",
            "/Z/temp",
        ] {
            assert!(xbox_system_path(p), "{p}");
        }
    }

    #[test]
    fn other_paths_do_not() {
        for p in [
            "/",
            "",
            "/E",
            "/E:/Games",
            "/F/",
            "/Cache",
            "/C::",
            "C/",
            "/XBMC",
        ] {
            assert!(!xbox_system_path(p), "{p}");
        }
    }
}

#[cfg(test)]
mod key_width_tests {
    use super::key_widths;

    #[test]
    fn spare_room_is_shared_evenly() {
        assert_eq!(key_widths(&[10.0, 20.0], 40.0), vec![15.0, 25.0]);
    }

    #[test]
    fn when_short_the_longest_give_way() {
        let w = key_widths(&[10.0, 50.0, 60.0], 90.0);
        assert_eq!(w[0], 10.0);
        assert!((w.iter().sum::<f32>() - 90.0).abs() < 1e-3);
        assert_eq!(w[1], w[2]);
    }
}
