//! The transfer engine: Xbins connections ("lanes"), the download queue,
//! retries, and browsing.
//!
//! Each Xbins login allows one FTP session, so every lane gets its own login
//! from the bot. Lane 0 always exists. Browsing uses any idle lane; if none
//! is idle, lane 0 pauses its download (keeping the `.part` file), lists the
//! folder, and the download resumes from where it stopped.
//!
//! The scheduler task owns all state. Lanes are tasks that do one piece of
//! work at a time and report back; nothing is shared but channels and the
//! per-download stop flags.

use std::collections::VecDeque;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant, SystemTime};

use serde::{Deserialize, Serialize};
use tokio::sync::{mpsc, oneshot};

use crate::ftp::{self, Entry, EntryKind, Outcome};
use crate::irc::{HandshakeOptions, IrcEvent};

/// The most Xbins connections a user can choose.
pub const MAX_LANES: usize = 3;
/// A job that fails this many times in a row is marked failed.
pub const MAX_ATTEMPTS: u32 = 5;
const KEEPALIVE: Duration = Duration::from_secs(45);
const PROGRESS_EVERY: Duration = Duration::from_millis(200);
const TICK: Duration = Duration::from_secs(1);

pub type JobId = u64;
type ListReply = oneshot::Sender<Result<Vec<Entry>, String>>;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum JobState {
    Waiting,
    Active {
        lane: usize,
        done: u64,
        total: u64,
        rate: f64,
    },
    Retrying {
        attempt: u32,
        error: String,
        retry_at: SystemTime,
    },
    Failed(String),
    Done(u64),
    Cancelled,
}

impl JobState {
    pub fn is_finished(&self) -> bool {
        matches!(self, JobState::Done(_) | JobState::Cancelled)
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Job {
    pub id: JobId,
    /// Path on Xbins.
    pub remote: String,
    /// Where it goes on this computer.
    pub local: PathBuf,
    pub is_dir: bool,
    /// Size from the listing (0 for folders).
    pub size: u64,
    pub state: JobState,
    /// Failed attempts in a row.
    pub attempts: u32,
}

#[derive(Clone, Debug, PartialEq)]
pub enum LaneStatus {
    Off,
    Connecting,
    Online { user: String },
    Error(String),
}

#[derive(Clone, Debug)]
pub enum Event {
    /// A job was added or changed.
    Job(Job),
    Removed(JobId),
    Lane {
        lane: usize,
        status: LaneStatus,
    },
    Irc {
        lane: usize,
        event: IrcEvent,
    },
    Paused(bool),
}

pub struct EngineConfig {
    /// Xbins connections, 1 to [`MAX_LANES`].
    pub lanes: usize,
    pub handshake: HandshakeOptions,
    /// Where the queue is saved between runs; `None` keeps it in memory.
    pub queue_file: Option<PathBuf>,
}

impl Default for EngineConfig {
    fn default() -> Self {
        Self {
            lanes: 1,
            handshake: HandshakeOptions::default(),
            queue_file: crate::config_dir().map(|d| d.join("queue.json")),
        }
    }
}

enum Command {
    List {
        path: String,
        reply: ListReply,
    },
    Enqueue {
        remote: String,
        is_dir: bool,
        size: u64,
        dest_dir: PathBuf,
    },
    Cancel(JobId),
    RetryFailed,
    ClearFinished,
    SetPaused(bool),
    SetLanes(usize),
    Shutdown(oneshot::Sender<()>),
}

/// A handle to the engine. Cheap to clone; the engine stops when
/// [`Engine::shutdown`] is called or every handle is dropped.
#[derive(Clone)]
pub struct Engine {
    tx: mpsc::UnboundedSender<Command>,
}

impl Engine {
    pub fn start(config: EngineConfig) -> (Engine, mpsc::UnboundedReceiver<Event>) {
        let (tx, rx) = mpsc::unbounded_channel();
        let (events_tx, events_rx) = mpsc::unbounded_channel();
        let (scheduler, reports) = Scheduler::new(config, events_tx);
        tokio::spawn(run_scheduler(scheduler, reports, rx));
        (Engine { tx }, events_rx)
    }

    /// Lists a folder on Xbins (connecting first if needed).
    pub async fn list(&self, path: &str) -> Result<Vec<Entry>, String> {
        let (reply, rx) = oneshot::channel();
        self.send(Command::List {
            path: path.to_string(),
            reply,
        });
        rx.await.unwrap_or_else(|_| Err("engine stopped".into()))
    }

    /// Queues a file or folder for download into `dest_dir`.
    pub fn enqueue(&self, remote: &str, is_dir: bool, size: u64, dest_dir: &Path) {
        self.send(Command::Enqueue {
            remote: remote.to_string(),
            is_dir,
            size,
            dest_dir: dest_dir.to_path_buf(),
        });
    }

    pub fn cancel(&self, id: JobId) {
        self.send(Command::Cancel(id));
    }
    pub fn retry_failed(&self) {
        self.send(Command::RetryFailed);
    }
    pub fn clear_finished(&self) {
        self.send(Command::ClearFinished);
    }
    pub fn set_paused(&self, paused: bool) {
        self.send(Command::SetPaused(paused));
    }
    pub fn set_lanes(&self, lanes: usize) {
        self.send(Command::SetLanes(lanes));
    }

    /// Stops everything, saving the queue. Unfinished downloads resume next time.
    pub async fn shutdown(&self) {
        let (done, rx) = oneshot::channel();
        self.send(Command::Shutdown(done));
        let _ = rx.await;
    }

    fn send(&self, cmd: Command) {
        let _ = self.tx.send(cmd);
    }
}

// ---------------------------------------------------------------- scheduler

enum Busy {
    List,
    Download { id: JobId, stop: Arc<AtomicBool> },
    Expand,
}

struct LaneSlot {
    /// `None` once the lane has been retired.
    tx: Option<mpsc::UnboundedSender<Work>>,
    busy: Option<Busy>,
    retiring: bool,
}

struct Scheduler {
    jobs: Vec<Job>,
    next_id: JobId,
    lanes: Vec<LaneSlot>,
    wanted_lanes: usize,
    lists: VecDeque<(String, ListReply)>,
    paused: bool,
    dirty: bool,
    events: mpsc::UnboundedSender<Event>,
    reports_tx: mpsc::UnboundedSender<Report>,
    handshake: HandshakeOptions,
    queue_file: Option<PathBuf>,
}

impl Scheduler {
    fn new(
        config: EngineConfig,
        events: mpsc::UnboundedSender<Event>,
    ) -> (Self, mpsc::UnboundedReceiver<Report>) {
        let (reports_tx, reports_rx) = mpsc::unbounded_channel();
        let jobs = config
            .queue_file
            .as_deref()
            .map(load_queue)
            .unwrap_or_default();
        let next_id = jobs.iter().map(|j| j.id).max().unwrap_or(0) + 1;
        let s = Self {
            jobs,
            next_id,
            lanes: Vec::new(),
            wanted_lanes: config.lanes.clamp(1, MAX_LANES),
            lists: VecDeque::new(),
            paused: false,
            dirty: false,
            events,
            reports_tx,
            handshake: config.handshake,
            queue_file: config.queue_file,
        };
        (s, reports_rx)
    }
}

async fn run_scheduler(
    mut s: Scheduler,
    mut reports: mpsc::UnboundedReceiver<Report>,
    mut commands: mpsc::UnboundedReceiver<Command>,
) {
    {
        for job in &s.jobs {
            let _ = s.events.send(Event::Job(job.clone()));
        }
        s.resize_lanes();
        s.dispatch();
        let mut tick = tokio::time::interval(TICK);
        loop {
            tokio::select! {
                cmd = commands.recv() => match cmd {
                    Some(Command::Shutdown(done)) => {
                        s.shutdown();
                        let _ = done.send(());
                        return;
                    }
                    Some(cmd) => s.command(cmd),
                    None => {
                        s.shutdown();
                        return;
                    }
                },
                Some(report) = reports.recv() => s.report(report),
                _ = tick.tick() => s.tick(),
            }
        }
    }
}

impl Scheduler {
    fn emit(&self, e: Event) {
        let _ = self.events.send(e);
    }

    fn emit_job(&mut self, idx: usize) {
        self.dirty = true;
        let _ = self.events.send(Event::Job(self.jobs[idx].clone()));
    }

    fn find(&self, id: JobId) -> Option<usize> {
        self.jobs.iter().position(|j| j.id == id)
    }

    fn new_job(&mut self, remote: String, local: PathBuf, is_dir: bool, size: u64) -> Job {
        let id = self.next_id;
        self.next_id += 1;
        Job {
            id,
            remote,
            local,
            is_dir,
            size,
            state: JobState::Waiting,
            attempts: 0,
        }
    }

    fn command(&mut self, cmd: Command) {
        match cmd {
            Command::List { path, reply } => self.lists.push_back((path, reply)),
            Command::Enqueue {
                remote,
                is_dir,
                size,
                dest_dir,
            } => {
                let name = remote
                    .trim_end_matches('/')
                    .rsplit('/')
                    .next()
                    .unwrap_or("download");
                let local = dest_dir.join(safe_local_name(name));
                let duplicate = self
                    .jobs
                    .iter()
                    .any(|j| j.remote == remote && j.local == local && !j.state.is_finished());
                if !duplicate {
                    let job = self.new_job(remote, local, is_dir, size);
                    self.jobs.push(job);
                    self.emit_job(self.jobs.len() - 1);
                }
            }
            Command::Cancel(id) => {
                if let Some(i) = self.find(id) {
                    if matches!(self.jobs[i].state, JobState::Done(_) | JobState::Cancelled) {
                        return;
                    }
                    let was_active = matches!(self.jobs[i].state, JobState::Active { .. });
                    self.jobs[i].state = JobState::Cancelled;
                    self.emit_job(i);
                    if was_active {
                        self.stop_download(|busy_id| busy_id == id);
                    } else if !self.jobs[i].is_dir {
                        let _ = std::fs::remove_file(ftp::part_path(&self.jobs[i].local));
                    }
                }
            }
            Command::RetryFailed => {
                for i in 0..self.jobs.len() {
                    if matches!(self.jobs[i].state, JobState::Failed(_)) {
                        self.jobs[i].state = JobState::Waiting;
                        self.jobs[i].attempts = 0;
                        self.emit_job(i);
                    }
                }
            }
            Command::ClearFinished => {
                let (gone, kept): (Vec<Job>, Vec<Job>) =
                    self.jobs.drain(..).partition(|j| j.state.is_finished());
                self.jobs = kept;
                for j in gone {
                    self.emit(Event::Removed(j.id));
                }
                self.dirty = true;
            }
            Command::SetPaused(paused) => {
                self.paused = paused;
                if paused {
                    self.stop_download(|_| true);
                }
                self.emit(Event::Paused(paused));
            }
            Command::SetLanes(n) => {
                self.wanted_lanes = n.clamp(1, MAX_LANES);
                self.resize_lanes();
            }
            Command::Shutdown(_) => unreachable!("handled in run"),
        }
        self.dispatch();
    }

    /// Sets the stop flag of every active download whose job id matches.
    fn stop_download(&self, which: impl Fn(JobId) -> bool) {
        for lane in &self.lanes {
            if let Some(Busy::Download { id, stop }) = &lane.busy
                && which(*id)
            {
                stop.store(true, Ordering::Relaxed);
            }
        }
    }

    fn resize_lanes(&mut self) {
        let live = |l: &LaneSlot| l.tx.is_some() && !l.retiring;
        // Grow: reuse retired slots first, then add new ones.
        while self.lanes.iter().filter(|l| live(l)).count() < self.wanted_lanes {
            let idx = match self.lanes.iter().position(|l| l.tx.is_none()) {
                Some(i) => i,
                None => {
                    self.lanes.push(LaneSlot {
                        tx: None,
                        busy: None,
                        retiring: false,
                    });
                    self.lanes.len() - 1
                }
            };
            if self.lanes[idx].retiring {
                self.lanes[idx].retiring = false;
                continue;
            }
            let (tx, rx) = mpsc::unbounded_channel();
            tokio::spawn(lane_task(
                idx,
                rx,
                self.reports_tx.clone(),
                self.handshake.clone(),
            ));
            self.lanes[idx] = LaneSlot {
                tx: Some(tx),
                busy: None,
                retiring: false,
            };
        }
        // Shrink from the end; lane 0 always stays.
        let mut excess = self
            .lanes
            .iter()
            .filter(|l| live(l))
            .count()
            .saturating_sub(self.wanted_lanes);
        for idx in (1..self.lanes.len()).rev() {
            if excess == 0 {
                break;
            }
            if live(&self.lanes[idx]) {
                self.lanes[idx].retiring = true;
                excess -= 1;
            }
        }
        self.retire_idle_lanes();
    }

    fn retire_idle_lanes(&mut self) {
        for idx in 0..self.lanes.len() {
            let lane = &mut self.lanes[idx];
            if lane.retiring && lane.busy.is_none() && lane.tx.is_some() {
                lane.tx = None; // ends the lane task, which quits its session
                lane.retiring = false;
                self.emit(Event::Lane {
                    lane: idx,
                    status: LaneStatus::Off,
                });
            } else if lane.retiring
                && let Some(Busy::Download { stop, .. }) = &lane.busy
            {
                stop.store(true, Ordering::Relaxed);
            }
        }
    }

    /// Hands out work to idle lanes: folder listings first, then the queue.
    fn dispatch(&mut self) {
        for idx in 0..self.lanes.len() {
            if self.lanes[idx].busy.is_some() || self.lanes[idx].retiring {
                continue;
            }
            let Some(tx) = self.lanes[idx].tx.clone() else {
                continue;
            };

            if let Some((path, reply)) = self.lists.pop_front() {
                self.lanes[idx].busy = Some(Busy::List);
                let _ = tx.send(Work::List { path, reply });
                continue;
            }
            if self.paused {
                continue;
            }
            let Some(i) = self.jobs.iter().position(|j| j.state == JobState::Waiting) else {
                continue;
            };
            let job = &mut self.jobs[i];
            job.state = JobState::Active {
                lane: idx,
                done: 0,
                total: job.size,
                rate: 0.0,
            };
            let work = if job.is_dir {
                self.lanes[idx].busy = Some(Busy::Expand);
                Work::Expand {
                    id: job.id,
                    remote: job.remote.clone(),
                }
            } else {
                let stop = Arc::new(AtomicBool::new(false));
                self.lanes[idx].busy = Some(Busy::Download {
                    id: job.id,
                    stop: stop.clone(),
                });
                Work::Download {
                    id: job.id,
                    remote: job.remote.clone(),
                    local: job.local.clone(),
                    stop,
                }
            };
            let _ = tx.send(work);
            self.emit_job(i);
        }
        // Someone is waiting to browse and every lane is busy: pause lane 0's
        // download so it can list the folder.
        if !self.lists.is_empty()
            && let Some(Busy::Download { stop, .. }) =
                self.lanes.first().and_then(|l| l.busy.as_ref())
        {
            stop.store(true, Ordering::Relaxed);
        }
    }

    fn report(&mut self, report: Report) {
        match report {
            Report::Status { lane, status } => self.emit(Event::Lane { lane, status }),
            Report::Irc { lane, event } => self.emit(Event::Irc { lane, event }),
            Report::Progress {
                id,
                lane,
                done,
                total,
                rate,
            } => {
                if let Some(i) = self.find(id)
                    && matches!(self.jobs[i].state, JobState::Active { .. })
                {
                    self.jobs[i].state = JobState::Active {
                        lane,
                        done,
                        total,
                        rate,
                    };
                    // Progress alone doesn't need saving.
                    let _ = self.events.send(Event::Job(self.jobs[i].clone()));
                }
            }
            Report::ListDone { lane } => self.lane_idle(lane),
            Report::Downloaded { lane, id, result } => {
                self.lane_idle(lane);
                let Some(i) = self.find(id) else { return };
                if self.jobs[i].state == JobState::Cancelled {
                    let _ = std::fs::remove_file(ftp::part_path(&self.jobs[i].local));
                    return;
                }
                match result {
                    Ok(Outcome::Complete(bytes)) => {
                        self.jobs[i].state = JobState::Done(bytes);
                        self.jobs[i].attempts = 0;
                        self.emit_job(i);
                    }
                    // Paused, preempted for browsing, or the lane is retiring.
                    Ok(Outcome::Stopped) => {
                        self.jobs[i].state = JobState::Waiting;
                        self.emit_job(i);
                    }
                    Err(error) => self.job_failed(i, error),
                }
            }
            Report::Expanded { lane, id, result } => {
                self.lane_idle(lane);
                let Some(i) = self.find(id) else { return };
                if self.jobs[i].state == JobState::Cancelled {
                    return;
                }
                match result {
                    Ok(entries) => {
                        let parent = self.jobs[i].clone();
                        let _ = std::fs::create_dir_all(&parent.local);
                        let children: Vec<Job> = entries
                            .into_iter()
                            .filter(|e| e.kind != EntryKind::Symlink)
                            .map(|e| {
                                let remote = ftp::join(&parent.remote, &e.name);
                                let local = parent.local.join(safe_local_name(&e.name));
                                self.new_job(remote, local, e.kind == EntryKind::Dir, e.size)
                            })
                            .collect();
                        // Announce the contents before marking the folder done,
                        // so nobody sees "all finished" in between.
                        let n = children.len();
                        self.jobs.splice(i + 1..i + 1, children);
                        for k in i + 1..i + 1 + n {
                            self.emit_job(k);
                        }
                        self.jobs[i].state = JobState::Done(0);
                        self.emit_job(i);
                    }
                    Err(error) => self.job_failed(i, error),
                }
            }
        }
        self.dispatch();
    }

    fn lane_idle(&mut self, lane: usize) {
        if let Some(slot) = self.lanes.get_mut(lane) {
            slot.busy = None;
        }
        self.retire_idle_lanes();
    }

    fn job_failed(&mut self, i: usize, error: String) {
        let job = &mut self.jobs[i];
        job.attempts += 1;
        job.state = if job.attempts >= MAX_ATTEMPTS {
            JobState::Failed(error)
        } else {
            JobState::Retrying {
                attempt: job.attempts,
                error,
                retry_at: SystemTime::now() + backoff(job.attempts),
            }
        };
        self.emit_job(i);
    }

    fn tick(&mut self) {
        let now = SystemTime::now();
        let mut changed = false;
        for i in 0..self.jobs.len() {
            if let JobState::Retrying { retry_at, .. } = self.jobs[i].state
                && retry_at <= now
            {
                self.jobs[i].state = JobState::Waiting;
                self.emit_job(i);
                changed = true;
            }
        }
        if changed {
            self.dispatch();
        }
        if self.dirty {
            self.save();
        }
    }

    fn save(&mut self) {
        self.dirty = false;
        if let Some(path) = &self.queue_file {
            save_queue(path, &self.jobs);
        }
    }

    fn shutdown(&mut self) {
        self.stop_download(|_| true);
        for lane in &mut self.lanes {
            lane.tx = None;
        }
        self.save();
    }
}

/// 5 s, 10 s, 20 s, 40 s, then 60 s.
fn backoff(attempt: u32) -> Duration {
    Duration::from_secs((5u64 << attempt.saturating_sub(1).min(4)).min(60))
}

/// Replaces characters Windows (and most file systems) can't store.
pub fn safe_local_name(name: &str) -> String {
    let cleaned: String = name
        .chars()
        .map(|c| {
            if matches!(c, '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*') || c.is_control() {
                '_'
            } else {
                c
            }
        })
        .collect();
    // Windows also refuses names ending in a dot or space.
    let trimmed = cleaned.trim_end_matches(['.', ' ']);
    if trimmed.is_empty() {
        "_".to_string()
    } else {
        trimmed.to_string()
    }
}

fn load_queue(path: &Path) -> Vec<Job> {
    let Ok(text) = std::fs::read_to_string(path) else {
        return Vec::new();
    };
    let mut jobs: Vec<Job> = serde_json::from_str(&text).unwrap_or_default();
    for job in &mut jobs {
        if matches!(
            job.state,
            JobState::Active { .. } | JobState::Retrying { .. }
        ) {
            job.state = JobState::Waiting;
        }
    }
    jobs
}

fn save_queue(path: &Path, jobs: &[Job]) {
    let keep: Vec<&Job> = jobs.iter().filter(|j| !j.state.is_finished()).collect();
    if let Some(dir) = path.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    if let Ok(text) = serde_json::to_string(&keep) {
        // Write then rename, so a crash never leaves half a file.
        let tmp = path.with_extension("json.tmp");
        if std::fs::write(&tmp, text).is_ok() {
            let _ = std::fs::rename(&tmp, path);
        }
    }
}

// --------------------------------------------------------------------- lanes

enum Work {
    List {
        path: String,
        reply: ListReply,
    },
    Download {
        id: JobId,
        remote: String,
        local: PathBuf,
        stop: Arc<AtomicBool>,
    },
    Expand {
        id: JobId,
        remote: String,
    },
}

enum Report {
    Status {
        lane: usize,
        status: LaneStatus,
    },
    Irc {
        lane: usize,
        event: IrcEvent,
    },
    Progress {
        id: JobId,
        lane: usize,
        done: u64,
        total: u64,
        rate: f64,
    },
    ListDone {
        lane: usize,
    },
    Downloaded {
        lane: usize,
        id: JobId,
        result: Result<Outcome, String>,
    },
    Expanded {
        lane: usize,
        id: JobId,
        result: Result<Vec<Entry>, String>,
    },
}

/// One Xbins connection. Connects when first given work, keeps the session
/// alive while idle, and reconnects (with a fresh login) after a failure.
async fn lane_task(
    lane: usize,
    mut work_rx: mpsc::UnboundedReceiver<Work>,
    reports: mpsc::UnboundedSender<Report>,
    handshake: HandshakeOptions,
) {
    let report = |r: Report| {
        let _ = reports.send(r);
    };
    let mut conn: Option<crate::XbinsConnection> = None;

    loop {
        let work = tokio::select! {
            w = work_rx.recv() => match w {
                Some(w) => w,
                None => break,
            },
            _ = tokio::time::sleep(KEEPALIVE), if conn.is_some() => {
                if let Some(c) = conn.as_mut()
                    && c.session.noop().await.is_err()
                {
                    conn = None;
                    report(Report::Status { lane, status: LaneStatus::Off });
                }
                continue;
            }
        };

        if conn.is_none() {
            report(Report::Status {
                lane,
                status: LaneStatus::Connecting,
            });
            let (irc_tx, mut irc_rx) = mpsc::unbounded_channel();
            let forward = reports.clone();
            tokio::spawn(async move {
                while let Some(event) = irc_rx.recv().await {
                    let _ = forward.send(Report::Irc { lane, event });
                }
            });
            match crate::connect_xbins(&handshake, Some(irc_tx)).await {
                Ok(c) => {
                    report(Report::Status {
                        lane,
                        status: LaneStatus::Online {
                            user: c.login.user.clone(),
                        },
                    });
                    conn = Some(c);
                }
                Err(e) => {
                    let msg = format!("connect: {e}");
                    report(Report::Status {
                        lane,
                        status: LaneStatus::Error(msg.clone()),
                    });
                    match work {
                        Work::List { reply, .. } => {
                            let _ = reply.send(Err(msg));
                            report(Report::ListDone { lane });
                        }
                        Work::Download { id, .. } => report(Report::Downloaded {
                            lane,
                            id,
                            result: Err(msg),
                        }),
                        Work::Expand { id, .. } => report(Report::Expanded {
                            lane,
                            id,
                            result: Err(msg),
                        }),
                    }
                    continue;
                }
            }
        }
        let session = &mut conn.as_mut().expect("connected above").session;

        let lost = match work {
            Work::List { path, reply } => {
                let r = session.list(&path).await;
                let lost = r.as_ref().is_err_and(ftp::Error::is_connection_problem);
                let _ = reply.send(r.map_err(|e| e.to_string()));
                report(Report::ListDone { lane });
                lost
            }
            Work::Expand { id, remote } => {
                let r = session.list(&remote).await;
                let lost = r.as_ref().is_err_and(ftp::Error::is_connection_problem);
                report(Report::Expanded {
                    lane,
                    id,
                    result: r.map_err(|e| e.to_string()),
                });
                lost
            }
            Work::Download {
                id,
                remote,
                local,
                stop,
            } => {
                let started = Instant::now();
                let mut first: Option<u64> = None;
                let mut last = Instant::now() - PROGRESS_EVERY;
                let r = session
                    .download(&remote, &local, &stop, |done, total| {
                        let base = *first.get_or_insert(done);
                        if last.elapsed() >= PROGRESS_EVERY || done == total {
                            last = Instant::now();
                            let rate =
                                (done - base) as f64 / started.elapsed().as_secs_f64().max(0.001);
                            let _ = reports.send(Report::Progress {
                                id,
                                lane,
                                done,
                                total,
                                rate,
                            });
                        }
                    })
                    .await;
                let lost = r.as_ref().is_err_and(ftp::Error::is_connection_problem);
                report(Report::Downloaded {
                    lane,
                    id,
                    result: r.map_err(|e| e.to_string()),
                });
                lost
            }
        };
        if lost {
            conn = None;
            report(Report::Status {
                lane,
                status: LaneStatus::Off,
            });
        }
    }

    if let Some(c) = conn {
        c.session.quit().await;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn backoff_grows_and_caps() {
        let secs: Vec<u64> = (1..=7).map(|a| backoff(a).as_secs()).collect();
        assert_eq!(secs, vec![5, 10, 20, 40, 60, 60, 60]);
    }

    #[test]
    fn local_names_are_made_safe() {
        assert_eq!(safe_local_name("Game: The Sequel?"), "Game_ The Sequel_");
        assert_eq!(safe_local_name("trailing. "), "trailing");
        assert_eq!(safe_local_name("..."), "_");
        assert_eq!(safe_local_name("normal_file.zip"), "normal_file.zip");
    }

    #[test]
    fn queue_round_trips_and_resets_active_jobs() {
        let dir = std::env::temp_dir().join(format!("larnax-test-{}", fastrand::u64(..)));
        let path = dir.join("queue.json");
        let jobs = vec![
            Job {
                id: 1,
                remote: "/a.zip".into(),
                local: "a.zip".into(),
                is_dir: false,
                size: 10,
                state: JobState::Active {
                    lane: 0,
                    done: 5,
                    total: 10,
                    rate: 1.0,
                },
                attempts: 0,
            },
            Job {
                id: 2,
                remote: "/b.zip".into(),
                local: "b.zip".into(),
                is_dir: false,
                size: 10,
                state: JobState::Done(10),
                attempts: 0,
            },
        ];
        save_queue(&path, &jobs);
        let loaded = load_queue(&path);
        assert_eq!(loaded.len(), 1, "finished jobs are not saved");
        assert_eq!(loaded[0].state, JobState::Waiting);
        let _ = std::fs::remove_dir_all(dir);
    }
}
