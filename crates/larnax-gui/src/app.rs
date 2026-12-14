//! The main window: header, two panes, queue and log, function-key bar,
//! the connect screen, and the dialogs.

use std::collections::{BTreeMap, HashMap, VecDeque};
use std::path::PathBuf;
use std::sync::mpsc;
use std::time::{Duration, Instant, SystemTime};

use eframe::egui::{
    self, Align, Align2, Color32, Frame, Id, Key, Layout, Margin, Modifiers, Order, Panel, Pos2,
    Rect, RichText, ScrollArea, Sense, Stroke, StrokeKind, vec2,
};
use larnax_core::engine::{Engine, EngineConfig, Event, Job, JobId, JobState, LaneStatus};
use larnax_core::ftp::{self, Entry};
use larnax_core::{HandshakeOptions, IrcEvent};

use crate::pane::{self, Endpoint, Item, Pane, PaneAction, Row};
use crate::rain::{self, Motion, MotionPolicy, Rain};
use crate::settings::{PaneSettings, Settings};
use crate::theme;

const LOG_CAP: usize = 2000;
const QUEUE_ROW_H: f32 = 20.0;
const REVEAL_SECS: f64 = 0.9;
const LINE_DECODE_SECS: f64 = 0.5;

enum Msg {
    Engine(Event),
    Listed {
        pane: usize,
        path: String,
        result: Result<Vec<Entry>, String>,
    },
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
    Setup,
}

#[derive(Clone, Copy)]
enum Cmd {
    SwitchPane,
    Rename,
    Copy,
    MkDir,
    Delete,
    Filter,
    Log,
    Setup,
    Quit,
}

const KEYS: [(&str, &str, Cmd); 9] = [
    ("TAB", "Pane", Cmd::SwitchPane),
    ("F2", "Rename", Cmd::Rename),
    ("F5", "Copy", Cmd::Copy),
    ("F7", "MkDir", Cmd::MkDir),
    ("F8", "Delete", Cmd::Delete),
    ("^F", "Filter", Cmd::Filter),
    ("^L", "Log", Cmd::Log),
    ("F9", "Setup", Cmd::Setup),
    ("F10", "Quit", Cmd::Quit),
];

pub struct App {
    rt: tokio::runtime::Runtime,
    engine: Engine,
    tx: mpsc::Sender<Msg>,
    rx: mpsc::Receiver<Msg>,
    ctx: egui::Context,
    settings: Settings,
    system_reduce: bool,
    panes: [Pane; 2],
    active: usize,
    jobs: BTreeMap<JobId, Job>,
    lanes: Vec<LaneStatus>,
    paused: bool,
    log: VecDeque<LogLine>,
    xbins_cache: HashMap<String, (Vec<Row>, Instant)>,
    header_rain: Rain,
    header_glitch_until: f64,
    overlay: Option<Overlay>,
    dialog: Option<Dialog>,
    dialog_focus: bool,
    started: bool,
    offline: bool,
    /// Tab was pressed this frame (taken out before egui's focus moves see it).
    tab: bool,
}

impl App {
    pub fn new(cc: &eframe::CreationContext<'_>) -> Self {
        theme::install(&cc.egui_ctx);
        let settings = Settings::load();
        let rt = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(2)
            .enable_all()
            .build()
            .expect("tokio runtime");
        let (tx, rx) = mpsc::channel();
        // LARNAX_OFFLINE=1: no IRC servers (so no bot requests), the queue
        // kept in memory, and settings not saved. For working on the UI.
        let offline = std::env::var_os("LARNAX_OFFLINE").is_some();
        let (engine, mut events) = {
            let _guard = rt.enter();
            let mut config = EngineConfig {
                lanes: settings.lanes,
                handshake: HandshakeOptions::default(),
                ..EngineConfig::default()
            };
            if offline {
                config.handshake.servers.clear();
                config.queue_file = None;
            }
            Engine::start(config)
        };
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

        let make =
            |p: &PaneSettings| Pane::new(p.endpoint, p.xbins_path.clone(), p.local_path.clone());
        let panes = [make(&settings.panes[0]), make(&settings.panes[1])];
        let wants_xbins = panes.iter().any(|p| p.endpoint == Endpoint::Xbins);
        let overlay = wants_xbins.then(|| Overlay {
            rain: Rain::new(16.0),
            lines: vec![
                ("TEAM MADMEN // LARNAX v0.1".into(), 0.0, false),
                ("REACHING EFNET FOR AN XBINS LOGIN".into(), 0.0, false),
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
            system_reduce: rain::system_reduce_motion(),
            panes,
            active: 0,
            jobs: BTreeMap::new(),
            lanes: Vec::new(),
            paused: false,
            log: VecDeque::new(),
            xbins_cache: HashMap::new(),
            header_rain: Rain::new(14.0),
            header_glitch_until: f64::NEG_INFINITY,
            overlay,
            dialog: None,
            dialog_focus: false,
            started: false,
            offline,
            tab: false,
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
            }
        }
    }

    fn glitch(&mut self) {
        self.header_glitch_until = self.now() + pane::GLITCH_SECS;
    }

    // ------------------------------------------------------------ listings

    fn list_xbins(&mut self, pane: usize, path: String, force: bool) {
        let now = self.now();
        if !force && let Some((rows, at)) = self.xbins_cache.get(&path) {
            let (rows, at) = (rows.clone(), *at);
            let p = &mut self.panes[pane];
            p.xbins_path = path;
            p.set_rows(rows, now);
            p.listed_at = Some(at);
            return;
        }
        self.panes[pane].loading = Some(path.clone());
        let engine = self.engine.clone();
        let tx = self.tx.clone();
        let ctx = self.ctx.clone();
        self.rt.spawn(async move {
            let result = engine.list(&path).await;
            let _ = tx.send(Msg::Listed { pane, path, result });
            ctx.request_repaint();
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

    /// Lists whatever the pane shows again, keeping the selection.
    fn refresh(&mut self, pane: usize) {
        let keep = self.selected_name(pane);
        self.panes[pane].pending_select = keep.clone();
        match self.panes[pane].endpoint {
            Endpoint::Xbins => {
                let path = self.panes[pane].xbins_path.clone();
                self.list_xbins(pane, path, true);
            }
            Endpoint::Local => {
                let dir = self.panes[pane].local_path.clone();
                self.load_local(pane, dir, keep);
            }
        }
    }

    fn selected_name(&self, pane: usize) -> Option<String> {
        match self.panes[pane].selected_item() {
            Some(Item::Row(i)) => Some(self.panes[pane].rows[i].name.clone()),
            _ => None,
        }
    }

    fn show_endpoint(&mut self, pane: usize, endpoint: Endpoint) {
        self.panes[pane].endpoint = endpoint;
        self.panes[pane].marked.clear();
        self.panes[pane].filter.clear();
        self.panes[pane].error = None;
        self.panes[pane].loading = None;
        match endpoint {
            Endpoint::Xbins => {
                let path = self.panes[pane].xbins_path.clone();
                self.list_xbins(pane, path, false);
            }
            Endpoint::Local => {
                let dir = self.panes[pane].local_path.clone();
                self.load_local(pane, dir, None);
            }
        }
    }

    fn open(&mut self, pane: usize, item: Item) {
        let p = &self.panes[pane];
        match (p.endpoint, item) {
            (Endpoint::Xbins, Item::Up) => {
                let (parent, name) = pane::xbins_parent(&p.xbins_path);
                self.panes[pane].pending_select = name;
                self.list_xbins(pane, parent, false);
            }
            (Endpoint::Local, Item::Up) => {
                if let Some(dir) = p.local_path.clone() {
                    let (parent, name) = pane::local_parent(&dir);
                    self.load_local(pane, parent, name);
                }
            }
            (endpoint, Item::Row(i)) => {
                let row = p.rows[i].clone();
                if !row.is_dir {
                    let hint = if endpoint == Endpoint::Xbins {
                        "F5 copies it to the other pane"
                    } else {
                        "files open from your file manager for now"
                    };
                    self.log("UI", format!("{}: {hint}", row.name), false);
                    return;
                }
                match endpoint {
                    Endpoint::Xbins => {
                        let path = ftp::join(&p.xbins_path, &row.name);
                        self.list_xbins(pane, path, false);
                    }
                    Endpoint::Local => {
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
                Msg::Listed { pane, path, result } => self.listed(pane, path, result),
            }
        }
    }

    fn listed(&mut self, pane: usize, path: String, result: Result<Vec<Entry>, String>) {
        let now = self.now();
        let waiting = self.panes[pane].endpoint == Endpoint::Xbins
            && self.panes[pane].loading.as_deref() == Some(path.as_str());
        match result {
            Ok(entries) => {
                let rows: Vec<Row> = entries.iter().filter_map(Row::from_entry).collect();
                self.xbins_cache
                    .insert(path.clone(), (rows.clone(), Instant::now()));
                if waiting {
                    let p = &mut self.panes[pane];
                    p.xbins_path = path;
                    p.set_rows(rows, now);
                }
                if let Some(o) = &mut self.overlay
                    && o.reveal_start.is_none()
                {
                    o.lines.push(("THE CHEST IS OPEN".into(), now, false));
                    o.reveal_start = Some(now + 0.4);
                }
            }
            Err(e) => {
                self.log("FTP", format!("listing {path}: {e}"), true);
                self.overlay_line(format!("LISTING FAILED: {e}"), true);
                self.glitch();
                if waiting {
                    self.panes[pane].fail(e, now);
                }
            }
        }
    }

    fn engine_event(&mut self, e: Event) {
        match e {
            Event::Job(job) => self.job_event(job),
            Event::Removed(id) => {
                self.jobs.remove(&id);
            }
            Event::Paused(p) => self.paused = p,
            Event::Lane { lane, status } => {
                if self.lanes.len() <= lane {
                    self.lanes.resize(lane + 1, LaneStatus::Off);
                }
                match &status {
                    LaneStatus::Off => self.log("FTP", format!("lane {lane} closed"), false),
                    LaneStatus::Connecting => self.log(
                        "IRC",
                        format!("lane {lane}: asking the bot for a login"),
                        false,
                    ),
                    LaneStatus::Online { user } => {
                        self.log("FTP", format!("lane {lane} online as {user}"), false);
                        self.overlay_line(format!("LOGGED IN AS {user}"), false);
                    }
                    LaneStatus::Error(err) => {
                        self.log("FTP", format!("lane {lane}: {err}"), true);
                        self.overlay_line(format!("CONNECT FAILED: {err}"), true);
                        self.glitch();
                    }
                }
                self.lanes[lane] = status;
            }
            Event::Irc { lane, event } => self.irc_event(lane, event),
        }
    }

    fn irc_event(&mut self, lane: usize, event: IrcEvent) {
        let (line, warn) = match event {
            IrcEvent::Connecting { server } => (format!("dialing {server}"), false),
            IrcEvent::Connected { server, after } => (
                format!("{server} answered ({:.1}s)", after.as_secs_f64()),
                false,
            ),
            IrcEvent::Registered { server, nick } => {
                (format!("registered on {server} as {nick}"), false)
            }
            IrcEvent::Joined { server } => (format!("joined #xbins on {server}"), false),
            IrcEvent::AskedForLogin { server } => {
                (format!("asked the bot for a login on {server}"), false)
            }
            IrcEvent::Failed { server, reason } => (format!("{server}: {reason}"), true),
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
            self.overlay_line(line.to_uppercase(), false);
        }
    }

    fn job_event(&mut self, job: Job) {
        let before = self
            .jobs
            .get(&job.id)
            .map(|j| std::mem::discriminant(&j.state));
        let changed = before != Some(std::mem::discriminant(&job.state));
        if changed {
            let name = job_name(&job);
            match &job.state {
                JobState::Done(bytes) if !job.is_dir => {
                    self.log(
                        "FTP",
                        format!("done {name} ({})", theme::size(*bytes)),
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
            if matches!(job.state, JobState::Done(_))
                && let Some(parent) = job.local.parent()
            {
                for i in 0..2 {
                    if self.panes[i].local_dir().as_deref() == Some(parent) {
                        self.refresh(i);
                    }
                }
            }
        }
        self.jobs.insert(job.id, job);
    }

    // ------------------------------------------------------------ commands

    fn run(&mut self, cmd: Cmd) {
        let a = self.active;
        match cmd {
            Cmd::SwitchPane => self.active = 1 - self.active,
            Cmd::Filter => self.panes[a].focus_filter = true,
            Cmd::Log => self.settings.show_log = !self.settings.show_log,
            Cmd::Setup => self.open_dialog(Dialog::Setup),
            Cmd::Quit => self.ctx.send_viewport_cmd(egui::ViewportCommand::Close),
            Cmd::Copy => self.copy(),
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
            Endpoint::Xbins => Some("Xbins is read-only"),
            Endpoint::Local if p.local_dir().is_none() => Some("pick a folder first"),
            Endpoint::Local => None,
        };
        if let Some(why) = why {
            self.log("UI", why, true);
            self.panes[pane].glitch(now);
            return false;
        }
        true
    }

    fn copy(&mut self) {
        let (src, dst) = (self.active, 1 - self.active);
        let now = self.now();
        let targets = self.panes[src].targets();
        if targets.is_empty() {
            return;
        }
        let problem = match (self.panes[src].endpoint, self.panes[dst].endpoint) {
            (_, Endpoint::Xbins) => Some("Xbins is read-only".to_string()),
            (Endpoint::Local, Endpoint::Local) => {
                Some("copying between local folders isn't in Larnax yet".into())
            }
            (Endpoint::Xbins, Endpoint::Local) if self.panes[dst].local_dir().is_none() => {
                Some("open a folder in the other pane first".into())
            }
            _ => None,
        };
        if let Some(problem) = problem {
            self.log("UI", problem, true);
            self.panes[src].glitch(now);
            return;
        }
        let dest = self.panes[dst].local_dir().expect("checked above");
        let base = self.panes[src].xbins_path.clone();
        for r in &targets {
            self.engine
                .enqueue(&ftp::join(&base, &r.name), r.is_dir, r.size, &dest);
        }
        let n = targets.len();
        self.log(
            "UI",
            format!(
                "queued {n} item{} → {}",
                if n == 1 { "" } else { "s" },
                dest.display()
            ),
            false,
        );
        self.panes[src].marked.clear();
    }

    fn mkdir(&mut self, pane: usize, name: &str) {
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
            } else if retry {
                if let Some(o) = &mut self.overlay {
                    o.failed = false;
                }
                self.overlay_line("RETRYING", false);
                for i in 0..2 {
                    if self.panes[i].endpoint == Endpoint::Xbins {
                        let path = self.panes[i].xbins_path.clone();
                        self.list_xbins(i, path, true);
                    }
                }
            }
            return;
        }

        let typing = self.ctx.egui_wants_keyboard_input();
        let mut cmds = Vec::new();
        let mut nav: Vec<Key> = Vec::new();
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
            if i.consume_key(Modifiers::COMMAND, Key::F) {
                cmds.push(Cmd::Filter);
            }
            if i.consume_key(Modifiers::COMMAND, Key::L) {
                cmds.push(Cmd::Log);
            }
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
        painter.rect_filled(rect, 0.0, theme::BG);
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
            .layout_no_wrap(title.into(), title_font.clone(), theme::BRIGHT)
            .size()
            .x;
        let sub = "v0.1 // TEAM MADMEN";
        let sub_w = painter
            .layout_no_wrap(sub.into(), theme::font(13.0), theme::DIM)
            .size()
            .x;
        let tbox = Rect::from_min_size(
            Pos2::new(left.x, left.y - 18.0),
            vec2(title_w + sub_w + 44.0, 36.0),
        );
        painter.rect_filled(tbox, 0.0, theme::BG.gamma_multiply(0.85));
        painter.rect_stroke(tbox, 0.0, Stroke::new(1.0, theme::LINE), StrokeKind::Inside);
        let glow = theme::GREEN.gamma_multiply(0.25);
        for d in [
            vec2(-1.0, 0.0),
            vec2(1.0, 0.0),
            vec2(0.0, -1.0),
            vec2(0.0, 1.0),
        ] {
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
                theme::AMBER
            } else {
                theme::BRIGHT
            },
        );
        painter.text(
            Pos2::new(tbox.left() + 30.0 + title_w, tbox.center().y + 2.0),
            Align2::LEFT_CENTER,
            sub,
            theme::font(13.0),
            theme::DIM,
        );

        // Status box.
        let (dot, state, color) = self.xbins_state(now);
        let active = self
            .jobs
            .values()
            .filter(|j| matches!(j.state, JobState::Active { .. }))
            .count();
        let open = self
            .jobs
            .values()
            .filter(|j| !j.state.is_finished() && !matches!(j.state, JobState::Failed(_)))
            .count();
        let parts = [
            (format!("{dot} {state}"), color),
            (format!("LANES {}", self.settings.lanes), theme::MID),
            (format!("▼ {}", theme::rate(rate)), theme::MID),
            (
                format!(
                    "Q {active}/{open}{}",
                    if self.paused { " PAUSED" } else { "" }
                ),
                if self.paused {
                    theme::AMBER
                } else {
                    theme::MID
                },
            ),
        ];
        let font = theme::font(13.0);
        let widths: Vec<f32> = parts
            .iter()
            .map(|(t, c)| painter.layout_no_wrap(t.clone(), font.clone(), *c).size().x)
            .collect();
        let total: f32 = widths.iter().sum::<f32>() + 20.0 * (parts.len() - 1) as f32 + 28.0;
        let sbox = Rect::from_min_size(
            Pos2::new(rect.right() - 20.0 - total, rect.center().y - 15.0),
            vec2(total, 30.0),
        );
        if sbox.left() > tbox.right() + 12.0 {
            painter.rect_filled(sbox, 0.0, theme::BG.gamma_multiply(0.85));
            painter.rect_stroke(sbox, 0.0, Stroke::new(1.0, theme::LINE), StrokeKind::Inside);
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
            Stroke::new(1.0, theme::XBOX),
        );
    }

    fn xbins_state(&self, now: f64) -> (&'static str, &'static str, Color32) {
        if self
            .lanes
            .iter()
            .any(|l| matches!(l, LaneStatus::Online { .. }))
        {
            ("●", "XBINS ONLINE", theme::GREEN)
        } else if self.lanes.contains(&LaneStatus::Connecting) {
            let dot = if (now * 2.0) as i64 % 2 == 0 {
                "●"
            } else {
                "○"
            };
            (dot, "CONNECTING", theme::BRIGHT)
        } else if self.lanes.iter().any(|l| matches!(l, LaneStatus::Error(_))) {
            ("●", "XBINS ERROR", theme::AMBER)
        } else {
            ("○", "XBINS OFF", theme::DIM)
        }
    }

    fn panes_ui(&mut self, ui: &mut egui::Ui, motion: &MotionPolicy, dt: f32, now: f64) {
        let area = ui.max_rect();
        let gap = 12.0;
        let w = ((area.width() - gap) / 2.0).max(100.0);
        let mut actions: [Vec<PaneAction>; 2] = [Vec::new(), Vec::new()];
        for i in 0..2 {
            let rect = Rect::from_min_size(
                Pos2::new(area.left() + i as f32 * (w + gap), area.top()),
                vec2(w, area.height()),
            );
            let active = self.active == i;
            self.panes[i].show(ui, i, rect, active, motion, now, dt, &mut actions[i]);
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
                RichText::new("QUEUE")
                    .font(theme::bold(13.0))
                    .color(theme::GREEN),
            );
            ui.label(RichText::new(counts.summary()).color(theme::DIM));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let log_label = if self.settings.show_log {
                    "LOG ▾"
                } else {
                    "LOG ▸"
                };
                if ui.button(log_label).clicked() {
                    self.settings.show_log = !self.settings.show_log;
                }
                if ui
                    .add_enabled(counts.done > 0, egui::Button::new("CLEAR DONE"))
                    .clicked()
                {
                    self.engine.clear_finished();
                }
                if ui
                    .add_enabled(counts.failed > 0, egui::Button::new("RETRY FAILED"))
                    .clicked()
                {
                    self.engine.retry_failed();
                }
                let pause = if self.paused {
                    "RESUME ALL"
                } else {
                    "PAUSE ALL"
                };
                if ui.button(pause).clicked() {
                    self.engine.set_paused(!self.paused);
                }
            });
        });
        let sep = ui.cursor().top();
        ui.painter()
            .hline(ui.max_rect().x_range(), sep, Stroke::new(1.0, theme::LINE));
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
                ui.label(
                    RichText::new("  nothing queued · select something on Xbins and press F5")
                        .color(theme::DIM),
                );
                return;
            }
            ui.spacing_mut().item_spacing.y = 0.0;
            ScrollArea::vertical()
                .id_salt("queue")
                .auto_shrink([false, false])
                .show_rows(ui, QUEUE_ROW_H, jobs.len(), |ui, range| {
                    for id in &jobs[range] {
                        if let Some(job) = self.jobs.get(id)
                            && queue_row(ui, job)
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
            ui.painter()
                .hline(ui.max_rect().x_range(), top, Stroke::new(1.0, theme::LINE));
            let rect = Rect::from_min_max(Pos2::new(ui.max_rect().left(), top), ui.max_rect().max);
            ui.painter().rect_filled(rect, 0.0, theme::BG);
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
                                theme::GREEN,
                            );
                            continue;
                        };
                        painter.text(
                            Pos2::new(rect.left(), y),
                            Align2::LEFT_CENTER,
                            &l.time,
                            font.clone(),
                            theme::DIM,
                        );
                        painter.text(
                            Pos2::new(rect.left() + 76.0, y),
                            Align2::LEFT_CENTER,
                            l.src,
                            font.clone(),
                            theme::GREEN,
                        );
                        painter.text(
                            Pos2::new(rect.left() + 116.0, y),
                            Align2::LEFT_CENTER,
                            &l.msg,
                            font.clone(),
                            if l.warn { theme::AMBER } else { theme::MID },
                        );
                        resp.on_hover_text(&l.msg);
                    }
                });
        }
    }

    fn keybar(&mut self, ui: &mut egui::Ui) {
        let rect = ui.max_rect();
        let w = rect.width() / KEYS.len() as f32;
        let mut clicked = None;
        for (i, (k, label, cmd)) in KEYS.iter().enumerate() {
            let cell = Rect::from_min_size(
                Pos2::new(rect.left() + i as f32 * w, rect.top()),
                vec2(w, rect.height()),
            );
            let resp = ui.interact(cell, Id::unique(("key", i)), Sense::click());
            let painter = ui.painter();
            let kw = painter
                .layout_no_wrap(k.to_string(), theme::bold(13.0), theme::BG)
                .size()
                .x
                + 16.0;
            let key_rect = Rect::from_min_size(cell.min, vec2(kw, cell.height()));
            painter.rect_filled(
                key_rect,
                0.0,
                if resp.hovered() {
                    theme::GREEN
                } else {
                    theme::XBOX
                },
            );
            painter.text(
                key_rect.center(),
                Align2::CENTER_CENTER,
                k,
                theme::bold(13.0),
                theme::BG,
            );
            painter.with_clip_rect(cell).text(
                Pos2::new(key_rect.right() + 10.0, cell.center().y),
                Align2::LEFT_CENTER,
                label,
                theme::font(13.0),
                theme::BRIGHT,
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
        }
    }

    fn dialog_ui(&mut self, ctx: &egui::Context) {
        let Some(mut dialog) = self.dialog.take() else {
            return;
        };
        let focus = std::mem::take(&mut self.dialog_focus);
        let mut done = false;
        let mut apply = false;
        let frame = Frame::NONE
            .fill(theme::PANEL)
            .stroke(Stroke::new(1.0, theme::GREEN))
            .inner_margin(Margin::same(18));
        let resp = egui::Modal::new(Id::unique("dialog"))
            .frame(frame)
            .backdrop_color(Color32::from_black_alpha(170))
            .show(ctx, |ui| {
                ui.set_width(420.0);
                match &mut dialog {
                    Dialog::MkDir { name, .. } => {
                        title(ui, "MAKE FOLDER");
                        let r =
                            ui.add(egui::TextEdit::singleline(name).desired_width(f32::INFINITY));
                        if focus {
                            r.request_focus();
                        }
                        apply |= r.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
                        let (ok, cancel) = buttons(ui, "MAKE");
                        apply |= ok;
                        done |= cancel;
                    }
                    Dialog::Rename { from, to, .. } => {
                        title(ui, "RENAME");
                        ui.label(RichText::new(from.as_str()).color(theme::DIM));
                        let r = ui.add(egui::TextEdit::singleline(to).desired_width(f32::INFINITY));
                        if focus {
                            r.request_focus();
                        }
                        apply |= r.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
                        let (ok, cancel) = buttons(ui, "RENAME");
                        apply |= ok;
                        done |= cancel;
                    }
                    Dialog::Delete { names, .. } => {
                        title(ui, "DELETE");
                        let what = if names.len() == 1 {
                            names[0].clone()
                        } else {
                            format!("{} items", names.len())
                        };
                        ui.label(
                            RichText::new(format!(
                                "Delete {what}? Folders go with everything in them."
                            ))
                            .color(theme::AMBER),
                        );
                        apply |= ui.input(|i| i.key_pressed(Key::Enter));
                        let (ok, cancel) = buttons(ui, "DELETE");
                        apply |= ok;
                        done |= cancel;
                    }
                    Dialog::Setup => {
                        title(ui, "SETUP");
                        ui.label(RichText::new("MOTION").color(theme::DIM));
                        ui.horizontal(|ui| {
                            for m in Motion::ALL {
                                ui.selectable_value(&mut self.settings.motion, m, m.label());
                            }
                        });
                        if self.system_reduce {
                            ui.label(
                                RichText::new(
                                    "Windows has animations off, so the rain stays still.",
                                )
                                .color(theme::DIM)
                                .font(theme::font(12.0)),
                            );
                        }
                        ui.add_space(8.0);
                        ui.label(RichText::new("XBINS CONNECTIONS").color(theme::DIM));
                        ui.horizontal(|ui| {
                            for n in 1..=larnax_core::engine::MAX_LANES {
                                if ui
                                    .selectable_label(self.settings.lanes == n, n.to_string())
                                    .clicked()
                                    && self.settings.lanes != n
                                {
                                    self.settings.lanes = n;
                                    self.engine.set_lanes(n);
                                }
                            }
                        });
                        ui.label(
                            RichText::new(
                                "Each connection is a separate login from the Xbins bot. \
                                 With one, browsing pauses the download for a moment.",
                            )
                            .color(theme::DIM)
                            .font(theme::font(12.0)),
                        );
                        ui.add_space(8.0);
                        ui.checkbox(&mut self.settings.raw_irc, "Show raw IRC lines in the log");
                        ui.add_space(8.0);
                        if ui.button("CLOSE").clicked() {
                            done = true;
                        }
                    }
                }
            });
        if resp.should_close() {
            done = true;
        }
        if apply {
            done = self.apply_dialog(&dialog) || done;
        }
        if !done {
            self.dialog = Some(dialog);
        }
    }

    /// Carries out a dialog; false keeps it open (the name was bad).
    fn apply_dialog(&mut self, dialog: &Dialog) -> bool {
        let bad = |s: &str| {
            let s = s.trim();
            s.is_empty() || s == "." || s == ".." || s.contains(['/', '\\'])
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
            Dialog::Setup => {}
        }
        true
    }

    fn save_settings(&mut self) {
        if self.offline {
            return;
        }
        for i in 0..2 {
            let p = &self.panes[i];
            self.settings.panes[i] = PaneSettings {
                endpoint: p.endpoint,
                xbins_path: p.xbins_path.clone(),
                local_path: p.local_path.clone(),
            };
        }
        self.settings.save();
    }
}

impl eframe::App for App {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        if !self.started {
            self.started = true;
            for i in 0..2 {
                let e = self.panes[i].endpoint;
                self.show_endpoint(i, e);
            }
        }
        self.drain();
        self.keys();
        let motion = self.motion();
        let (now, dt) = ctx.input(|i| (i.time, i.stable_dt.min(0.1)));

        Panel::top("header")
            .exact_size(72.0)
            .frame(Frame::NONE.fill(theme::BG))
            .show(ui, |ui| self.header(ui, &motion, dt, now));
        Panel::bottom("keys")
            .exact_size(30.0)
            .frame(Frame::NONE.fill(theme::BAR))
            .show(ui, |ui| self.keybar(ui));
        let queue = Panel::bottom("queue")
            .resizable(true)
            .default_size(self.settings.queue_height)
            .size_range(90.0..=800.0)
            .frame(
                Frame::NONE
                    .fill(theme::PANEL)
                    .stroke(Stroke::new(1.0, theme::LINE))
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
            .frame(Frame::NONE.fill(theme::BG).inner_margin(Margin::same(12)))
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
    /// move keyboard focus between widgets instead).
    fn raw_input_hook(&mut self, _ctx: &egui::Context, raw: &mut egui::RawInput) {
        raw.events.retain(|e| match e {
            egui::Event::Key {
                key: Key::Tab,
                pressed,
                modifiers,
                ..
            } if modifiers.is_none() => {
                if *pressed && self.dialog.is_none() && self.overlay.is_none() {
                    self.tab = true;
                }
                false
            }
            _ => true,
        });
    }

    fn clear_color(&self, _visuals: &egui::Visuals) -> [f32; 4] {
        theme::BG.to_normalized_gamma_f32()
    }

    fn on_exit(&mut self) {
        self.save_settings();
        let engine = self.engine.clone();
        self.rt.block_on(async move {
            let _ = tokio::time::timeout(Duration::from_secs(3), engine.shutdown()).await;
        });
    }
}

// ---------------------------------------------------------------- helpers

fn job_name(job: &Job) -> String {
    job.remote
        .trim_end_matches('/')
        .rsplit('/')
        .next()
        .unwrap_or(&job.remote)
        .to_string()
}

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
                JobState::Active { .. } => c.active += 1,
                JobState::Waiting => c.waiting += 1,
                JobState::Retrying { .. } => c.retrying += 1,
                JobState::Failed(_) => c.failed += 1,
                JobState::Done(_) | JobState::Cancelled => c.done += 1,
            }
        }
        c
    }

    fn summary(&self) -> String {
        format!(
            "{} active · {} waiting · {} retrying · {} failed · {} done",
            self.active, self.waiting, self.retrying, self.failed, self.done
        )
    }
}

/// Draws one queue line; true if its cancel button was clicked.
fn queue_row(ui: &mut egui::Ui, job: &Job) -> bool {
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), QUEUE_ROW_H), Sense::hover());
    let painter = ui.painter();
    let font = theme::font(13.0);
    let (label, fg, bar) = match &job.state {
        JobState::Active { .. } => ("ACTIVE", theme::GREEN, theme::GREEN),
        JobState::Waiting => ("WAIT", theme::GREEN, theme::GREEN),
        JobState::Retrying { .. } => ("RETRY", theme::AMBER, theme::AMBER),
        JobState::Failed(_) => ("FAILED", theme::ORANGE, theme::ORANGE),
        JobState::Done(_) => ("DONE", theme::DIM, theme::DIM),
        JobState::Cancelled => ("CANCEL", theme::DIM, theme::DIM),
    };
    let (pct, info) = match &job.state {
        JobState::Active { .. } if job.is_dir => (0.0, "listing folder".to_string()),
        JobState::Active {
            done, total, rate, ..
        } => {
            let pct = if *total > 0 {
                *done as f32 / *total as f32
            } else {
                0.0
            };
            let eta = if *rate > 1.0 && total > done {
                format!(
                    "  ETA {}",
                    theme::duration(((total - done) as f64 / rate) as u64)
                )
            } else {
                String::new()
            };
            (pct, format!("{}{eta}", theme::rate(*rate)))
        }
        JobState::Waiting => (0.0, "queued".into()),
        JobState::Retrying {
            attempt, retry_at, ..
        } => {
            let secs = retry_at
                .duration_since(SystemTime::now())
                .map(|d| d.as_secs())
                .unwrap_or(0);
            (
                0.0,
                format!(
                    "attempt {}/{} in {secs}s",
                    attempt + 1,
                    larnax_core::engine::MAX_ATTEMPTS
                ),
            )
        }
        JobState::Failed(e) => (0.0, e.clone()),
        JobState::Done(_) if job.is_dir => (1.0, "folder queued".into()),
        JobState::Done(bytes) => (1.0, format!("done {}", theme::size(*bytes))),
        JobState::Cancelled => (0.0, "cancelled".into()),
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
    let name_r = Rect::from_min_max(
        Pos2::new(x + 86.0, rect.top()),
        Pos2::new(bar_r.left() - 14.0, rect.bottom()),
    );

    painter.text(
        Pos2::new(x, cy),
        Align2::LEFT_CENTER,
        label,
        theme::bold(13.0),
        fg,
    );
    let mut name = job.remote.trim_start_matches('/').to_string();
    if job.is_dir {
        name.push('/');
    }
    painter.with_clip_rect(name_r).text(
        Pos2::new(name_r.left(), cy),
        Align2::LEFT_CENTER,
        name,
        font.clone(),
        fg,
    );
    painter.rect_filled(bar_r, 0.0, theme::BG);
    painter.rect_stroke(
        bar_r,
        0.0,
        Stroke::new(1.0, theme::LINE),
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
        JobState::Failed(_) => theme::ORANGE,
        JobState::Retrying { .. } => theme::AMBER,
        _ => theme::MID,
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
        .on_hover_text("Cancel");
    painter.text(
        cancel_r.center(),
        Align2::CENTER_CENTER,
        "✕",
        theme::font(13.0),
        if resp.hovered() {
            theme::ORANGE
        } else {
            theme::DIM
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
    painter.rect_filled(screen, 0.0, theme::BG);
    if motion.rain {
        o.rain.paint(painter, screen, 0.8 * motion.strength);
    }
    let c = screen.center();
    let block = Rect::from_center_size(c, vec2(screen.width().min(760.0), 300.0));
    painter.rect_filled(block.expand(16.0), 0.0, theme::BG.gamma_multiply(0.9));
    painter.rect_stroke(
        block.expand(16.0),
        0.0,
        Stroke::new(1.0, if o.failed { theme::AMBER } else { theme::XBOX }),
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
        theme::BRIGHT,
    );
    painter.text(
        Pos2::new(c.x, block.top() + 58.0),
        Align2::CENTER_CENTER,
        "OPEN THE CHEST. EMBRACE THE MADNESS.",
        theme::font(13.0),
        theme::DIM,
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
            if *warn { theme::AMBER } else { theme::GREEN },
        );
        y += 20.0;
    }
    let hint = if o.failed {
        "R RETRY · ESC OR CLICK TO SKIP"
    } else {
        "ESC OR CLICK TO SKIP · THE CONNECTION CARRIES ON"
    };
    painter.text(
        Pos2::new(c.x, block.bottom()),
        Align2::CENTER_BOTTOM,
        hint,
        theme::font(11.0),
        theme::DIM,
    );
}

fn title(ui: &mut egui::Ui, text: &str) {
    ui.label(
        RichText::new(text)
            .font(theme::bold(16.0))
            .color(theme::BRIGHT),
    );
    ui.add_space(6.0);
}

fn buttons(ui: &mut egui::Ui, ok: &str) -> (bool, bool) {
    ui.add_space(10.0);
    let mut r = (false, false);
    ui.horizontal(|ui| {
        r.0 = ui.button(ok).clicked();
        r.1 = ui.button("CANCEL").clicked();
    });
    r
}
