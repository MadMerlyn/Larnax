//! The transfer engine: connections ("lanes"), the queue, retries, browsing
//! and file operations, for Xbins and any number of plain FTP servers.
//!
//! A job copies a file or folder from one place to another: Xbins or an
//! FTP server to this computer (download), this computer to an FTP server
//! (upload), or between two servers, which goes through a staging file on
//! this computer (download, then upload).
//!
//! Lanes are connections, each tied to one remote ("Xbins" or one FTP
//! server). Xbins gets exactly one: each login from the bot allows one FTP
//! session, and Xbins' FTP server refuses a second session at the same
//! time, even with a second login from the bot. So
//! browsing shares it: the download pauses (keeping the `.part` file), the
//! folder is listed, and the download resumes. FTP servers cost
//! nothing to connect to, so each gets a transfer lane and a separate
//! browse lane, opened when needed and closed when idle.
//!
//! The scheduler task owns all state. Lanes are tasks that do one piece of
//! work at a time and report back; nothing is shared but channels and the
//! per-transfer stop flags.

use std::collections::{HashMap, HashSet, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant, SystemTime};

use serde::{Deserialize, Serialize};
use tokio::sync::{mpsc, oneshot};

use crate::ftp::{self, Entry, EntryKind, Outcome};
use crate::irc::{HandshakeOptions, IrcEvent};

/// A job that fails this many times in a row is marked failed.
pub const MAX_ATTEMPTS: u32 = 5;
const KEEPALIVE: Duration = Duration::from_secs(45);
const PROGRESS_EVERY: Duration = Duration::from_millis(200);
const TICK: Duration = Duration::from_secs(1);
/// FTP lanes with nothing to do close after this long.
const FTP_IDLE: Duration = Duration::from_secs(30);

pub type JobId = u64;
pub type ServerId = String;
type ListReply = oneshot::Sender<Result<Vec<Entry>, String>>;
type OpReply = oneshot::Sender<Result<(), String>>;
type HeadReply = oneshot::Sender<Result<Option<Vec<u8>>, String>>;
type FoldersReply = oneshot::Sender<Result<crate::folders::Found, String>>;
/// The error every request gets once the engine has stopped.
pub const STOPPED: &str = "engine stopped";

/// Somewhere other than this computer.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Remote {
    Xbins,
    Ftp(ServerId),
}

/// A file or folder: on this computer, or a path on a remote.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum Loc {
    Local(PathBuf),
    Remote(Remote, String),
    /// A file or folder inside an Xbox disc image (`""` is the whole
    /// image), read straight from it: see [`crate::xiso`].
    Image(PathBuf, String),
}

impl Loc {
    /// The last part of the path.
    pub fn name(&self) -> String {
        match self {
            Loc::Local(p) => p
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_default(),
            Loc::Remote(_, p) => p
                .trim_end_matches('/')
                .rsplit('/')
                .next()
                .unwrap_or_default()
                .to_string(),
            Loc::Image(image, inner) if inner.is_empty() => crate::xiso::folder_name(image),
            Loc::Image(_, inner) => inner.rsplit('/').next().unwrap_or_default().to_string(),
        }
    }

    /// `name` inside this folder. Local names are made safe for the disk.
    pub fn join(&self, name: &str) -> Loc {
        match self {
            Loc::Local(p) => Loc::Local(p.join(safe_local_name(name))),
            Loc::Remote(r, p) => Loc::Remote(r.clone(), ftp::join(p, name)),
            Loc::Image(image, inner) => Loc::Image(
                image.clone(),
                if inner.is_empty() {
                    name.to_string()
                } else {
                    format!("{inner}/{name}")
                },
            ),
        }
    }

    pub fn remote(&self) -> Option<&Remote> {
        match self {
            Loc::Local(_) | Loc::Image(..) => None,
            Loc::Remote(r, _) => Some(r),
        }
    }
}

/// An FTP server the user has saved. The password is never written to
/// disk by the engine; the app keeps it in the system keychain.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct FtpServer {
    pub id: ServerId,
    pub name: String,
    pub host: String,
    pub port: u16,
    pub user: String,
    #[serde(skip)]
    pub password: String,
    /// An Xbox: names copied to it are made to fit FATX.
    pub fatx: bool,
}

/// A change to files on an FTP server.
#[derive(Clone, Debug)]
pub enum FsOp {
    Mkdir(String),
    Rename { from: String, to: String },
    Delete { path: String, is_dir: bool },
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum JobState {
    Waiting,
    Active {
        lane: usize,
        done: u64,
        total: u64,
        rate: f64,
        /// Sending to a server (rather than fetching).
        #[serde(default)]
        upload: bool,
    },
    /// Checking a download against a checksum file next to it.
    Verifying {
        done: u64,
        total: u64,
    },
    /// Unpacking a downloaded archive.
    Extracting {
        done: u64,
        total: u64,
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

/// Whether a download has been checked against a checksum file.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub enum Check {
    #[default]
    NotYet,
    /// No checksum file next to it lists it.
    Unlisted,
    /// Matched: how, e.g. "CRC32 from game.sfv".
    Passed(String),
    /// Didn't match, even after downloading it again.
    Failed(String),
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Job {
    pub id: JobId,
    pub src: Loc,
    pub dst: Loc,
    pub is_dir: bool,
    /// Size from the listing (0 for folders).
    pub size: u64,
    pub state: JobState,
    /// Failed attempts in a row.
    pub attempts: u32,
    /// Server to server: the file has reached the staging area.
    #[serde(default)]
    pub staged: bool,
    /// Folder: its contents have been queued.
    #[serde(default)]
    pub expanded: bool,
    /// Archive: unpacked (or found impossible to unpack), so not tried again.
    #[serde(default)]
    pub extracted: bool,
    /// A folder unpacked into the staging area for this job; removed once
    /// everything in it has been sent on.
    #[serde(default)]
    pub cleanup: Option<PathBuf>,
    #[serde(default)]
    pub check: Check,
    /// Checksum mismatches so far (one more download is tried after the first).
    #[serde(default)]
    pub bad_checks: u32,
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
        at: Remote,
        status: LaneStatus,
    },
    Irc {
        lane: usize,
        event: IrcEvent,
    },
    Paused(bool),
    /// Something worth telling the user that isn't a job's state.
    Notice(String),
}

pub struct EngineConfig {
    pub handshake: HandshakeOptions,
    /// Where the queue is saved between runs; `None` keeps it in memory.
    pub queue_file: Option<PathBuf>,
    /// Where server-to-server transfers wait between download and upload.
    pub staging_dir: PathBuf,
    /// Unpack downloaded archives (zip, 7z, rar).
    pub extract: bool,
    /// After unpacking a download on this computer, delete the archive.
    pub delete_archives: bool,
    /// Check downloads against checksum files (.sfv, .md5, ...) next to them.
    pub verify: bool,
    /// The saved FTP servers, known from the start so queued jobs that use
    /// them can run straight away.
    pub servers: Vec<FtpServer>,
}

impl Default for EngineConfig {
    fn default() -> Self {
        Self {
            handshake: HandshakeOptions::default(),
            queue_file: crate::config_dir().map(|d| d.join("queue.json")),
            staging_dir: crate::cache_dir().join("staging"),
            extract: true,
            delete_archives: false,
            verify: true,
            servers: Vec::new(),
        }
    }
}

enum Command {
    List {
        at: Remote,
        path: String,
        reply: ListReply,
    },
    ListIdle {
        path: String,
        reply: ListReply,
    },
    Op {
        at: Remote,
        op: FsOp,
        reply: OpReply,
    },
    ReadHead {
        at: Remote,
        path: String,
        offset: u64,
        max: usize,
        reply: HeadReply,
    },
    FindFolders {
        at: Remote,
        reply: FoldersReply,
    },
    Enqueue {
        src: Loc,
        is_dir: bool,
        size: u64,
        dst_dir: Loc,
        cleanup: Option<PathBuf>,
    },
    Cancel(JobId),
    RetryFailed,
    ClearFinished,
    SetPaused(bool),
    SetServers(Vec<FtpServer>),
    SetExtract {
        extract: bool,
        delete_archives: bool,
    },
    SetVerify(bool),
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

    /// Lists a folder on Xbins or an FTP server (connecting first if needed).
    pub async fn list(&self, at: Remote, path: &str) -> Result<Vec<Entry>, String> {
        let (reply, rx) = oneshot::channel();
        self.send(Command::List {
            at,
            path: path.to_string(),
            reply,
        });
        rx.await.unwrap_or_else(|_| Err(STOPPED.into()))
    }

    /// Lists a folder on Xbins, but only when the Xbins connection is
    /// already online and has nothing else to do: no browsing waiting and
    /// no download to start. Never connects, never pauses a download. Waits
    /// as long as it takes. For the background index crawl.
    pub async fn list_idle(&self, path: &str) -> Result<Vec<Entry>, String> {
        let (reply, rx) = oneshot::channel();
        self.send(Command::ListIdle {
            path: path.to_string(),
            reply,
        });
        rx.await.unwrap_or_else(|_| Err(STOPPED.into()))
    }

    /// Makes, renames or deletes something on an FTP server.
    pub async fn op(&self, at: Remote, op: FsOp) -> Result<(), String> {
        let (reply, rx) = oneshot::channel();
        self.send(Command::Op { at, op, reply });
        rx.await.unwrap_or_else(|_| Err(STOPPED.into()))
    }

    /// Finds the game and app folders on an FTP server's drives, and the
    /// free space on each where the server's greeting says (see
    /// [`folders`](crate::folders)). Not for Xbins.
    pub async fn find_folders(&self, at: Remote) -> Result<crate::folders::Found, String> {
        let (reply, rx) = oneshot::channel();
        self.send(Command::FindFolders { at, reply });
        rx.await.unwrap_or_else(|_| Err(STOPPED.into()))
    }

    /// Reads up to `max` bytes from the start of a file on an FTP server,
    /// on its browse lane. `Ok(None)`: the server has no such file. Not for
    /// Xbins, whose one connection is kept for listing and downloads.
    pub async fn read_head(
        &self,
        at: Remote,
        path: &str,
        max: usize,
    ) -> Result<Option<Vec<u8>>, String> {
        self.read_range(at, path, 0, max).await
    }

    /// Like [`read_head`](Self::read_head), from `offset` on. `Ok(None)`
    /// also when the server won't start partway through a file.
    pub async fn read_range(
        &self,
        at: Remote,
        path: &str,
        offset: u64,
        max: usize,
    ) -> Result<Option<Vec<u8>>, String> {
        let (reply, rx) = oneshot::channel();
        self.send(Command::ReadHead {
            at,
            path: path.to_string(),
            offset,
            max,
            reply,
        });
        rx.await.unwrap_or_else(|_| Err(STOPPED.into()))
    }

    /// Queues a copy of `src` (a file or folder) into the folder `dst_dir`.
    pub fn enqueue(&self, src: Loc, is_dir: bool, size: u64, dst_dir: Loc) {
        self.send(Command::Enqueue {
            src,
            is_dir,
            size,
            dst_dir,
            cleanup: None,
        });
    }

    /// Like [`enqueue`](Self::enqueue) for a folder made just for this copy
    /// (an install from the store, say): `cleanup` is removed once
    /// everything in it has been sent.
    pub fn enqueue_staged(&self, src: Loc, size: u64, dst_dir: Loc, cleanup: PathBuf) {
        self.send(Command::Enqueue {
            src,
            is_dir: true,
            size,
            dst_dir,
            cleanup: Some(cleanup),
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
    /// The FTP servers jobs and browsing may use, with their passwords.
    pub fn set_servers(&self, servers: Vec<FtpServer>) {
        self.send(Command::SetServers(servers));
    }

    /// Whether to unpack downloaded archives, and delete them afterwards.
    pub fn set_extract(&self, extract: bool, delete_archives: bool) {
        self.send(Command::SetExtract {
            extract,
            delete_archives,
        });
    }

    /// Whether to check downloads against checksum files next to them.
    pub fn set_verify(&self, verify: bool) {
        self.send(Command::SetVerify(verify));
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
    Browse,
    Transfer { id: JobId, stop: Arc<AtomicBool> },
    Other,
}

struct LaneSlot {
    at: Remote,
    /// FTP browse lanes only list and change files; they never transfer.
    browse: bool,
    /// `None` once the lane has been retired.
    tx: Option<mpsc::UnboundedSender<Work>>,
    busy: Option<Busy>,
    retiring: bool,
    idle_since: Instant,
    /// Logged in, as far as the last status report says.
    online: bool,
}

impl LaneSlot {
    fn live(&self) -> bool {
        self.tx.is_some() && !self.retiring
    }
}

enum Pending {
    List {
        path: String,
        reply: ListReply,
    },
    Op {
        op: FsOp,
        reply: OpReply,
    },
    ReadHead {
        path: String,
        offset: u64,
        max: usize,
        reply: HeadReply,
    },
    FindFolders {
        reply: FoldersReply,
    },
}

impl Pending {
    fn fail(self, msg: String) {
        match self {
            Pending::List { reply, .. } => {
                let _ = reply.send(Err(msg));
            }
            Pending::Op { reply, .. } => {
                let _ = reply.send(Err(msg));
            }
            Pending::ReadHead { reply, .. } => {
                let _ = reply.send(Err(msg));
            }
            Pending::FindFolders { reply } => {
                let _ = reply.send(Err(msg));
            }
        }
    }
}

/// What a job needs done next.
enum Step {
    Download {
        at: Remote,
        remote: String,
        local: PathBuf,
    },
    Upload {
        at: Remote,
        local: PathBuf,
        remote: String,
        /// Only this part of `local` (start, length): a file in a disc image.
        range: Option<(u64, u64)>,
    },
    ExpandRemote {
        at: Remote,
        path: String,
    },
    ExpandLocal(PathBuf),
    /// A folder inside a disc image: the image and the folder's path.
    ExpandImage(PathBuf, String),
    Mkdir {
        at: Remote,
        path: String,
    },
    Verify(PathBuf),
    Extract(PathBuf),
    /// Nothing left to do but say so.
    Finish,
    Impossible(String),
}

impl Step {
    fn at(&self) -> Option<&Remote> {
        match self {
            Step::Download { at, .. }
            | Step::Upload { at, .. }
            | Step::ExpandRemote { at, .. }
            | Step::Mkdir { at, .. } => Some(at),
            Step::ExpandLocal(_)
            | Step::ExpandImage(..)
            | Step::Verify(_)
            | Step::Extract(_)
            | Step::Finish
            | Step::Impossible(_) => None,
        }
    }
}

struct Scheduler {
    jobs: Vec<Job>,
    next_id: JobId,
    lanes: Vec<LaneSlot>,
    pending: VecDeque<(Remote, Pending)>,
    /// Xbins listings that wait for the connection to be idle.
    idle_lists: VecDeque<(String, ListReply)>,
    servers: HashMap<ServerId, FtpServer>,
    paused: bool,
    dirty: bool,
    events: mpsc::UnboundedSender<Event>,
    reports_tx: mpsc::UnboundedSender<Report>,
    handshake: HandshakeOptions,
    queue_file: Option<PathBuf>,
    staging_dir: PathBuf,
    extract: bool,
    delete_archives: bool,
    verify: bool,
}

/// Checks run at once (each hashes a whole file).
const MAX_VERIFYING: usize = 2;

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
            pending: VecDeque::new(),
            idle_lists: VecDeque::new(),
            servers: config
                .servers
                .into_iter()
                .map(|s| (s.id.clone(), s))
                .collect(),
            paused: false,
            dirty: false,
            events,
            reports_tx,
            handshake: config.handshake,
            queue_file: config.queue_file,
            staging_dir: config.staging_dir,
            extract: config.extract,
            delete_archives: config.delete_archives,
            verify: config.verify,
        };
        (s, reports_rx)
    }
}

async fn run_scheduler(
    mut s: Scheduler,
    mut reports: mpsc::UnboundedReceiver<Report>,
    mut commands: mpsc::UnboundedReceiver<Command>,
) {
    for job in &s.jobs {
        let _ = s.events.send(Event::Job(job.clone()));
    }
    s.ensure_xbins_lane();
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

    fn new_job(&mut self, src: Loc, dst: Loc, is_dir: bool, size: u64) -> Job {
        let id = self.next_id;
        self.next_id += 1;
        Job {
            id,
            src,
            dst,
            is_dir,
            size,
            state: JobState::Waiting,
            attempts: 0,
            staged: false,
            expanded: false,
            extracted: false,
            cleanup: None,
            check: Check::NotYet,
            bad_checks: 0,
        }
    }

    /// Whether names copied to `at` must fit FATX.
    fn is_fatx(&self, at: &Remote) -> bool {
        match at {
            Remote::Ftp(id) => self.servers.get(id).is_some_and(|s| s.fatx),
            Remote::Xbins => false,
        }
    }

    /// Where `name` goes inside the folder `dir`: on an Xbox, under a name
    /// FATX can store that no sibling in `taken` has.
    fn dst_child(&self, dir: &Loc, name: &str, taken: &mut HashSet<String>) -> Loc {
        match dir {
            Loc::Remote(at, path) if self.is_fatx(at) => Loc::Remote(
                at.clone(),
                ftp::join(path, &crate::fatx::unique_name(name, taken)),
            ),
            _ => dir.join(name),
        }
    }

    /// A disc image sent to an Xbox drive goes in as the game folder inside
    /// it: the console can't use the image itself. Anything else is as given.
    fn as_game_folder(&self, src: Loc, is_dir: bool, size: u64, dst_dir: &Loc) -> (Loc, bool, u64) {
        if let (Loc::Local(path), Loc::Remote(to, _)) = (&src, dst_dir)
            && !is_dir
            && self.is_fatx(to)
            && crate::xiso::is_image_name(&src.name())
            // Another system's image is sent as the file it is; a damaged
            // Xbox one fails with the reason.
            && let image = crate::xiso::cached(path)
            && image.as_ref().err().is_none_or(|e| e != crate::xiso::NOT_XBOX)
        {
            let size = image.map_or(0, |i| i.size_of(""));
            return (Loc::Image(path.clone(), String::new()), true, size);
        }
        (src, is_dir, size)
    }

    /// Each server-to-server job stages in a folder of its own.
    fn staging_job_dir(&self, job: &Job) -> PathBuf {
        self.staging_dir.join(job.id.to_string())
    }

    fn staging_path(&self, job: &Job) -> PathBuf {
        self.staging_job_dir(job)
            .join(safe_local_name(&job.src.name()))
    }

    /// Whether this file job should be unpacked once it's here.
    /// A download to this computer not yet checked against checksum files.
    fn wants_verify(&self, job: &Job) -> bool {
        self.verify
            && !job.is_dir
            && job.check == Check::NotYet
            && job.src.remote().is_some()
            && matches!(job.dst, Loc::Local(_))
            && !crate::checksum::is_checksum_file(&job.src.name())
    }

    fn wants_extract(&self, job: &Job) -> bool {
        self.extract
            && !job.is_dir
            && !job.extracted
            && job.src.remote().is_some()
            && crate::extract::kind(&job.src.name()).is_some()
    }

    fn step(&self, job: &Job) -> Step {
        if job.is_dir {
            if !job.expanded {
                return match &job.src {
                    Loc::Remote(at, path) => Step::ExpandRemote {
                        at: at.clone(),
                        path: path.clone(),
                    },
                    Loc::Local(p) => Step::ExpandLocal(p.clone()),
                    Loc::Image(image, inner) => Step::ExpandImage(image.clone(), inner.clone()),
                };
            }
            return match &job.dst {
                Loc::Remote(at, path) => Step::Mkdir {
                    at: at.clone(),
                    path: path.clone(),
                },
                Loc::Local(_) | Loc::Image(..) => Step::Impossible("folder already copied".into()),
            };
        }
        // A file of 4 GB or more can't be stored on an Xbox drive. (An
        // archive that will be unpacked first is checked file by file.)
        if let Loc::Remote(to, _) = &job.dst
            && self.is_fatx(to)
            && job.size > crate::fatx::MAX_FILE
            && !self.wants_extract(job)
        {
            return Step::Impossible(format!(
                "{} is 4 GB or larger, which an Xbox drive (FATX) can't store",
                job.src.name()
            ));
        }
        match (&job.src, &job.dst) {
            (Loc::Remote(at, remote), Loc::Local(local)) => {
                if !job.staged {
                    Step::Download {
                        at: at.clone(),
                        remote: remote.clone(),
                        local: local.clone(),
                    }
                } else if self.wants_verify(job) {
                    Step::Verify(local.clone())
                } else if self.wants_extract(job) {
                    Step::Extract(local.clone())
                } else {
                    Step::Finish
                }
            }
            (Loc::Local(local), Loc::Remote(at, remote)) => Step::Upload {
                at: at.clone(),
                local: local.clone(),
                remote: remote.clone(),
                range: None,
            },
            (Loc::Image(image, inner), Loc::Remote(at, remote)) => {
                match crate::xiso::cached(image) {
                    Err(e) => Step::Impossible(e),
                    Ok(img) => match img.find(inner) {
                        Some(e) if !e.dir => Step::Upload {
                            at: at.clone(),
                            local: image.clone(),
                            remote: remote.clone(),
                            range: Some((e.offset, e.size)),
                        },
                        _ => Step::Impossible(format!("{inner} is not in the disc image")),
                    },
                }
            }
            (Loc::Image(..), _) => {
                Step::Impossible("files in a disc image can only be sent to a server".into())
            }
            (Loc::Remote(_, _), Loc::Remote(_, _)) if job.staged && self.wants_extract(job) => {
                Step::Extract(self.staging_path(job))
            }
            (Loc::Remote(from, remote), Loc::Remote(to, dst)) => {
                if job.staged {
                    Step::Upload {
                        at: to.clone(),
                        local: self.staging_path(job),
                        remote: dst.clone(),
                        range: None,
                    }
                } else {
                    Step::Download {
                        at: from.clone(),
                        remote: remote.clone(),
                        local: self.staging_path(job),
                    }
                }
            }
            (_, Loc::Image(..)) => {
                Step::Impossible("nothing can be copied into a disc image".into())
            }
            (Loc::Local(_), Loc::Local(_)) => {
                Step::Impossible("copying between local folders isn't supported".into())
            }
        }
    }

    /// Removes a job's partial and staging files.
    fn clean_up(&self, job: &Job) {
        if job.is_dir {
            return;
        }
        if let Loc::Local(p) = &job.dst
            && job.src.remote().is_some()
        {
            let _ = std::fs::remove_file(ftp::part_path(p));
        }
        if job.src.remote().is_some() && job.dst.remote().is_some() {
            let _ = std::fs::remove_dir_all(self.staging_job_dir(job));
        }
    }

    fn command(&mut self, cmd: Command) {
        match cmd {
            Command::List { at, path, reply } => {
                self.pending.push_back((at, Pending::List { path, reply }))
            }
            Command::ListIdle { path, reply } => self.idle_lists.push_back((path, reply)),
            Command::Op { at, op, reply } => {
                if at == Remote::Xbins {
                    let _ = reply.send(Err("Xbins is read-only".into()));
                } else {
                    self.pending.push_back((at, Pending::Op { op, reply }));
                }
            }
            Command::ReadHead {
                at,
                path,
                offset,
                max,
                reply,
            } => {
                if at == Remote::Xbins {
                    let _ = reply.send(Err("not read from Xbins".into()));
                } else {
                    self.pending.push_back((
                        at,
                        Pending::ReadHead {
                            path,
                            offset,
                            max,
                            reply,
                        },
                    ));
                }
            }
            Command::FindFolders { at, reply } => {
                if at == Remote::Xbins {
                    let _ = reply.send(Err("not looked for on Xbins".into()));
                } else {
                    self.pending.push_back((at, Pending::FindFolders { reply }));
                }
            }
            Command::Enqueue {
                src,
                is_dir,
                size,
                dst_dir,
                cleanup,
            } => {
                let (src, is_dir, size) = self.as_game_folder(src, is_dir, size, &dst_dir);
                let dst = self.dst_child(&dst_dir, &src.name(), &mut HashSet::new());
                let duplicate = self
                    .jobs
                    .iter()
                    .any(|j| j.src == src && j.dst == dst && !j.state.is_finished());
                if !duplicate {
                    let mut job = self.new_job(src, dst, is_dir, size);
                    job.cleanup = cleanup;
                    self.jobs.push(job);
                    self.emit_job(self.jobs.len() - 1);
                }
            }
            Command::Cancel(id) => {
                if let Some(i) = self.find(id) {
                    if self.jobs[i].state.is_finished() {
                        return;
                    }
                    let was_active = matches!(self.jobs[i].state, JobState::Active { .. });
                    self.jobs[i].state = JobState::Cancelled;
                    self.emit_job(i);
                    if was_active {
                        self.stop_transfer(|busy_id| busy_id == id);
                    } else {
                        self.clean_up(&self.jobs[i]);
                    }
                }
            }
            Command::RetryFailed => {
                for i in 0..self.jobs.len() {
                    if matches!(self.jobs[i].state, JobState::Failed(_)) {
                        if matches!(self.jobs[i].check, Check::Failed(_)) {
                            // Fetch it afresh and check again.
                            self.forget_download(i);
                            self.jobs[i].bad_checks = 0;
                        }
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
                    self.stop_transfer(|_| true);
                }
                self.emit(Event::Paused(paused));
            }
            Command::SetServers(servers) => {
                let new: HashMap<ServerId, FtpServer> =
                    servers.into_iter().map(|s| (s.id.clone(), s)).collect();
                // Lanes of servers that changed or went away reconnect.
                for lane in &mut self.lanes {
                    if let Remote::Ftp(id) = &lane.at
                        && self.servers.get(id) != new.get(id)
                    {
                        lane.retiring = true;
                    }
                }
                self.servers = new;
                self.retire_idle_lanes();
            }
            Command::SetExtract {
                extract,
                delete_archives,
            } => {
                self.extract = extract;
                self.delete_archives = delete_archives;
            }
            Command::SetVerify(verify) => self.verify = verify,
            Command::Shutdown(_) => unreachable!("handled in run"),
        }
        self.dispatch();
    }

    /// Sets the stop flag of every active transfer whose job id matches.
    fn stop_transfer(&self, which: impl Fn(JobId) -> bool) {
        for lane in &self.lanes {
            if let Some(Busy::Transfer { id, stop }) = &lane.busy
                && which(*id)
            {
                stop.store(true, Ordering::Relaxed);
            }
        }
    }

    fn spawn_lane(&mut self, at: Remote, browse: bool) -> Option<usize> {
        let connect = match &at {
            Remote::Xbins => Connect::Xbins(self.handshake.clone()),
            Remote::Ftp(id) => Connect::Ftp(self.servers.get(id)?.clone()),
        };
        let idx = match self.lanes.iter().position(|l| l.tx.is_none()) {
            Some(i) => i,
            None => {
                self.lanes.push(LaneSlot {
                    at: at.clone(),
                    browse,
                    tx: None,
                    busy: None,
                    retiring: false,
                    idle_since: Instant::now(),
                    online: false,
                });
                self.lanes.len() - 1
            }
        };
        let (tx, rx) = mpsc::unbounded_channel();
        tokio::spawn(lane_task(idx, connect, rx, self.reports_tx.clone()));
        self.lanes[idx] = LaneSlot {
            at,
            browse,
            tx: Some(tx),
            busy: None,
            retiring: false,
            idle_since: Instant::now(),
            online: false,
        };
        Some(idx)
    }

    /// Xbins gets exactly one connection. The bot will hand out a second
    /// login, but Xbins' FTP server refuses a second session while the
    /// first is open (tested 2026-12-14), so browsing and transfers share one.
    fn ensure_xbins_lane(&mut self) {
        let live = self
            .lanes
            .iter()
            .any(|l| l.at == Remote::Xbins && l.tx.is_some());
        if !live {
            self.spawn_lane(Remote::Xbins, false);
        }
    }

    fn retire_idle_lanes(&mut self) {
        for idx in 0..self.lanes.len() {
            let lane = &mut self.lanes[idx];
            if lane.retiring && lane.busy.is_none() && lane.tx.is_some() {
                lane.tx = None; // ends the lane task, which quits its session
                lane.retiring = false;
                let at = lane.at.clone();
                self.emit(Event::Lane {
                    lane: idx,
                    at,
                    status: LaneStatus::Off,
                });
            } else if lane.retiring
                && let Some(Busy::Transfer { stop, .. }) = &lane.busy
            {
                stop.store(true, Ordering::Relaxed);
            }
        }
    }

    /// Opens FTP lanes that work is waiting for.
    fn open_ftp_lanes(&mut self) {
        let mut want: Vec<(Remote, bool)> = Vec::new();
        for (at, _) in &self.pending {
            if matches!(at, Remote::Ftp(_)) {
                want.push((at.clone(), true));
            }
        }
        if !self.paused {
            for job in &self.jobs {
                if job.state == JobState::Waiting
                    && let Some(at @ Remote::Ftp(_)) = self.step(job).at()
                {
                    want.push((at.clone(), false));
                }
            }
        }
        for (at, browse) in want {
            let open = self
                .lanes
                .iter()
                .any(|l| l.live() && l.at == at && l.browse == browse);
            if open {
                continue;
            }
            if self.spawn_lane(at.clone(), browse).is_none() {
                self.server_missing(&at);
            }
        }
    }

    /// Fails everything waiting on a server that's no longer saved.
    fn server_missing(&mut self, at: &Remote) {
        let msg = "that FTP server is no longer saved".to_string();
        let (gone, kept): (Vec<_>, Vec<_>) = self.pending.drain(..).partition(|(a, _)| a == at);
        self.pending = kept.into();
        for (_, p) in gone {
            p.fail(msg.clone());
        }
        for i in 0..self.jobs.len() {
            if self.jobs[i].state == JobState::Waiting && self.step(&self.jobs[i]).at() == Some(at)
            {
                self.jobs[i].state = JobState::Failed(msg.clone());
                self.emit_job(i);
            }
        }
    }

    /// Hands out work to idle lanes: browsing first, then the queue.
    fn dispatch(&mut self) {
        self.run_local_steps();
        self.open_ftp_lanes();
        for idx in 0..self.lanes.len() {
            if self.lanes[idx].busy.is_some() || self.lanes[idx].retiring {
                continue;
            }
            let Some(tx) = self.lanes[idx].tx.clone() else {
                continue;
            };
            let at = self.lanes[idx].at.clone();
            let browse = self.lanes[idx].browse;

            // Xbins lanes browse too; FTP servers have their own browse lanes.
            if (browse || at == Remote::Xbins)
                && let Some(pos) = self.pending.iter().position(|(a, _)| *a == at)
            {
                let (_, p) = self.pending.remove(pos).expect("found above");
                self.lanes[idx].busy = Some(Busy::Browse);
                let _ = tx.send(match p {
                    Pending::List { path, reply } => Work::List { path, reply },
                    Pending::Op { op, reply } => Work::Op { op, reply },
                    Pending::ReadHead {
                        path,
                        offset,
                        max,
                        reply,
                    } => Work::ReadHead {
                        path,
                        offset,
                        max,
                        reply,
                    },
                    Pending::FindFolders { reply } => Work::FindFolders { reply },
                });
                continue;
            }
            if browse {
                continue;
            }
            let next_job = if self.paused {
                None
            } else {
                self.jobs
                    .iter()
                    .position(|j| j.state == JobState::Waiting && self.step(j).at() == Some(&at))
            };
            let Some(i) = next_job else {
                // Nothing for Xbins to do: a background listing may run.
                if at == Remote::Xbins
                    && self.lanes[idx].online
                    && let Some((path, reply)) = self.idle_lists.pop_front()
                {
                    self.lanes[idx].busy = Some(Busy::Browse);
                    let _ = tx.send(Work::List { path, reply });
                }
                continue;
            };
            let step = self.step(&self.jobs[i]);
            let id = self.jobs[i].id;
            let upload = matches!(step, Step::Upload { .. });
            let total = self.jobs[i].size;
            self.jobs[i].state = JobState::Active {
                lane: idx,
                done: 0,
                total,
                rate: 0.0,
                upload,
            };
            let work = match step {
                Step::Download { remote, local, .. } => {
                    let stop = Arc::new(AtomicBool::new(false));
                    self.lanes[idx].busy = Some(Busy::Transfer {
                        id,
                        stop: stop.clone(),
                    });
                    Work::Download {
                        id,
                        remote,
                        local,
                        stop,
                    }
                }
                Step::Upload {
                    local,
                    remote,
                    range,
                    ..
                } => {
                    let stop = Arc::new(AtomicBool::new(false));
                    self.lanes[idx].busy = Some(Busy::Transfer {
                        id,
                        stop: stop.clone(),
                    });
                    Work::Upload {
                        id,
                        local,
                        remote,
                        range,
                        stop,
                    }
                }
                Step::ExpandRemote { path, .. } => {
                    self.lanes[idx].busy = Some(Busy::Other);
                    Work::Expand { id, remote: path }
                }
                Step::Mkdir { path, .. } => {
                    self.lanes[idx].busy = Some(Busy::Other);
                    Work::Mkdir { id, remote: path }
                }
                Step::ExpandLocal(_)
                | Step::ExpandImage(..)
                | Step::Verify(_)
                | Step::Extract(_)
                | Step::Finish
                | Step::Impossible(_) => {
                    unreachable!("no lane")
                }
            };
            let _ = tx.send(work);
            self.emit_job(i);
        }
        // Someone is waiting to browse Xbins and every Xbins lane is busy:
        // pause the first one's download so it can list the folder.
        if self.pending.iter().any(|(a, _)| *a == Remote::Xbins)
            && let Some(Busy::Transfer { stop, .. }) = self
                .lanes
                .iter()
                .find(|l| l.at == Remote::Xbins && l.live())
                .and_then(|l| l.busy.as_ref())
        {
            stop.store(true, Ordering::Relaxed);
        }
    }

    /// Steps that need no connection: listing local folders, and jobs
    /// that can't be done at all.
    fn run_local_steps(&mut self) {
        let mut i = 0;
        while i < self.jobs.len() {
            if self.jobs[i].state == JobState::Waiting {
                match self.step(&self.jobs[i]) {
                    Step::ExpandLocal(dir) => {
                        let result = read_local_dir(&dir);
                        self.expanded(i, result);
                    }
                    Step::ExpandImage(image, inner) => {
                        let result = read_image_dir(&image, &inner);
                        self.expanded(i, result);
                    }
                    Step::Verify(file) => {
                        let running = self
                            .jobs
                            .iter()
                            .filter(|j| matches!(j.state, JobState::Verifying { .. }))
                            .count();
                        if running < MAX_VERIFYING {
                            self.start_verify(i, file);
                        }
                    }
                    Step::Extract(archive) => self.start_extract(i, archive),
                    Step::Finish => {
                        self.jobs[i].state = JobState::Done(self.jobs[i].size);
                        self.emit_job(i);
                    }
                    Step::Impossible(msg) => {
                        self.jobs[i].state = JobState::Failed(msg);
                        self.emit_job(i);
                    }
                    _ => {}
                }
            }
            i += 1;
        }
    }

    fn report(&mut self, report: Report) {
        match report {
            Report::Status { lane, status } => {
                let Some(slot) = self.lanes.get_mut(lane) else {
                    return;
                };
                slot.online = matches!(status, LaneStatus::Online { .. });
                let at = slot.at.clone();
                self.emit(Event::Lane { lane, at, status });
            }
            Report::Irc { lane, event } => self.emit(Event::Irc { lane, event }),
            Report::Progress {
                id,
                lane,
                done,
                total,
                rate,
            } => {
                if let Some(i) = self.find(id)
                    && let JobState::Active { upload, .. } = self.jobs[i].state
                {
                    self.jobs[i].state = JobState::Active {
                        lane,
                        done,
                        total,
                        rate,
                        upload,
                    };
                    // Progress alone doesn't need saving.
                    let _ = self.events.send(Event::Job(self.jobs[i].clone()));
                }
            }
            Report::BrowseDone { lane } => self.lane_idle(lane),
            Report::Transferred { lane, id, result } => {
                self.lane_idle(lane);
                let Some(i) = self.find(id) else { return };
                if self.jobs[i].state == JobState::Cancelled {
                    self.clean_up(&self.jobs[i]);
                    return;
                }
                match result {
                    Ok(Outcome::Complete(bytes)) => {
                        let more =
                            self.wants_extract(&self.jobs[i]) || self.wants_verify(&self.jobs[i]);
                        let job = &mut self.jobs[i];
                        let two_step = job.src.remote().is_some() && job.dst.remote().is_some();
                        let fetched = job.src.remote().is_some() && !job.staged;
                        job.attempts = 0;
                        if fetched && (two_step || more) {
                            // Here; now unpack it, or send it on.
                            job.staged = true;
                            job.state = JobState::Waiting;
                        } else {
                            job.staged = true;
                            job.state = JobState::Done(bytes);
                            if two_step {
                                let _ =
                                    std::fs::remove_dir_all(self.staging_job_dir(&self.jobs[i]));
                            }
                        }
                        self.emit_job(i);
                        if fetched
                            && let Loc::Local(list) = &self.jobs[i].dst
                            && crate::checksum::is_checksum_file(&self.jobs[i].src.name())
                        {
                            let list = list.clone();
                            self.recheck_near(&list);
                        }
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
                self.expanded(i, result);
            }
            Report::ExtractProgress { id, done, total } => {
                if let Some(i) = self.find(id)
                    && matches!(self.jobs[i].state, JobState::Extracting { .. })
                {
                    self.jobs[i].state = JobState::Extracting { done, total };
                    let _ = self.events.send(Event::Job(self.jobs[i].clone()));
                }
            }
            Report::Extracted { id, result } => {
                if let Some(i) = self.find(id) {
                    self.extracted(i, result);
                }
            }
            Report::VerifyProgress { id, done, total } => {
                if let Some(i) = self.find(id)
                    && matches!(self.jobs[i].state, JobState::Verifying { .. })
                {
                    self.jobs[i].state = JobState::Verifying { done, total };
                    let _ = self.events.send(Event::Job(self.jobs[i].clone()));
                }
            }
            Report::Verified { id, result } => {
                if let Some(i) = self.find(id) {
                    self.verified(i, result);
                }
            }
            Report::Made { lane, id, result } => {
                self.lane_idle(lane);
                let Some(i) = self.find(id) else { return };
                if self.jobs[i].state == JobState::Cancelled {
                    return;
                }
                match result {
                    Ok(()) => {
                        self.jobs[i].state = JobState::Done(0);
                        self.emit_job(i);
                    }
                    Err(e) => self.job_failed(i, e),
                }
            }
        }
        self.dispatch();
    }

    /// An archive finished unpacking (or couldn't be).
    fn extracted(&mut self, i: usize, result: Result<crate::extract::Outcome, String>) {
        use crate::extract::Outcome as X;
        if self.jobs[i].state == JobState::Cancelled {
            self.clean_up(&self.jobs[i]);
            return;
        }
        let name = self.jobs[i].src.name();
        let to_server = self.jobs[i].dst.remote().is_some();
        match result {
            Ok(X::Extracted { folder, .. }) if to_server => {
                // Send the unpacked folder instead of the archive.
                let _ = std::fs::remove_file(self.staging_path(&self.jobs[i]));
                let folder_name = folder
                    .file_name()
                    .map(|n| n.to_string_lossy().into_owned())
                    .unwrap_or_else(|| name.clone());
                let parent = match &self.jobs[i].dst {
                    Loc::Remote(at, path) => Loc::Remote(at.clone(), crate::ftp::parent(path)),
                    Loc::Local(_) | Loc::Image(..) => unreachable!("to_server"),
                };
                let dst = self.dst_child(&parent, &folder_name, &mut HashSet::new());
                let cleanup = self.staging_job_dir(&self.jobs[i]);
                let job = &mut self.jobs[i];
                job.src = Loc::Local(folder);
                job.dst = dst;
                job.is_dir = true;
                job.expanded = false;
                job.extracted = true;
                job.cleanup = Some(cleanup);
                job.state = JobState::Waiting;
                self.emit(Event::Notice(format!(
                    "unpacked {name}; sending its contents"
                )));
                self.emit_job(i);
            }
            Ok(X::Extracted { folder, .. }) => {
                if self.delete_archives
                    && let Loc::Local(archive) = &self.jobs[i].dst
                {
                    let _ = std::fs::remove_file(archive);
                }
                let job = &mut self.jobs[i];
                job.extracted = true;
                job.state = JobState::Done(job.size);
                self.emit(Event::Notice(format!(
                    "unpacked {name} into {}",
                    folder.display()
                )));
                self.emit_job(i);
            }
            Ok(X::NoTool) => {
                let job = &mut self.jobs[i];
                job.extracted = true;
                // Kept as it is: on this computer, done; for a server, sent as is.
                job.state = if to_server {
                    JobState::Waiting
                } else {
                    JobState::Done(job.size)
                };
                self.emit(Event::Notice(format!(
                    "{name} not unpacked: RAR files need 7-Zip or WinRAR installed"
                )));
                self.emit_job(i);
            }
            Err(e) => {
                // Unpacking again won't help; it waits for "retry failed".
                self.jobs[i].state = JobState::Failed(format!("unpack: {e}"));
                self.emit_job(i);
            }
        }
    }

    fn start_verify(&mut self, i: usize, file: PathBuf) {
        let id = self.jobs[i].id;
        let src_name = self.jobs[i].src.name();
        self.jobs[i].state = JobState::Verifying { done: 0, total: 0 };
        self.emit_job(i);
        let reports = self.reports_tx.clone();
        tokio::task::spawn_blocking(move || {
            let mut last = Instant::now() - PROGRESS_EVERY;
            // Also look for it under the name it had on the server.
            let local_name = file.file_name().map(|n| n.to_string_lossy().into_owned());
            let also = (local_name.as_deref() != Some(src_name.as_str())).then_some(src_name);
            let result = crate::checksum::verify(&file, also.as_deref(), |done, total| {
                if last.elapsed() >= PROGRESS_EVERY {
                    last = Instant::now();
                    let _ = reports.send(Report::VerifyProgress { id, done, total });
                }
            })
            .map_err(|e| e.to_string());
            let _ = reports.send(Report::Verified { id, result });
        });
    }

    /// Throws a download away so it's fetched again.
    fn forget_download(&mut self, i: usize) {
        if let Loc::Local(p) = &self.jobs[i].dst {
            let _ = std::fs::remove_file(p);
            let _ = std::fs::remove_file(ftp::part_path(p));
        }
        let job = &mut self.jobs[i];
        job.staged = false;
        job.check = Check::NotYet;
    }

    /// A check finished.
    fn verified(&mut self, i: usize, result: Result<crate::checksum::Verdict, String>) {
        use crate::checksum::Verdict as V;
        if self.jobs[i].state == JobState::Cancelled {
            return;
        }
        let name = self.jobs[i].src.name();
        let list_name = |p: &Path| {
            p.file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_default()
        };
        match result {
            Ok(V::Unlisted) => {
                self.jobs[i].check = Check::Unlisted;
                self.jobs[i].state = JobState::Waiting;
            }
            Ok(V::Match(e)) => {
                self.jobs[i].check =
                    Check::Passed(format!("{} from {}", e.algo.label(), list_name(&e.list)));
                self.jobs[i].state = JobState::Waiting;
            }
            Ok(V::Mismatch { expected, got }) => {
                let msg = format!(
                    "{} doesn't match {} (expected {}, got {got})",
                    expected.algo.label(),
                    list_name(&expected.list),
                    expected.hash,
                );
                self.jobs[i].bad_checks += 1;
                if self.jobs[i].bad_checks < 2 {
                    self.emit(Event::Notice(format!(
                        "{name}: {msg}; downloading it again"
                    )));
                    self.forget_download(i);
                    // Not a network problem: no need to wait before trying again.
                    let job = &mut self.jobs[i];
                    job.attempts += 1;
                    job.state = JobState::Retrying {
                        attempt: job.attempts,
                        error: format!("checksum: {msg}"),
                        retry_at: SystemTime::now(),
                    };
                    self.emit_job(i);
                    return;
                }
                self.emit(Event::Notice(format!(
                    "{name}: {msg} again; kept, but it may be damaged"
                )));
                self.jobs[i].check = Check::Failed(msg.clone());
                self.jobs[i].state = JobState::Failed(format!("checksum: {msg}"));
            }
            // Couldn't read the file: "retry failed" checks again.
            Err(e) => self.jobs[i].state = JobState::Failed(format!("checksum: {e}")),
        }
        self.emit_job(i);
    }

    /// A checksum file arrived: downloads near it that found nothing to
    /// check against are checked again (they may be listed in it).
    fn recheck_near(&mut self, list: &Path) {
        let Some(dir) = list.parent() else { return };
        for i in 0..self.jobs.len() {
            let job = &self.jobs[i];
            let near = matches!(&job.dst, Loc::Local(p)
                if p.parent() == Some(dir) || p.parent().and_then(Path::parent) == Some(dir));
            let exists = matches!(&job.dst, Loc::Local(p) if p.is_file());
            if near
                && exists
                && job.check == Check::Unlisted
                && matches!(job.state, JobState::Done(_))
            {
                let job = &mut self.jobs[i];
                job.check = Check::NotYet;
                job.state = JobState::Waiting;
                self.emit_job(i);
            }
        }
    }

    fn start_extract(&mut self, i: usize, archive: PathBuf) {
        let id = self.jobs[i].id;
        self.jobs[i].state = JobState::Extracting { done: 0, total: 0 };
        self.emit_job(i);
        let reports = self.reports_tx.clone();
        tokio::task::spawn_blocking(move || {
            let mut last = Instant::now() - PROGRESS_EVERY;
            let result = crate::extract::extract(&archive, |done, total| {
                if last.elapsed() >= PROGRESS_EVERY {
                    last = Instant::now();
                    let _ = reports.send(Report::ExtractProgress { id, done, total });
                }
            });
            let _ = reports.send(Report::Extracted { id, result });
        });
    }

    /// Removes staging folders whose contents have all been sent.
    fn clean_staging(&mut self) {
        for i in 0..self.jobs.len() {
            let Some(dir) = self.jobs[i].cleanup.clone() else {
                continue;
            };
            let busy = self.jobs.iter().any(|j| {
                !j.state.is_finished()
                    && !matches!(j.state, JobState::Failed(_))
                    && matches!(&j.src, Loc::Local(p) if p.starts_with(&dir))
            });
            if !busy {
                let _ = std::fs::remove_dir_all(&dir);
                self.jobs[i].cleanup = None;
                self.dirty = true;
            }
        }
    }

    /// A folder's contents arrived: queue them right after it.
    fn expanded(&mut self, i: usize, result: Result<Vec<Entry>, String>) {
        match result {
            Ok(entries) => {
                let parent = self.jobs[i].clone();
                if let Loc::Local(dir) = &parent.dst {
                    let _ = std::fs::create_dir_all(dir);
                }
                let mut taken = HashSet::new();
                // Checksum lists first, so the files they list can be
                // checked as soon as they arrive.
                let mut entries = entries;
                entries.sort_by_key(|e| {
                    !(e.kind == EntryKind::File && crate::checksum::is_checksum_file(&e.name))
                });
                let children: Vec<Job> = entries
                    .into_iter()
                    .filter(|e| e.kind != EntryKind::Symlink)
                    .map(|e| {
                        let src = match &parent.src {
                            Loc::Local(p) => Loc::Local(p.join(&e.name)),
                            Loc::Remote(r, p) => Loc::Remote(r.clone(), ftp::join(p, &e.name)),
                            Loc::Image(..) => parent.src.join(&e.name),
                        };
                        let (src, is_dir, size) = self.as_game_folder(
                            src,
                            e.kind == EntryKind::Dir,
                            e.size,
                            &parent.dst,
                        );
                        let dst = self.dst_child(&parent.dst, &src.name(), &mut taken);
                        self.new_job(src, dst, is_dir, size)
                    })
                    .collect();
                // Announce the contents before marking the folder done, so
                // nobody sees "all finished" in between.
                let n = children.len();
                self.jobs.splice(i + 1..i + 1, children);
                for k in i + 1..i + 1 + n {
                    self.emit_job(k);
                }
                let job = &mut self.jobs[i];
                job.expanded = true;
                job.attempts = 0;
                // A folder on a server still has to be made there (it may be
                // empty); a local one exists now.
                job.state = if job.dst.remote().is_some() {
                    JobState::Waiting
                } else {
                    JobState::Done(0)
                };
                self.emit_job(i);
            }
            Err(error) => self.job_failed(i, error),
        }
    }

    fn lane_idle(&mut self, lane: usize) {
        if let Some(slot) = self.lanes.get_mut(lane) {
            slot.busy = None;
            slot.idle_since = Instant::now();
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
        self.clean_staging();
        // Close FTP lanes nothing has needed for a while.
        for idx in 0..self.lanes.len() {
            let l = &self.lanes[idx];
            if matches!(l.at, Remote::Ftp(_))
                && l.live()
                && l.busy.is_none()
                && l.idle_since.elapsed() >= FTP_IDLE
            {
                let at = l.at.clone();
                let needed = !l.browse
                    && !self.paused
                    && self
                        .jobs
                        .iter()
                        .any(|j| j.state == JobState::Waiting && self.step(j).at() == Some(&at));
                if !needed {
                    self.lanes[idx].retiring = true;
                }
            }
        }
        self.retire_idle_lanes();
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
        self.stop_transfer(|_| true);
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
    } else if is_reserved_device_name(trimmed) {
        format!("_{trimmed}")
    } else {
        trimmed.to_string()
    }
}

/// Windows reserves these names, with or without an extension ("con.txt").
fn is_reserved_device_name(name: &str) -> bool {
    let stem = name.split('.').next().unwrap_or(name).trim_end();
    let upper = stem.to_ascii_uppercase();
    matches!(upper.as_str(), "CON" | "PRN" | "AUX" | "NUL")
        || ["COM", "LPT"].iter().any(|p| {
            upper
                .strip_prefix(p)
                .is_some_and(|n| matches!(n.as_bytes(), [b'1'..=b'9']))
        })
}

/// What is directly inside a folder of a disc image, as listing entries.
fn read_image_dir(image: &Path, inner: &str) -> Result<Vec<Entry>, String> {
    let img = crate::xiso::cached(image)?;
    let entries = img
        .children(inner)
        .filter(|e| !crate::xiso::is_disc_only(&e.path))
        .map(|e| Entry {
            name: e.path.rsplit('/').next().unwrap_or_default().to_string(),
            kind: if e.dir {
                EntryKind::Dir
            } else {
                EntryKind::File
            },
            size: e.size,
            modified: None,
        })
        .collect();
    Ok(entries)
}

fn read_local_dir(dir: &Path) -> Result<Vec<Entry>, String> {
    let mut out = Vec::new();
    for entry in std::fs::read_dir(dir).map_err(|e| format!("{}: {e}", dir.display()))? {
        let entry = entry.map_err(|e| e.to_string())?;
        let meta = entry.metadata().map_err(|e| e.to_string())?;
        out.push(Entry {
            name: entry.file_name().to_string_lossy().into_owned(),
            kind: if meta.is_dir() {
                EntryKind::Dir
            } else {
                EntryKind::File
            },
            size: if meta.is_dir() { 0 } else { meta.len() },
            modified: meta.modified().ok(),
        });
    }
    Ok(out)
}

fn load_queue(path: &Path) -> Vec<Job> {
    let Ok(text) = std::fs::read_to_string(path) else {
        return Vec::new();
    };
    // A queue saved by an older version that can't be read is dropped.
    let mut jobs: Vec<Job> = serde_json::from_str(&text).unwrap_or_default();
    for job in &mut jobs {
        if matches!(
            job.state,
            JobState::Active { .. }
                | JobState::Retrying { .. }
                | JobState::Verifying { .. }
                | JobState::Extracting { .. }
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
    Op {
        op: FsOp,
        reply: OpReply,
    },
    ReadHead {
        path: String,
        offset: u64,
        max: usize,
        reply: HeadReply,
    },
    FindFolders {
        reply: FoldersReply,
    },
    Download {
        id: JobId,
        remote: String,
        local: PathBuf,
        stop: Arc<AtomicBool>,
    },
    Upload {
        id: JobId,
        local: PathBuf,
        remote: String,
        range: Option<(u64, u64)>,
        stop: Arc<AtomicBool>,
    },
    Expand {
        id: JobId,
        remote: String,
    },
    Mkdir {
        id: JobId,
        remote: String,
    },
}

impl Work {
    /// Reports that this work failed before it could start.
    fn fail(self, lane: usize, msg: String, report: impl Fn(Report)) {
        match self {
            Work::List { reply, .. } => {
                let _ = reply.send(Err(msg));
                report(Report::BrowseDone { lane });
            }
            Work::Op { reply, .. } => {
                let _ = reply.send(Err(msg));
                report(Report::BrowseDone { lane });
            }
            Work::ReadHead { reply, .. } => {
                let _ = reply.send(Err(msg));
                report(Report::BrowseDone { lane });
            }
            Work::FindFolders { reply } => {
                let _ = reply.send(Err(msg));
                report(Report::BrowseDone { lane });
            }
            Work::Download { id, .. } | Work::Upload { id, .. } => report(Report::Transferred {
                lane,
                id,
                result: Err(msg),
            }),
            Work::Expand { id, .. } => report(Report::Expanded {
                lane,
                id,
                result: Err(msg),
            }),
            Work::Mkdir { id, .. } => report(Report::Made {
                lane,
                id,
                result: Err(msg),
            }),
        }
    }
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
    BrowseDone {
        lane: usize,
    },
    Transferred {
        lane: usize,
        id: JobId,
        result: Result<Outcome, String>,
    },
    Expanded {
        lane: usize,
        id: JobId,
        result: Result<Vec<Entry>, String>,
    },
    Made {
        lane: usize,
        id: JobId,
        result: Result<(), String>,
    },
    ExtractProgress {
        id: JobId,
        done: u64,
        total: u64,
    },
    VerifyProgress {
        id: JobId,
        done: u64,
        total: u64,
    },
    Verified {
        id: JobId,
        result: Result<crate::checksum::Verdict, String>,
    },
    Extracted {
        id: JobId,
        result: Result<crate::extract::Outcome, String>,
    },
}

/// How a lane gets its session.
enum Connect {
    Xbins(HandshakeOptions),
    Ftp(FtpServer),
}

/// A lane's live session. An Xbins one keeps its IRC presence with it.
enum Conn {
    Xbins(crate::XbinsConnection),
    Ftp(ftp::Session, String),
}

impl Conn {
    fn session(&mut self) -> &mut ftp::Session {
        match self {
            Conn::Xbins(c) => &mut c.session,
            Conn::Ftp(s, _) => s,
        }
    }

    fn user(&self) -> String {
        match self {
            Conn::Xbins(c) => c.login.user.clone(),
            Conn::Ftp(_, user) => user.clone(),
        }
    }

    async fn quit(self) {
        match self {
            Conn::Xbins(c) => c.session.quit().await,
            Conn::Ftp(s, _) => s.quit().await,
        }
    }
}

async fn connect(
    lane: usize,
    how: &Connect,
    reports: &mpsc::UnboundedSender<Report>,
) -> Result<Conn, String> {
    match how {
        Connect::Xbins(handshake) => {
            let (irc_tx, mut irc_rx) = mpsc::unbounded_channel();
            let forward = reports.clone();
            tokio::spawn(async move {
                while let Some(event) = irc_rx.recv().await {
                    let _ = forward.send(Report::Irc { lane, event });
                }
            });
            crate::connect_xbins(handshake, Some(irc_tx))
                .await
                .map(Conn::Xbins)
                .map_err(|e| format!("connect: {e}"))
        }
        Connect::Ftp(server) => {
            let user = if server.user.is_empty() {
                "anonymous"
            } else {
                &server.user
            };
            ftp::Session::connect(&server.host, server.port, user, &server.password)
                .await
                .map(|mut s| {
                    // Xbox dashboards often advertise an address we can't reach.
                    s.data_to_control_host();
                    Conn::Ftp(s, user.to_string())
                })
                .map_err(|e| format!("connect to {}: {e}", server.name))
        }
    }
}

/// One connection. Connects when first given work, keeps the session alive
/// while idle, and reconnects after a failure.
async fn lane_task(
    lane: usize,
    how: Connect,
    mut work_rx: mpsc::UnboundedReceiver<Work>,
    reports: mpsc::UnboundedSender<Report>,
) {
    let report = |r: Report| {
        let _ = reports.send(r);
    };
    let mut conn: Option<Conn> = None;

    loop {
        let work = tokio::select! {
            w = work_rx.recv() => match w {
                Some(w) => w,
                None => break,
            },
            _ = tokio::time::sleep(KEEPALIVE), if conn.is_some() => {
                if let Some(c) = conn.as_mut()
                    && c.session().noop().await.is_err()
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
            match connect(lane, &how, &reports).await {
                Ok(c) => {
                    report(Report::Status {
                        lane,
                        status: LaneStatus::Online { user: c.user() },
                    });
                    conn = Some(c);
                }
                Err(msg) => {
                    report(Report::Status {
                        lane,
                        status: LaneStatus::Error(msg.clone()),
                    });
                    work.fail(lane, msg, report);
                    continue;
                }
            }
        }
        let session = conn.as_mut().expect("connected above").session();
        let lost = run_work(lane, session, work, &reports).await;
        if lost {
            conn = None;
            report(Report::Status {
                lane,
                status: LaneStatus::Off,
            });
        }
    }

    if let Some(c) = conn {
        c.quit().await;
    }
}

/// Does one piece of work; true if the connection was lost doing it.
async fn run_work(
    lane: usize,
    session: &mut ftp::Session,
    work: Work,
    reports: &mpsc::UnboundedSender<Report>,
) -> bool {
    let report = |r: Report| {
        let _ = reports.send(r);
    };
    let lost = |e: &ftp::Error| e.is_connection_problem();
    match work {
        Work::List { path, reply } => {
            let r = session.list(&path).await;
            let gone = r.as_ref().is_err_and(lost);
            let _ = reply.send(r.map_err(|e| e.to_string()));
            report(Report::BrowseDone { lane });
            gone
        }
        Work::Op { op, reply } => {
            let r = match &op {
                FsOp::Mkdir(path) => session.mkdir(path).await,
                FsOp::Rename { from, to } => session.rename(from, to).await,
                FsOp::Delete { path, is_dir: true } => session.delete_dir_all(path).await,
                FsOp::Delete { path, .. } => session.delete_file(path).await,
            };
            let gone = r.as_ref().is_err_and(lost);
            let _ = reply.send(r.map_err(|e| e.to_string()));
            report(Report::BrowseDone { lane });
            gone
        }
        Work::ReadHead {
            path,
            offset,
            max,
            reply,
        } => {
            let r = session.read_range(&path, offset, max).await;
            let gone = r.as_ref().is_err_and(lost);
            let _ = reply.send(r.map_err(|e| e.to_string()));
            report(Report::BrowseDone { lane });
            gone
        }
        Work::FindFolders { reply } => {
            let r = crate::folders::find(session).await;
            let gone = r.as_ref().is_err_and(lost);
            let _ = reply.send(r.map_err(|e| e.to_string()));
            report(Report::BrowseDone { lane });
            gone
        }
        Work::Expand { id, remote } => {
            let r = session.list(&remote).await;
            let gone = r.as_ref().is_err_and(lost);
            report(Report::Expanded {
                lane,
                id,
                result: r.map_err(|e| e.to_string()),
            });
            gone
        }
        Work::Mkdir { id, remote } => {
            let r = session.mkdir_all(&remote).await;
            let gone = r.as_ref().is_err_and(lost);
            report(Report::Made {
                lane,
                id,
                result: r.map_err(|e| e.to_string()),
            });
            gone
        }
        Work::Download {
            id,
            remote,
            local,
            stop,
        } => {
            let mut meter = Meter::new(id, lane, reports);
            let r = session
                .download(&remote, &local, &stop, |d, t| meter.update(d, t))
                .await;
            let gone = r.as_ref().is_err_and(lost);
            report(Report::Transferred {
                lane,
                id,
                result: r.map_err(|e| e.to_string()),
            });
            gone
        }
        Work::Upload {
            id,
            local,
            remote,
            range,
            stop,
        } => {
            let mut meter = Meter::new(id, lane, reports);
            let r = match range {
                None => {
                    session
                        .upload(&local, &remote, &stop, |d, t| meter.update(d, t))
                        .await
                }
                Some((offset, len)) => {
                    session
                        .upload_range(&local, offset, len, &remote, &stop, |d, t| {
                            meter.update(d, t)
                        })
                        .await
                }
            };
            let gone = r.as_ref().is_err_and(lost);
            report(Report::Transferred {
                lane,
                id,
                result: r.map_err(|e| e.to_string()),
            });
            gone
        }
    }
}

/// Turns transfer callbacks into progress reports a few times a second.
struct Meter<'a> {
    id: JobId,
    lane: usize,
    reports: &'a mpsc::UnboundedSender<Report>,
    started: Instant,
    first: Option<u64>,
    last: Instant,
}

impl<'a> Meter<'a> {
    fn new(id: JobId, lane: usize, reports: &'a mpsc::UnboundedSender<Report>) -> Self {
        Self {
            id,
            lane,
            reports,
            started: Instant::now(),
            first: None,
            last: Instant::now() - PROGRESS_EVERY,
        }
    }

    fn update(&mut self, done: u64, total: u64) {
        let base = *self.first.get_or_insert(done);
        if self.last.elapsed() >= PROGRESS_EVERY || done == total {
            self.last = Instant::now();
            let rate = (done - base) as f64 / self.started.elapsed().as_secs_f64().max(0.001);
            let _ = self.reports.send(Report::Progress {
                id: self.id,
                lane: self.lane,
                done,
                total,
                rate,
            });
        }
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
    fn windows_device_names_are_prefixed() {
        assert_eq!(safe_local_name("con"), "_con");
        assert_eq!(safe_local_name("CON.txt"), "_CON.txt");
        assert_eq!(safe_local_name("Lpt1.log"), "_Lpt1.log");
        assert_eq!(safe_local_name("com9"), "_com9");
        assert_eq!(safe_local_name("nul "), "_nul");
        // Not reserved: COM0, COM10, longer names.
        assert_eq!(safe_local_name("com0"), "com0");
        assert_eq!(safe_local_name("com10.txt"), "com10.txt");
        assert_eq!(safe_local_name("console.txt"), "console.txt");
    }

    #[test]
    fn locations_join_and_name() {
        let xbins = Loc::Remote(Remote::Xbins, "/XBOX/Apps".into());
        assert_eq!(xbins.name(), "Apps");
        assert_eq!(
            xbins.join("a.zip"),
            Loc::Remote(Remote::Xbins, "/XBOX/Apps/a.zip".into())
        );
        let local = Loc::Local(PathBuf::from("dl"));
        assert_eq!(
            local.join("x:y"),
            Loc::Local(PathBuf::from("dl").join("x_y"))
        );
    }

    fn job(src: Loc, dst: Loc, is_dir: bool) -> Job {
        Job {
            id: 7,
            src,
            dst,
            is_dir,
            size: 1,
            state: JobState::Waiting,
            attempts: 0,
            staged: false,
            expanded: false,
            extracted: false,
            cleanup: None,
            check: Check::NotYet,
            bad_checks: 0,
        }
    }

    #[test]
    fn steps_follow_the_route() {
        let (events, _rx) = mpsc::unbounded_channel();
        let (s, _reports) = Scheduler::new(
            EngineConfig {
                queue_file: None,
                staging_dir: PathBuf::from("stage"),
                ..EngineConfig::default()
            },
            events,
        );
        let xbins = Loc::Remote(Remote::Xbins, "/a.zip".into());
        let xbox = Loc::Remote(Remote::Ftp("box".into()), "/E/a.zip".into());
        let local = Loc::Local(PathBuf::from("a.zip"));

        assert!(matches!(
            s.step(&job(xbins.clone(), local.clone(), false)),
            Step::Download {
                at: Remote::Xbins,
                ..
            }
        ));
        assert!(matches!(
            s.step(&job(local.clone(), xbox.clone(), false)),
            Step::Upload {
                at: Remote::Ftp(_),
                ..
            }
        ));
        // Server to server: fetch into staging, then send on.
        let mut j = job(xbins, xbox, false);
        match s.step(&j) {
            Step::Download { at, local, .. } => {
                assert_eq!(at, Remote::Xbins);
                assert_eq!(local, PathBuf::from("stage").join("7").join("a.zip"));
            }
            _ => panic!("expected download"),
        }
        // Staged: an archive is unpacked first, then sent on.
        j.staged = true;
        assert!(matches!(s.step(&j), Step::Extract(_)));
        j.extracted = true;
        assert!(matches!(
            s.step(&j),
            Step::Upload {
                at: Remote::Ftp(_),
                ..
            }
        ));
        // To this computer: fetch, check, unpack, finish.
        let mut d = job(
            Loc::Remote(Remote::Xbins, "/a.zip".into()),
            local.clone(),
            false,
        );
        d.staged = true;
        assert!(matches!(s.step(&d), Step::Verify(p) if p == Path::new("a.zip")));
        d.check = Check::Unlisted;
        assert!(matches!(s.step(&d), Step::Extract(p) if p == Path::new("a.zip")));
        d.extracted = true;
        assert!(matches!(s.step(&d), Step::Finish));
        assert!(matches!(
            s.step(&job(local.clone(), local, false)),
            Step::Impossible(_)
        ));
    }

    #[test]
    fn files_of_4_gb_are_refused_for_xbox_drives_only() {
        let (events, _rx) = mpsc::unbounded_channel();
        let server = |id: &str, fatx: bool| FtpServer {
            id: id.into(),
            fatx,
            ..FtpServer::default()
        };
        let (s, _reports) = Scheduler::new(
            EngineConfig {
                queue_file: None,
                staging_dir: PathBuf::from("stage"),
                servers: vec![server("box", true), server("nas", false)],
                ..EngineConfig::default()
            },
            events,
        );
        let local = Loc::Local(PathBuf::from("game.iso"));
        let to = |id: &str| Loc::Remote(Remote::Ftp(id.into()), "/E/game.iso".into());
        let mut big = job(local.clone(), to("box"), false);
        big.size = crate::fatx::MAX_FILE + 1;
        assert!(matches!(s.step(&big), Step::Impossible(m) if m.contains("4 GB")));
        big.size = crate::fatx::MAX_FILE;
        assert!(matches!(s.step(&big), Step::Upload { .. }));
        // Other servers have no such limit.
        let mut other = job(local, to("nas"), false);
        other.size = crate::fatx::MAX_FILE + 1;
        assert!(matches!(s.step(&other), Step::Upload { .. }));
    }

    #[tokio::test]
    async fn a_disc_image_sent_to_an_xbox_goes_in_as_its_game_folder() {
        let dir = std::env::temp_dir().join(format!("larnax-img-{}", fastrand::u64(..)));
        std::fs::create_dir_all(&dir).unwrap();
        let iso = dir.join("Halo 2.iso");
        crate::xiso::tests::write_image(&iso, 0);
        let plain = dir.join("notes.iso");
        std::fs::write(&plain, b"not a disc").unwrap();
        let (events, _rx) = mpsc::unbounded_channel();
        let server = |id: &str, fatx: bool| FtpServer {
            id: id.into(),
            fatx,
            ..FtpServer::default()
        };
        let (mut s, _reports) = Scheduler::new(
            EngineConfig {
                queue_file: None,
                staging_dir: dir.join("stage"),
                servers: vec![server("box", true), server("nas", false)],
                ..EngineConfig::default()
            },
            events,
        );
        let to = |id: &str| Loc::Remote(Remote::Ftp(id.into()), "/E/Games".into());
        let queue = |s: &mut Scheduler, p: &PathBuf, id: &str| {
            s.command(Command::Enqueue {
                src: Loc::Local(p.clone()),
                is_dir: false,
                size: 99,
                dst_dir: to(id),
                cleanup: None,
            });
        };
        queue(&mut s, &iso, "box");
        // On the Xbox: the image becomes a folder named after it, and
        // (folders being opened at once) what is in it is queued too.
        assert_eq!(s.jobs[0].src, Loc::Image(iso.clone(), String::new()));
        assert!(s.jobs[0].is_dir && s.jobs[0].expanded);
        assert_eq!(
            s.jobs[0].dst,
            Loc::Remote(Remote::Ftp("box".into()), "/E/Games/Halo 2".into())
        );
        let find =
            |s: &Scheduler, name: &str| s.jobs.iter().find(|j| j.src.name() == name).cloned();
        let names: Vec<_> = s.jobs[1..].iter().map(|j| j.dst.name()).collect();
        assert!(
            ["Empty", "Media", "default.xbe", "a.bin"]
                .iter()
                .all(|n| names.iter().any(|m| m == n))
        );
        // A file goes out as a piece of the image.
        let xbe = find(&s, "default.xbe").unwrap();
        match s.step(&xbe) {
            Step::Upload {
                local,
                range: Some((offset, len)),
                remote,
                ..
            } => {
                assert_eq!(local, iso);
                assert_eq!(remote, "/E/Games/Halo 2/default.xbe");
                let image = crate::xiso::cached(&iso).unwrap();
                let e = image.find("default.xbe").unwrap();
                assert_eq!((offset, len), (e.offset, e.size));
            }
            _ => panic!("expected a ranged upload"),
        }
        let a = find(&s, "a.bin").unwrap();
        assert_eq!(a.dst.name(), "a.bin");
        assert!(matches!(&a.dst, Loc::Remote(_, p) if p == "/E/Games/Halo 2/Media/a.bin"));

        // A folder holding an image sends it as a game folder too.
        let games = dir.join("games");
        std::fs::create_dir_all(&games).unwrap();
        std::fs::copy(&iso, games.join("Other.iso")).unwrap();
        s.command(Command::Enqueue {
            src: Loc::Local(games),
            is_dir: true,
            size: 0,
            dst_dir: to("box"),
            cleanup: None,
        });
        let other = find(&s, "Other").unwrap();
        assert!(other.is_dir && matches!(&other.src, Loc::Image(..)));
        assert!(matches!(&other.dst, Loc::Remote(_, p) if p == "/E/Games/games/Other"));

        // A cut-off image becomes a folder job that fails with the reason.
        let cut = dir.join("Cut.iso");
        std::fs::copy(&iso, &cut).unwrap();
        std::fs::OpenOptions::new().write(true).open(&cut).unwrap().set_len(41 * 2048).unwrap();
        queue(&mut s, &cut, "box");
        let j = s.jobs.last().unwrap();
        assert!(matches!(&j.src, Loc::Image(..)));
        assert!(read_image_dir(&cut, "").unwrap_err().contains("incomplete"));

        // Not a disc image: sent as the file it is. Other servers get the
        // image file itself.
        let before = s.jobs.len();
        queue(&mut s, &plain, "box");
        queue(&mut s, &iso, "nas");
        assert_eq!(s.jobs.len(), before + 2);
        assert_eq!(s.jobs[before].src, Loc::Local(plain));
        assert!(!s.jobs[before].is_dir);
        assert_eq!(s.jobs[before + 1].src, Loc::Local(iso.clone()));
        let _ = std::fs::remove_dir_all(dir);
    }

    #[tokio::test]
    async fn a_staged_folder_is_removed_once_it_has_been_sent() {
        let dir = std::env::temp_dir().join(format!("larnax-staged-{}", fastrand::u64(..)));
        let app = dir.join("Cool");
        std::fs::create_dir_all(&app).unwrap();
        std::fs::write(app.join("default.xbe"), b"x").unwrap();
        let (events, _rx) = mpsc::unbounded_channel();
        let (mut s, _reports) = Scheduler::new(
            EngineConfig {
                queue_file: None,
                staging_dir: dir.join("stage"),
                servers: vec![FtpServer {
                    id: "box".into(),
                    fatx: true,
                    ..FtpServer::default()
                }],
                ..EngineConfig::default()
            },
            events,
        );
        s.command(Command::Enqueue {
            src: Loc::Local(app.clone()),
            is_dir: true,
            size: 1,
            dst_dir: Loc::Remote(Remote::Ftp("box".into()), "/E/Apps".into()),
            cleanup: Some(app.clone()),
        });
        assert_eq!(s.jobs[0].cleanup, Some(app.clone()));
        // Still queued: kept. Once everything is finished: gone.
        s.clean_staging();
        assert!(app.exists());
        for j in &mut s.jobs {
            j.state = JobState::Done(1);
        }
        s.clean_staging();
        assert!(!app.exists());
        let _ = std::fs::remove_dir_all(dir);
    }

    /// Xbins refuses a second connection at the same time, so there is
    /// only ever one Xbins lane.
    #[tokio::test]
    async fn only_one_xbins_lane() {
        let (events, _rx) = mpsc::unbounded_channel();
        let (mut s, _reports) = Scheduler::new(
            EngineConfig {
                queue_file: None,
                ..EngineConfig::default()
            },
            events,
        );
        s.ensure_xbins_lane();
        s.ensure_xbins_lane();
        let xbins = s.lanes.iter().filter(|l| l.at == Remote::Xbins).count();
        assert_eq!(xbins, 1);
    }

    #[test]
    fn queue_round_trips_and_resets_active_jobs() {
        let dir = std::env::temp_dir().join(format!("larnax-test-{}", fastrand::u64(..)));
        let path = dir.join("queue.json");
        let mut a = job(
            Loc::Remote(Remote::Xbins, "/a.zip".into()),
            Loc::Local("a.zip".into()),
            false,
        );
        a.state = JobState::Active {
            lane: 0,
            done: 5,
            total: 10,
            rate: 1.0,
            upload: false,
        };
        let mut b = a.clone();
        b.id = 8;
        b.state = JobState::Done(10);
        save_queue(&path, &[a, b]);
        let loaded = load_queue(&path);
        assert_eq!(loaded.len(), 1, "finished jobs are not saved");
        assert_eq!(loaded[0].state, JobState::Waiting);
        let _ = std::fs::remove_dir_all(dir);
    }
}
