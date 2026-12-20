//! FTP browsing, downloads (with resume), uploads and file operations.

use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::str::FromStr;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, SystemTime};

use suppaftp::tokio::AsyncFtpStream;
use suppaftp::types::FileType;
use suppaftp::{FtpError, Status};
use tokio::fs::{self, OpenOptions};
use tokio::io::{AsyncReadExt, AsyncSeekExt, AsyncWriteExt};
use tokio::time::timeout;

const CONNECT_TIMEOUT: Duration = Duration::from_secs(15);
/// A command or a chunk of data taking longer than this counts as a stall.
const IO_TIMEOUT: Duration = Duration::from_secs(60);
const CHUNK: usize = 64 * 1024;

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("timed out")]
    Timeout,
    #[error("login rejected")]
    LoginRejected,
    #[error("FTP: {0}")]
    Ftp(#[from] FtpError),
    #[error("local file: {0}")]
    Io(#[from] std::io::Error),
    #[error("size mismatch: expected {expected} bytes, got {got}")]
    SizeMismatch { expected: u64, got: u64 },
}

pub type Result<T> = std::result::Result<T, Error>;

impl Error {
    /// True when the error says nothing about the file itself, only that the
    /// connection is gone or unusable, so the session should be replaced.
    pub fn is_connection_problem(&self) -> bool {
        match self {
            Error::Timeout | Error::LoginRejected => true,
            Error::Ftp(
                FtpError::ConnectionError(_)
                | FtpError::BadResponse
                | FtpError::DataConnectionAlreadyOpen,
            ) => true,
            Error::Ftp(FtpError::UnexpectedResponse(r)) => {
                // 421 service closing, 425/426 data connection problems, 530 not logged in.
                matches!(r.status.code(), 421 | 425 | 426 | 530)
            }
            _ => false,
        }
    }
}

/// How a download ended without an error.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Outcome {
    /// Finished and checked: the file is in place.
    Complete(u64),
    /// Stopped on request; the `.part` file is kept for resuming.
    Stopped,
}

async fn timed<T, E: Into<Error>>(f: impl Future<Output = std::result::Result<T, E>>) -> Result<T> {
    match timeout(IO_TIMEOUT, f).await {
        Ok(r) => r.map_err(Into::into),
        Err(_) => Err(Error::Timeout),
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EntryKind {
    Dir,
    File,
    Symlink,
}

#[derive(Clone, Debug)]
pub struct Entry {
    pub name: String,
    pub kind: EntryKind,
    pub size: u64,
    pub modified: Option<SystemTime>,
}

pub struct Session {
    ftp: AsyncFtpStream,
    /// Folders this session has already made sure exist.
    made: HashSet<String>,
}

impl Session {
    pub async fn connect(host: &str, port: u16, user: &str, password: &str) -> Result<Self> {
        let mut ftp = match timeout(CONNECT_TIMEOUT, AsyncFtpStream::connect((host, port))).await {
            Ok(r) => r?,
            Err(_) => return Err(Error::Timeout),
        };
        match timed(ftp.login(user, password)).await {
            Err(Error::Ftp(FtpError::UnexpectedResponse(r))) if r.status == Status::NotLoggedIn => {
                return Err(Error::LoginRejected);
            }
            r => r?,
        }
        timed(ftp.transfer_type(FileType::Binary)).await?;
        Ok(Self {
            ftp,
            made: HashSet::new(),
        })
    }

    /// The server's greeting, which some dashboards use to report the free
    /// space on each drive. Empty if it sent none.
    pub fn welcome(&self) -> &str {
        self.ftp.get_welcome_msg().unwrap_or("")
    }

    /// Makes data connections go to the address this session was opened
    /// to, not the one the server names in its passive reply. Consoles and
    /// servers behind NAT often name one that can't be reached.
    pub fn data_to_control_host(&mut self) {
        self.ftp.set_passive_nat_workaround(true);
    }

    /// Lists a folder, sorted with folders first, then by name.
    pub async fn list(&mut self, path: &str) -> Result<Vec<Entry>> {
        // Changing into the folder first copes with names containing spaces,
        // which some servers mishandle as a LIST argument.
        timed(self.ftp.cwd(path)).await?;
        let lines = timed(self.ftp.list(None)).await?;
        let mut entries: Vec<Entry> = lines
            .iter()
            // "total N" is a block-count summary some servers put first.
            .filter(|l| !l.starts_with("total "))
            .filter_map(|l| {
                suppaftp::list::File::from_str(l)
                    .ok()
                    .map(|f| (f, has_placeholder_date(l)))
            })
            .filter(|(f, _)| f.name() != "." && f.name() != "..")
            .map(|(f, placeholder)| Entry {
                name: f.name().to_string(),
                kind: if f.is_directory() {
                    EntryKind::Dir
                } else if f.is_symlink() {
                    EntryKind::Symlink
                } else {
                    EntryKind::File
                },
                size: f.size() as u64,
                modified: if placeholder { None } else { Some(f.modified()) },
            })
            .collect();
        entries.sort_by(|a, b| {
            (b.kind == EntryKind::Dir)
                .cmp(&(a.kind == EntryKind::Dir))
                .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
        });
        Ok(entries)
    }

    pub async fn size(&mut self, remote: &str) -> Result<u64> {
        Ok(timed(self.ftp.size(remote)).await? as u64)
    }

    /// Reads up to `max` bytes from the start of `remote`, then stops the
    /// transfer. `None` means the server says there is no such file.
    pub async fn read_head(&mut self, remote: &str, max: usize) -> Result<Option<Vec<u8>>> {
        self.read_range(remote, 0, max).await
    }

    /// Reads up to `max` bytes of `remote` from `offset` on (REST, RETR,
    /// then ABOR once enough has come). `None` means the server has no
    /// such file, or won't start partway through one.
    pub async fn read_range(
        &mut self,
        remote: &str,
        offset: u64,
        max: usize,
    ) -> Result<Option<Vec<u8>>> {
        if offset > 0 {
            match timed(self.ftp.resume_transfer(offset as usize)).await {
                Ok(()) => {}
                Err(Error::Ftp(FtpError::UnexpectedResponse(r))) if r.status.code() >= 500 => {
                    return Ok(None);
                }
                Err(e) => return Err(e),
            }
        }
        let mut stream = match timed(self.ftp.retr_as_stream(remote)).await {
            Ok(s) => s,
            // 550 not found / not a file, 450 unavailable, 553 bad name.
            Err(Error::Ftp(FtpError::UnexpectedResponse(r)))
                if matches!(r.status.code(), 450 | 550 | 553) =>
            {
                return Ok(None);
            }
            Err(e) => return Err(e),
        };
        let mut data = Vec::with_capacity(max);
        let mut buf = vec![0u8; CHUNK.min(max.max(1))];
        while data.len() < max {
            let want = buf.len().min(max - data.len());
            let n = match timeout(IO_TIMEOUT, stream.read(&mut buf[..want])).await {
                Ok(r) => r?,
                Err(_) => return Err(Error::Timeout),
            };
            if n == 0 {
                timed(stream.finish()).await?;
                return Ok(Some(data));
            }
            data.extend_from_slice(&buf[..n]);
        }
        // Enough. If the file ends right here (an XBE's title image is
        // usually its last section), finish normally: nothing to abort.
        let more = match timeout(IO_TIMEOUT, stream.read(&mut buf[..1])).await {
            Ok(r) => r?,
            Err(_) => return Err(Error::Timeout),
        };
        if more == 0 {
            timed(stream.finish()).await?;
            return Ok(Some(data));
        }
        match timed(self.ftp.abort(stream)).await {
            Ok(()) => {}
            // Xbins answers ABOR with a lone 225.
            Err(Error::Ftp(FtpError::UnexpectedResponse(r)))
                if matches!(r.status.code(), 225 | 226) => {}
            // The control connection may be out of step now: replace it.
            Err(_) => return Err(Error::Ftp(FtpError::BadResponse)),
        }
        self.resync().await?;
        Ok(Some(data))
    }

    /// Brings the control connection back in step after an ABOR. A server
    /// that had already sent the whole file (it sat in network buffers)
    /// answers with two replies, "226 complete" and then "225 nothing to
    /// abort"; `abort` reads only the first. So: NOOP, and if what comes
    /// back is that leftover reply, the NOOP's own "200" is still to read.
    async fn resync(&mut self) -> Result<()> {
        match timed(self.ftp.noop()).await {
            Ok(()) => Ok(()),
            Err(Error::Ftp(FtpError::UnexpectedResponse(r)))
                if matches!(r.status.code(), 225 | 226) =>
            {
                timed(self.ftp.read_response(Status::CommandOk)).await?;
                Ok(())
            }
            Err(_) => Err(Error::Ftp(FtpError::BadResponse)),
        }
    }

    /// Keeps an idle session from timing out.
    pub async fn noop(&mut self) -> Result<()> {
        timed(self.ftp.noop()).await
    }

    /// Downloads `remote` to `local`, resuming from a previous partial
    /// download if there is one. Data goes to `<local>.part` and is renamed
    /// once the size has been checked. `progress` gets (bytes done, total).
    /// Setting `stop` ends the transfer early (between chunks), keeping the
    /// `.part` file, and leaves the session usable.
    pub async fn download(
        &mut self,
        remote: &str,
        local: &Path,
        stop: &AtomicBool,
        mut progress: impl FnMut(u64, u64),
    ) -> Result<Outcome> {
        let total = self.size(remote).await?;
        let part = part_path(local);
        if let Some(dir) = local.parent() {
            fs::create_dir_all(dir).await?;
        }
        let mut offset = fs::metadata(&part).await.map(|m| m.len()).unwrap_or(0);
        if offset > total {
            offset = 0; // the remote file changed; start over
        }

        if offset < total {
            if offset > 0 {
                timed(self.ftp.resume_transfer(offset as usize)).await?;
            }
            let mut stream = match timed(self.ftp.retr_as_stream(remote)).await {
                Ok(s) => s,
                Err(_) if offset > 0 => {
                    // Server refused to resume: start from the beginning.
                    offset = 0;
                    timed(self.ftp.retr_as_stream(remote)).await?
                }
                Err(e) => return Err(e),
            };
            let mut file = OpenOptions::new()
                .create(true)
                .write(true)
                .truncate(offset == 0)
                .append(offset > 0)
                .open(&part)
                .await?;

            let mut buf = vec![0u8; CHUNK];
            let mut done = offset;
            progress(done, total);
            loop {
                if stop.load(Ordering::Relaxed) {
                    file.flush().await?;
                    drop(file);
                    match timed(self.ftp.abort(stream)).await {
                        Ok(()) => {}
                        // Servers confirm ABOR with 226 or, like Xbins, 225;
                        // suppaftp only accepts 226.
                        Err(Error::Ftp(FtpError::UnexpectedResponse(r)))
                            if matches!(r.status.code(), 225 | 226) => {}
                        Err(e) => return Err(e),
                    }
                    return Ok(Outcome::Stopped);
                }
                let n = match timeout(IO_TIMEOUT, stream.read(&mut buf)).await {
                    Ok(r) => r?,
                    Err(_) => return Err(Error::Timeout),
                };
                if n == 0 {
                    break;
                }
                file.write_all(&buf[..n]).await?;
                done += n as u64;
                progress(done, total);
            }
            file.flush().await?;
            drop(file);
            timed(stream.finish()).await?;
        }

        let got = fs::metadata(&part).await?.len();
        if got != total {
            return Err(Error::SizeMismatch {
                expected: total,
                got,
            });
        }
        if fs::metadata(local).await.is_ok() {
            fs::remove_file(local).await?;
        }
        fs::rename(&part, local).await?;
        progress(total, total);
        Ok(Outcome::Complete(total))
    }

    /// Uploads `local` to `remote`, making the folders above it first.
    /// Uploads start from the beginning each time: servers differ too much
    /// in how (and whether) they resume one.
    pub async fn upload(
        &mut self,
        local: &Path,
        remote: &str,
        stop: &AtomicBool,
        progress: impl FnMut(u64, u64),
    ) -> Result<Outcome> {
        let total = fs::metadata(local).await?.len();
        self.upload_range(local, 0, total, remote, stop, progress)
            .await
    }

    /// Sends `len` bytes of `local` from `offset` on as `remote`: one file
    /// out of a disc image, say.
    pub async fn upload_range(
        &mut self,
        local: &Path,
        offset: u64,
        len: u64,
        remote: &str,
        stop: &AtomicBool,
        mut progress: impl FnMut(u64, u64),
    ) -> Result<Outcome> {
        let total = len;
        if let Some((parent, _)) = remote.rsplit_once('/')
            && !parent.is_empty()
        {
            self.mkdir_all(parent).await?;
        }
        let mut file = fs::File::open(local).await?;
        if offset > 0 {
            file.seek(std::io::SeekFrom::Start(offset)).await?;
        }
        let mut stream = timed(self.ftp.put_with_stream(remote)).await?;
        let mut buf = vec![0u8; CHUNK];
        let mut done = 0u64;
        progress(done, total);
        loop {
            if stop.load(Ordering::Relaxed) {
                match timed(self.ftp.abort(stream)).await {
                    Ok(()) => {}
                    Err(Error::Ftp(FtpError::UnexpectedResponse(r)))
                        if matches!(r.status.code(), 225 | 226 | 426) => {}
                    Err(e) => return Err(e),
                }
                return Ok(Outcome::Stopped);
            }
            let want = (total - done).min(buf.len() as u64) as usize;
            if want == 0 {
                break;
            }
            let n = file.read(&mut buf[..want]).await?;
            if n == 0 {
                // The file ends before the length it was said to have.
                return Err(Error::Io(std::io::ErrorKind::UnexpectedEof.into()));
            }
            match timeout(IO_TIMEOUT, stream.write_all(&buf[..n])).await {
                Ok(r) => r?,
                Err(_) => return Err(Error::Timeout),
            }
            done += n as u64;
            progress(done, total);
        }
        match timeout(IO_TIMEOUT, stream.flush()).await {
            Ok(r) => r?,
            Err(_) => return Err(Error::Timeout),
        }
        timed(stream.finish()).await?;
        // Check the size where the server can tell us.
        if let Ok(got) = self.size(remote).await
            && got != total
        {
            return Err(Error::SizeMismatch {
                expected: total,
                got,
            });
        }
        progress(total, total);
        Ok(Outcome::Complete(total))
    }

    /// Makes `path` and any folders above it that are missing.
    pub async fn mkdir_all(&mut self, path: &str) -> Result<()> {
        let mut cur = String::new();
        for part in path.split('/').filter(|p| !p.is_empty()) {
            cur.push('/');
            cur.push_str(part);
            if self.made.contains(&cur) {
                continue;
            }
            // Fails when the folder exists already, which is fine; a real
            // problem shows up when the upload itself is refused.
            let _ = timed(self.ftp.mkdir(&cur)).await;
            self.made.insert(cur.clone());
        }
        Ok(())
    }

    pub async fn mkdir(&mut self, path: &str) -> Result<()> {
        timed(self.ftp.mkdir(path)).await
    }

    pub async fn rename(&mut self, from: &str, to: &str) -> Result<()> {
        timed(self.ftp.rename(from, to)).await
    }

    pub async fn delete_file(&mut self, path: &str) -> Result<()> {
        timed(self.ftp.rm(path)).await
    }

    /// Deletes a folder and everything in it.
    pub async fn delete_dir_all(&mut self, path: &str) -> Result<()> {
        let entries = self.list(path).await?;
        for e in entries {
            let child = join(path, &e.name);
            match e.kind {
                EntryKind::Dir => Box::pin(self.delete_dir_all(&child)).await?,
                EntryKind::File | EntryKind::Symlink => self.delete_file(&child).await?,
            }
        }
        // Step out of the folder first: some servers won't remove the
        // current directory.
        timed(self.ftp.cwd("/")).await?;
        timed(self.ftp.rmdir(path)).await?;
        let inside = format!("{}/", path.trim_end_matches('/'));
        self.made.retain(|m| m != path && !m.starts_with(&inside));
        Ok(())
    }

    pub async fn quit(mut self) {
        let _ = timeout(Duration::from_secs(5), self.ftp.quit()).await;
    }
}

/// Whether a listing line carries "Jan 01 00:00", the date UnleashX gives
/// every entry. It isn't a real date, so none is better than a wrong one.
fn has_placeholder_date(line: &str) -> bool {
    let words: Vec<&str> = line.split_whitespace().collect();
    words.windows(3).any(|w| {
        w[0].eq_ignore_ascii_case("jan") && matches!(w[1], "1" | "01") && w[2] == "00:00"
    })
}

pub fn part_path(local: &Path) -> PathBuf {
    let mut name = local.file_name().unwrap_or_default().to_os_string();
    name.push(".part");
    local.with_file_name(name)
}

/// The folder above a remote path; `/` for anything at the top.
pub fn parent(path: &str) -> String {
    match path.trim_end_matches('/').rsplit_once('/') {
        Some((p, _)) if !p.is_empty() => p.to_string(),
        _ => "/".to_string(),
    }
}

/// Joins an FTP folder path and a name with exactly one `/`.
pub fn join(dir: &str, name: &str) -> String {
    if dir.ends_with('/') {
        format!("{dir}{name}")
    } else {
        format!("{dir}/{name}")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn joins_paths() {
        assert_eq!(join("/", "a"), "/a");
        assert_eq!(join("/a", "b"), "/a/b");
        assert_eq!(join("/a/", "b"), "/a/b");
    }

    #[test]
    fn unleashx_placeholder_dates_are_spotted() {
        assert!(has_placeholder_date(
            "drwxr-xr-x 1 root root 0 Jan 01 00:00 Games"
        ));
        assert!(has_placeholder_date("-rw-r--r-- 1 x x 12 Jan  1 00:00 a.xbe"));
        // A real date, or a file that merely has the words in its name.
        assert!(!has_placeholder_date("-rw-r--r-- 1 x x 12 Mar 03 10:22 a.xbe"));
        assert!(!has_placeholder_date("-rw-r--r-- 1 x x 12 Jan 01 2005 a.xbe"));
        assert!(!has_placeholder_date("-rw-r--r-- 1 x x 12 Feb 11 09:00 Jan 1 00:0"));
    }

    #[test]
    fn part_path_appends_suffix() {
        assert_eq!(
            part_path(Path::new("x/file.zip")),
            PathBuf::from("x/file.zip.part")
        );
    }
}
