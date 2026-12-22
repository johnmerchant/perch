//! Local copies of alerts: clips of the review items the user chose, saved
//! to a folder on this computer as each one ends, so they outlive the
//! server. One thread does it all, one clip at a time, and only while the
//! feature is on; between clips it sleeps.
//!
//! What it saved is listed in `copies.json` in Perch's data folder. Old
//! clips are deleted from that list alone, and only while they are still
//! the files Perch wrote.

use crate::frigate::{encode, label_name, secs_f64, title_words, whole_secs};
use crate::model::{self, Review, Severity};
use crate::session::Session;
use rustix::fs::{renameat_with, statvfs, RenameFlags, CWD};
use rustix::io::Errno;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::BTreeMap;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, RecvTimeoutError};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// Recordings are written in segments of about ten seconds, some time after
/// they end: the first look for a clip waits this long after its alert.
const FIRST_LOOK: Duration = Duration::from_secs(20);
/// Waits between tries for a clip that isn't there or doesn't come whole.
const RETRIES: [u64; 6] = [20, 30, 60, 120, 300, 900];
/// After this many tries, take a clip whose recording stops short: the
/// camera may record only while something happens.
const PATIENCE: usize = 3;
/// Seconds kept either side of the item, as when playing one.
const PADDING: f64 = 2.0;
/// Alerts missed while Perch was off or offline are fetched if they began
/// no longer ago than this...
const CATCH_UP_SECS: i64 = 3 * 86_400;
/// ... and no more of them than this at once, the newest.
const MOST_WAITING: usize = 200;
/// How often to look for missed alerts and clips past their time, when
/// nothing else happens.
const TICK: Duration = Duration::from_secs(3600);
/// The wait after a problem that no other clip would escape either.
const REST: Duration = Duration::from_secs(300);
/// Leave at least this much of the disk free.
const RESERVE: u64 = 1 << 30;
/// Check the free space this often while writing.
const CHECK_EVERY: u64 = 16 << 20;
/// Frigate cuts a clip before it answers, and a clip may come slowly, but
/// neither for ever.
const ANSWER_WITHIN: Duration = Duration::from_secs(300);
const WHOLE_WITHIN: Duration = Duration::from_secs(1800);

/// What the user chose.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Options {
    pub folder: PathBuf,
    /// Detections as well as alerts.
    pub detections: bool,
    pub skip_cameras: Vec<String>,
    pub skip_labels: Vec<String>,
    pub days: i64,
    pub max_bytes: u64,
}

impl Options {
    pub fn wants(&self, item: &Review) -> bool {
        let mut labels = item.data.objects.iter().chain(&item.data.audio).peekable();
        (item.severity == Severity::Alert
            || (self.detections && item.severity == Severity::Detection))
            && !self.skip_cameras.contains(&item.camera)
            && (labels.peek().is_none()
                || labels.any(|l| {
                    let l = l.strip_suffix("-verified").unwrap_or(l);
                    !self.skip_labels.iter().any(|s| s == l)
                }))
    }
}

/// A clip Perch saved.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
struct Saved {
    path: PathBuf,
    bytes: u64,
    /// When what it shows began.
    start: f64,
}

/// What Perch remembers between runs.
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(default)]
struct Index {
    /// When the feature was turned on: nothing older is fetched.
    since: f64,
    files: Vec<Saved>,
    /// Review items dealt with, and when they began.
    seen: BTreeMap<String, f64>,
    /// A file being written; there when Perch starts, it was cut short.
    partial: Option<PathBuf>,
}

impl Index {
    fn load(file: &Path) -> Self {
        std::fs::read_to_string(file)
            .ok()
            .and_then(|t| serde_json::from_str(&t).ok())
            .unwrap_or_default()
    }

    fn save(&self, file: &Path) -> std::io::Result<()> {
        if let Some(dir) = file.parent() {
            std::fs::create_dir_all(dir)?;
        }
        let tmp = file.with_extension("json.part");
        std::fs::write(&tmp, serde_json::to_string(self)?)?;
        std::fs::rename(tmp, file)
    }
}

/// Where the list is kept.
pub fn index_file() -> Option<PathBuf> {
    let data = std::env::var_os("XDG_DATA_HOME")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".local/share")))?;
    Some(data.join("perch").join("copies.json"))
}

/// The file is still the one Perch wrote: a plain file of the same size.
fn untouched(file: &Saved) -> bool {
    std::fs::symlink_metadata(&file.path).is_ok_and(|m| m.is_file() && m.len() == file.bytes)
}

/// Which of `files` (began, size), have had their `days`, or must go,
/// oldest first, for the rest and `incoming` bytes to fit in `max`.
fn to_delete(files: &[(f64, u64)], now: f64, days: i64, max: u64, incoming: u64) -> Vec<usize> {
    let oldest = now - secs_f64(days.saturating_mul(86_400));
    let mut order: Vec<usize> = (0..files.len()).collect();
    order.sort_by(|a, b| files[*a].0.total_cmp(&files[*b].0));
    let mut total = files
        .iter()
        .fold(incoming, |sum, (_, bytes)| sum.saturating_add(*bytes));
    order.retain(|i| {
        let (start, bytes) = files[*i];
        let goes = start < oldest || total > max;
        if goes {
            total = total.saturating_sub(bytes);
        }
        goes
    });
    order
}

/// `text` made safe as part of a file name: letters, digits and a little
/// punctuation, and not too long.
fn safe(text: &str) -> String {
    let mut out = String::new();
    for c in text.chars() {
        let c = if c.is_alphanumeric() || matches!(c, ' ' | '-' | ',') {
            c
        } else {
            '_'
        };
        if out.len() + c.len_utf8() > 60 {
            break;
        }
        out.push(c);
    }
    out.trim().to_owned()
}

/// "2026-12-21 14.03.22" for a time, local.
fn local_stamp(ts: f64) -> String {
    use cxx_qt_lib::{DateFormat, QDateTime};
    let ago = whole_secs(ts) - QDateTime::current_secs_since_epoch();
    let iso = QDateTime::current_date_time()
        .add_secs(ago)
        .format_enum(DateFormat::ISODate)
        .to_string();
    iso.get(..19)
        .unwrap_or(&iso)
        .replacen('T', " ", 1)
        .replace(':', ".")
}

/// The clip's file name: when, which camera and what, and the end of its
/// id, so two never share a name.
fn file_name(stamp: &str, item: &Review) -> String {
    let mut names: Vec<String> = Vec::new();
    for l in item.data.objects.iter().chain(&item.data.audio) {
        let name = label_name(l.strip_suffix("-verified").unwrap_or(l));
        if !names.contains(&name) {
            names.push(name);
        }
    }
    let id: String = item
        .id
        .chars()
        .filter(char::is_ascii_alphanumeric)
        .collect();
    let id = &id[id.len().saturating_sub(12)..];
    let what = if names.is_empty() {
        "Motion".into()
    } else {
        safe(&names.join(", "))
    };
    format!(
        "{} {} - {what} ({id}).mp4",
        safe(stamp).replace('_', "."),
        safe(&title_words(&item.camera)),
    )
}

/// Bytes free for us where `path` is; None when the filesystem won't say.
fn free_space(path: &Path) -> Option<u64> {
    let fs = statvfs(path).ok()?;
    (fs.f_blocks > 0).then(|| fs.f_bavail.saturating_mul(fs.f_frsize))
}

/// Give `from` the name `to`, unless something has it.
fn rename_new(from: &Path, to: &Path) -> std::io::Result<()> {
    match renameat_with(CWD, from, CWD, to, RenameFlags::NOREPLACE) {
        // Filesystems that can't promise it (FAT, some network and FUSE
        // ones, the Flatpak portal's among them): look first.
        Err(Errno::INVAL | Errno::NOSYS | Errno::OPNOTSUPP) => {
            if std::fs::symlink_metadata(to).is_ok() {
                return Err(std::io::ErrorKind::AlreadyExists.into());
            }
            std::fs::rename(from, to)
        }
        r => r.map_err(Into::into),
    }
}

/// How saving a clip went wrong.
#[derive(Debug, PartialEq)]
enum Fault {
    /// Not there yet, or not whole: try again, so many times.
    Retry(String),
    /// It will never come.
    GiveUp(String),
    /// No clip would fare better now: rest, then try again.
    Rest(String),
    /// Told to stop, or to hold.
    Interrupted,
}

fn disk(what: &str, e: &std::io::Error) -> Fault {
    Fault::Rest(format!("{what}: {e}"))
}

/// For the thread that writes, from outside it.
#[derive(Default)]
struct Signals {
    stop: AtomicBool,
    /// On a metered network that is to be spared.
    hold: AtomicBool,
}

impl Signals {
    fn interrupted(&self) -> bool {
        self.stop.load(Ordering::Relaxed) || self.hold.load(Ordering::Relaxed)
    }
}

enum Message {
    Options(Options),
    /// A review item ended.
    Ended(Review),
    /// Connected to a server, perhaps after a while.
    Connected,
    /// Look at the signals again.
    Wake,
    /// Turned off by the user: next time, start from then.
    Forget,
}

/// How things stand, for showing.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Status {
    pub count: usize,
    pub bytes: u64,
    /// Waiting to be saved.
    pub waiting: usize,
    /// The last file saved, since Perch started.
    pub last: String,
    /// What went wrong last; "" once something goes right.
    pub error: String,
}

struct Job {
    item: Review,
    end: f64,
    due: Instant,
    tries: usize,
}

type Sessions = Box<dyn Fn() -> Option<Arc<Session>> + Send>;

struct Worker {
    options: Options,
    index: Index,
    index_file: PathBuf,
    jobs: Vec<Job>,
    /// Nothing is tried before then.
    rest_until: Option<Instant>,
    signals: Arc<Signals>,
    sessions: Sessions,
    status: Status,
    report: Box<dyn Fn(Status) + Send>,
}

/// Saves copies until dropped.
pub struct Copies {
    tx: mpsc::Sender<Message>,
    signals: Arc<Signals>,
}

impl Drop for Copies {
    fn drop(&mut self) {
        self.signals.stop.store(true, Ordering::Relaxed);
        let _ = self.tx.send(Message::Wake);
    }
}

impl Copies {
    pub fn start(
        options: Options,
        index_file: PathBuf,
        sessions: impl Fn() -> Option<Arc<Session>> + Send + 'static,
        report: impl Fn(Status) + Send + 'static,
    ) -> std::io::Result<Self> {
        let (tx, rx) = mpsc::channel();
        let signals = Arc::new(Signals::default());
        let worker = Worker {
            options,
            index: Index::default(),
            index_file,
            jobs: Vec::new(),
            rest_until: None,
            signals: Arc::clone(&signals),
            sessions: Box::new(sessions),
            status: Status::default(),
            report: Box::new(report),
        };
        std::thread::Builder::new()
            .name("copies".into())
            .spawn(move || worker.run(&rx))?;
        Ok(Self { tx, signals })
    }

    pub fn set_options(&self, options: Options) {
        let _ = self.tx.send(Message::Options(options));
    }

    pub fn set_hold(&self, hold: bool) {
        if self.signals.hold.swap(hold, Ordering::Relaxed) != hold {
            let _ = self.tx.send(Message::Wake);
        }
    }

    pub fn ended(&self, item: Review) {
        let _ = self.tx.send(Message::Ended(item));
    }

    pub fn connected(&self) {
        let _ = self.tx.send(Message::Connected);
    }

    pub fn forget(&self) {
        let _ = self.tx.send(Message::Forget);
    }
}

fn now() -> f64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0.0, |d| d.as_secs_f64())
}

impl Worker {
    fn run(mut self, rx: &mpsc::Receiver<Message>) {
        // Turned off and on again, the last one may still be finishing:
        // only one at a time has the list.
        static ONE: Mutex<()> = Mutex::new(());
        let _one = crate::sync::lock(&ONE);
        self.index = Index::load(&self.index_file);
        if self.index.since <= 0.0 {
            self.index.since = now();
        }
        if let Some(partial) = self.index.partial.take() {
            let _ = std::fs::remove_file(partial);
        }
        self.keep_index();
        self.make_room(0);
        self.catch_up();
        loop {
            self.tell();
            let message = rx.recv_timeout(self.next_wait());
            if self.signals.stop.load(Ordering::Relaxed) {
                if let Ok(Message::Forget) = message {
                    self.forget();
                }
                // One sent just before the end is still in the channel.
                while let Ok(m) = rx.try_recv() {
                    if matches!(m, Message::Forget) {
                        self.forget();
                    }
                }
                return;
            }
            match message {
                Ok(Message::Options(options)) => {
                    let moved = options.folder != self.options.folder;
                    self.options = options;
                    let wanted = &self.options;
                    self.jobs.retain(|j| wanted.wants(&j.item));
                    if moved {
                        self.rest_until = None;
                        self.status.error.clear();
                    }
                    self.make_room(0);
                }
                Ok(Message::Ended(item)) => self.add(item, FIRST_LOOK),
                Ok(Message::Connected) => {
                    self.rest_until = None;
                    // Those of a server left behind are looked up again if
                    // it is this one.
                    self.jobs.clear();
                    self.catch_up();
                }
                Ok(Message::Wake) => {}
                Ok(Message::Forget) => self.forget(),
                Err(RecvTimeoutError::Timeout) => {
                    if self.jobs.is_empty() {
                        self.make_room(0);
                        self.catch_up();
                    } else {
                        self.next_job();
                    }
                }
                Err(RecvTimeoutError::Disconnected) => return,
            }
        }
    }

    fn forget(&mut self) {
        self.index.since = 0.0;
        self.keep_index();
    }

    /// How long to sleep if nobody calls.
    fn next_wait(&self) -> Duration {
        if self.signals.hold.load(Ordering::Relaxed) || (self.sessions)().is_none() {
            return TICK;
        }
        let Some(due) = self.jobs.iter().map(|j| j.due).min() else {
            return TICK;
        };
        self.rest_until
            .map_or(due, |r| due.max(r))
            .saturating_duration_since(Instant::now())
            .min(TICK)
    }

    fn keep_index(&mut self) {
        let oldest = now() - secs_f64(CATCH_UP_SECS + 86_400);
        self.index.seen.retain(|_, start| *start > oldest);
        if let Err(e) = self.index.save(&self.index_file) {
            log::warn!("local copies: their list was not saved: {e}");
        }
    }

    fn tell(&mut self) {
        self.status.count = self.index.files.len();
        self.status.bytes = self.index.files.iter().map(|f| f.bytes).sum();
        self.status.waiting = self.jobs.len();
        (self.report)(self.status.clone());
    }

    /// Queue an item that has ended, if it is wanted and new.
    fn add(&mut self, item: Review, wait: Duration) {
        let Some(end) = item.end_time.filter(|e| e.is_finite()) else {
            return;
        };
        if item.id.is_empty()
            || item.camera.is_empty()
            || !item.start_time.is_finite()
            || !self.options.wants(&item)
            || self.index.seen.contains_key(&item.id)
            || self.jobs.iter().any(|j| j.item.id == item.id)
            || self.jobs.len() >= MOST_WAITING
        {
            return;
        }
        self.jobs.push(Job {
            item,
            end,
            due: Instant::now() + wait,
            tries: 0,
        });
    }

    /// Queue what ended while nobody was listening.
    fn catch_up(&mut self) {
        if self.signals.interrupted() {
            return;
        }
        let Some(session) = (self.sessions)() else {
            return;
        };
        let after = self
            .index
            .since
            .max(now() - secs_f64(CATCH_UP_SECS.min(self.options.days.saturating_mul(86_400))));
        let mut path = format!("/api/review?limit=1000&after={}", whole_secs(after.floor()));
        if !self.options.detections {
            path.push_str("&severity=alert");
        }
        let items = session
            .send("GET", &path, None, &[])
            .ok()
            .filter(|r| r.status().is_success())
            .and_then(|mut r| r.body_mut().read_to_string().ok())
            .and_then(|t| serde_json::from_str::<Value>(&t).ok());
        let Some(items) = items else {
            return;
        };
        let mut items = model::reviews(&items);
        items.retain(|i| i.start_time >= after);
        items.sort_by(|a, b| b.start_time.total_cmp(&a.start_time));
        for item in items {
            // One that has only just ended is not on disk yet.
            let ended = now() - item.end_time.unwrap_or(0.0);
            let wait = FIRST_LOOK.saturating_sub(Duration::from_secs_f64(ended.clamp(0.0, 60.0)));
            self.add(item, wait);
        }
    }

    /// Try the clip that has waited longest.
    fn next_job(&mut self) {
        if self.signals.interrupted() {
            return;
        }
        let Some(session) = (self.sessions)() else {
            return;
        };
        let due = self
            .jobs
            .iter()
            .enumerate()
            .min_by_key(|(_, j)| j.due)
            .map(|(i, _)| i);
        let Some(mut job) = due.map(|i| self.jobs.swap_remove(i)) else {
            return;
        };
        self.rest_until = None;
        let title = file_name(&local_stamp(job.item.start_time), &job.item);
        match self.save(&session, &job, &title) {
            Ok(()) => {
                self.status.error.clear();
                self.done(&job);
            }
            Err(Fault::Interrupted) => self.jobs.push(job),
            Err(Fault::Rest(why)) => {
                log::warn!("local copies: {why}; trying again later");
                self.status.error = why;
                self.rest_until = Some(Instant::now() + REST);
                self.jobs.push(job);
            }
            Err(Fault::Retry(why)) => {
                if let Some(wait) = RETRIES.get(job.tries) {
                    log::debug!("local copies: {title}: {why}");
                    job.tries += 1;
                    job.due = Instant::now() + Duration::from_secs(*wait);
                    self.jobs.push(job);
                } else {
                    self.give_up(&job, &title, &why);
                }
            }
            Err(Fault::GiveUp(why)) => self.give_up(&job, &title, &why),
        }
    }

    fn give_up(&mut self, job: &Job, title: &str, why: &str) {
        log::warn!("local copies: {title}: {why}");
        self.status.error = format!("{title}: {why}");
        self.done(job);
    }

    fn done(&mut self, job: &Job) {
        self.index
            .seen
            .insert(job.item.id.clone(), job.item.start_time);
        self.keep_index();
    }

    /// Whether the recording has reached past the item's end.
    fn check_recorded(&self, session: &Session, job: &Job) -> Result<(), Fault> {
        let (start, end) = (job.item.start_time, job.end);
        let path = format!(
            "/api/{}/recordings?after={}&before={}",
            encode(&job.item.camera),
            whole_secs((start - PADDING).floor()),
            whole_secs((end + 60.0).ceil())
        );
        let mut answer = session
            .send("GET", &path, None, &[])
            .map_err(|e| Fault::Rest(format!("could not reach Frigate: {e}")))?;
        let segments = answer
            .status()
            .is_success()
            .then(|| answer.body_mut().read_to_string().ok())
            .flatten()
            .and_then(|t| serde_json::from_str::<Value>(&t).ok())
            .filter(Value::is_array);
        // A Frigate that can't say: go by the clip alone.
        let Some(segments) = segments else {
            return Ok(());
        };
        let reached = segments
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|s| s["end_time"].as_f64())
            .fold(0.0, f64::max);
        let whole = reached >= end + PADDING || now() - end > 600.0;
        if !whole && job.tries < PATIENCE {
            return Err(Fault::Retry("still being recorded".into()));
        }
        if crate::cases::coverage(&segments, start, end).covered <= 0.0 {
            return Err(Fault::Retry("Frigate has no recording of it".into()));
        }
        Ok(())
    }

    fn save(&mut self, session: &Session, job: &Job, name: &str) -> Result<(), Fault> {
        let folder = self.options.folder.clone();
        if !folder.is_dir() {
            return Err(Fault::Rest(format!(
                "there is no folder {}",
                folder.display()
            )));
        }
        let dest = folder.join(name);
        if std::fs::symlink_metadata(&dest).is_ok() {
            // Saved before, and the list of it lost: leave it be.
            return Ok(());
        }
        self.check_recorded(session, job)?;
        let path = format!(
            "/api/{}/start/{}/end/{}/clip.mp4",
            encode(&job.item.camera),
            whole_secs((job.item.start_time - PADDING).floor()),
            whole_secs((job.end + PADDING).ceil())
        );
        let answer = session
            .send_within("GET", &path, None, &[], ANSWER_WITHIN, WHOLE_WITHIN)
            // It answered a moment ago: this clip's trouble, not all clips'.
            .map_err(|e| Fault::Retry(format!("Frigate did not send it: {e}")))?;
        if !answer.status().is_success() {
            return Err(Fault::Retry(format!(
                "Frigate answered HTTP {}",
                answer.status().as_u16()
            )));
        }
        let mut body = answer.into_body();
        let length = body.content_length();
        if length.is_some_and(|l| l > self.options.max_bytes) {
            return Err(Fault::GiveUp("it is larger than all clips may be".into()));
        }
        self.make_room(length.unwrap_or(0));
        spacious(&folder, length.unwrap_or(0))?;

        let part = folder.join(format!(".{name}.part"));
        self.index.partial = Some(part.clone());
        self.keep_index();
        let reader = body.with_config().limit(u64::MAX).reader();
        let result = self
            .write(reader, length, &part, &folder)
            .and_then(|bytes| match rename_new(&part, &dest) {
                Ok(()) => Ok(Some(bytes)),
                Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => Ok(None),
                Err(e) => Err(disk("could not name the clip", &e)),
            });
        if !matches!(result, Ok(Some(_))) {
            let _ = std::fs::remove_file(&part);
        }
        self.index.partial = None;
        if let Some(bytes) = result? {
            self.index.files.push(Saved {
                path: dest,
                bytes,
                start: job.item.start_time,
            });
            name.clone_into(&mut self.status.last);
            log::info!("local copies: saved {name}");
            // Its size may not have been known before.
            self.make_room(0);
        }
        Ok(())
    }

    /// Write a clip to `part` as it comes; its size.
    fn write(
        &self,
        mut from: impl Read,
        length: Option<u64>,
        part: &Path,
        folder: &Path,
    ) -> Result<u64, Fault> {
        let mut file = std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(part)
            .map_err(|e| disk("could not write to the folder", &e))?;
        let mut buffer = vec![0u8; 64 * 1024];
        let (mut written, mut checked) = (0u64, 0u64);
        let mut head = Vec::new();
        loop {
            if self.signals.interrupted() {
                return Err(Fault::Interrupted);
            }
            let n = match from.read(&mut buffer) {
                Ok(0) => break,
                Ok(n) => n,
                Err(e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
                Err(e) => return Err(Fault::Retry(format!("the clip was cut off: {e}"))),
            };
            if head.len() < 8 {
                head.extend_from_slice(&buffer[..n.min(8)]);
            }
            file.write_all(&buffer[..n])
                .map_err(|e| disk("could not write the clip", &e))?;
            written += n as u64;
            if written > self.options.max_bytes {
                return Err(Fault::GiveUp("it is larger than all clips may be".into()));
            }
            if written - checked >= CHECK_EVERY {
                checked = written;
                spacious(folder, 0)?;
            }
        }
        if length.is_some_and(|l| l != written) {
            return Err(Fault::Retry("the clip was cut off".into()));
        }
        // An MP4 says so in its first box; an error in place of one doesn't.
        if head.get(4..8) != Some(b"ftyp".as_slice()) {
            return Err(Fault::Retry("Frigate sent no video".into()));
        }
        file.sync_all()
            .map_err(|e| disk("could not write the clip", &e))?;
        Ok(written)
    }

    /// Delete clips past their days, and the oldest ones until the rest
    /// and `incoming` bytes fit the limit. Files the user moved, changed
    /// or replaced are the user's: they are only taken off the list.
    fn make_room(&mut self, incoming: u64) {
        let before = self.index.files.len();
        // Of files on a disk that isn't there now, keep track.
        self.index
            .files
            .retain(|f| untouched(f) || !f.path.parent().is_some_and(Path::is_dir));
        let sizes: Vec<(f64, u64)> = self
            .index
            .files
            .iter()
            .map(|f| (f.start, f.bytes))
            .collect();
        let mut gone = to_delete(
            &sizes,
            now(),
            self.options.days,
            self.options.max_bytes,
            incoming,
        );
        gone.sort_unstable();
        for i in gone.into_iter().rev() {
            let file = &self.index.files[i];
            if !untouched(file) {
                continue;
            }
            match std::fs::remove_file(&file.path) {
                Ok(()) => {
                    log::info!("local copies: deleted {}", file.path.display());
                    self.index.files.remove(i);
                }
                Err(e) => log::warn!("local copies: {}: {e}", file.path.display()),
            }
        }
        if self.index.files.len() != before {
            self.keep_index();
        }
    }
}

/// The disk has room for `incoming` bytes and some to spare.
fn spacious(folder: &Path, incoming: u64) -> Result<(), Fault> {
    match free_space(folder) {
        Some(free) if free < RESERVE.saturating_add(incoming) => {
            Err(Fault::Rest("the disk is nearly full".into()))
        }
        _ => Ok(()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    /// A folder of the test's own, gone when dropped.
    struct Scratch(PathBuf);
    impl Scratch {
        fn new(name: &str) -> Self {
            let dir =
                std::env::temp_dir().join(format!("perch-copies-{}-{name}", std::process::id()));
            let _ = std::fs::remove_dir_all(&dir);
            std::fs::create_dir_all(dir.join("clips")).unwrap();
            Self(dir)
        }
        fn clips(&self) -> PathBuf {
            self.0.join("clips")
        }
        fn names(&self) -> Vec<String> {
            let mut all: Vec<String> = std::fs::read_dir(self.clips())
                .unwrap()
                .map(|e| e.unwrap().file_name().into_string().unwrap())
                .collect();
            all.sort();
            all
        }
    }
    impl Drop for Scratch {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    fn item(id: &str, camera: &str, severity: &str, objects: &[&str], start: f64) -> Review {
        model::from_value(&json!({
            "id": id, "camera": camera, "severity": severity, "start_time": start,
            "end_time": start + 10.0, "data": {"objects": objects},
        }))
    }

    /// Frigate, as far as clips go: `clip` answers for each clip asked for.
    fn frigate(
        reviews: Value,
        recorded_to: f64,
        clip: impl Fn(usize) -> (u16, Vec<u8>) + Send + 'static,
    ) -> (Arc<Session>, Arc<tiny_http::Server>) {
        let server = Arc::new(tiny_http::Server::http("127.0.0.1:0").unwrap());
        let port = server.server_addr().to_ip().unwrap().port();
        let serving = Arc::clone(&server);
        std::thread::spawn(move || {
            let mut asked = 0;
            for request in serving.incoming_requests() {
                let url = request.url().to_owned();
                let (status, body) = if url.starts_with("/api/review") {
                    (200, reviews.to_string().into_bytes())
                } else if url.contains("/recordings") {
                    let segments = json!([{"start_time": 0.0, "end_time": recorded_to}]);
                    (200, segments.to_string().into_bytes())
                } else {
                    asked += 1;
                    clip(asked - 1)
                };
                let length = Some(body.len());
                let _ = request.respond(tiny_http::Response::new(
                    status.into(),
                    Vec::new(),
                    std::io::Cursor::new(body),
                    length,
                    None,
                ));
            }
        });
        let base = format!("http://127.0.0.1:{port}");
        (Session::new(&base, "", &base, Vec::new()), server)
    }

    fn video(size: usize) -> Vec<u8> {
        let mut v = b"\0\0\0\x18ftypisom".to_vec();
        v.resize(size, 7);
        v
    }

    fn worker(scratch: &Scratch, session: &Arc<Session>) -> Worker {
        let session = Arc::clone(session);
        Worker {
            options: Options {
                folder: scratch.clips(),
                days: 30,
                max_bytes: 1 << 20,
                ..Options::default()
            },
            index: Index {
                since: 1.0,
                ..Index::default()
            },
            index_file: scratch.0.join("copies.json"),
            jobs: Vec::new(),
            rest_until: None,
            signals: Arc::default(),
            sessions: Box::new(move || Some(Arc::clone(&session))),
            status: Status::default(),
            report: Box::new(|_| {}),
        }
    }

    #[test]
    fn a_clip_is_saved_whole_and_once() {
        let scratch = Scratch::new("saved");
        let t = now() - 100.0;
        let (session, server) = frigate(json!([]), t + 100.0, |_| (200, video(200_000)));
        let mut w = worker(&scratch, &session);
        let i = item("1.5-abcdef", "front_door", "alert", &["person"], t);
        w.add(i.clone(), Duration::ZERO);
        w.next_job();
        let names = scratch.names();
        assert_eq!(names.len(), 1, "{names:?} {}", w.status.error);
        assert!(
            names[0].ends_with(" Front Door - Person (15abcdef).mp4"),
            "{names:?}"
        );
        assert_eq!(
            std::fs::read(scratch.clips().join(&names[0])).unwrap(),
            video(200_000)
        );
        assert_eq!(w.status.last, names[0]);
        // Not again, now or after a restart.
        w.add(i.clone(), Duration::ZERO);
        assert!(w.jobs.is_empty());
        let mut later = worker(&scratch, &session);
        later.index = Index::load(&later.index_file);
        assert_eq!(later.index.files.len(), 1);
        later.add(i, Duration::ZERO);
        assert!(later.jobs.is_empty());
        server.unblock();
    }

    #[test]
    fn failures_leave_nothing_behind_and_are_tried_again() {
        let scratch = Scratch::new("retry");
        let t = now() - 100.0;
        let (session, server) = frigate(json!([]), t + 100.0, |n| match n {
            0 => (404, b"{}".to_vec()),
            // An error in place of a video.
            1 => (200, br#"{"success": false}"#.to_vec()),
            _ => (200, video(1000)),
        });
        let mut w = worker(&scratch, &session);
        w.add(item("1.5-a", "front", "alert", &[], t), Duration::ZERO);
        for tries in 1..=2 {
            w.next_job();
            assert_eq!(scratch.names(), Vec::<String>::new());
            assert_eq!(w.jobs[0].tries, tries);
            assert!(w.jobs[0].due > Instant::now());
        }
        w.next_job();
        assert_eq!(scratch.names().len(), 1);
        assert!(w.jobs.is_empty() && w.index.partial.is_none());
        server.unblock();
    }

    #[test]
    fn a_clip_cut_short_or_too_large_is_refused() {
        let scratch = Scratch::new("short");
        let closed = "http://127.0.0.1:9";
        let mut w = worker(&scratch, &Session::new(closed, "", closed, Vec::new()));
        let part = scratch.0.join("part");
        let mut write = |length, max| {
            let _ = std::fs::remove_file(&part);
            w.options.max_bytes = max;
            w.write(video(1000).as_slice(), length, &part, &scratch.0)
        };
        assert_eq!(write(Some(1000), 5000), Ok(1000));
        assert_eq!(write(None, 5000), Ok(1000));
        assert!(matches!(write(Some(5000), 5000), Err(Fault::Retry(_))));
        assert!(matches!(write(None, 500), Err(Fault::GiveUp(_))));
        // A file already there is never written over.
        let e = w.write(video(9).as_slice(), None, &part, &scratch.0);
        assert!(matches!(e, Err(Fault::Rest(_))));
    }

    #[test]
    fn a_clip_that_never_comes_is_given_up() {
        let scratch = Scratch::new("never");
        let t = now() - 100.0;
        let (session, server) = frigate(json!([]), t + 100.0, |_| (404, Vec::new()));
        let mut w = worker(&scratch, &session);
        w.add(item("1.5-a", "front", "alert", &[], t), Duration::ZERO);
        for _ in 0..=RETRIES.len() {
            assert_eq!(w.jobs.len(), 1);
            w.next_job();
        }
        assert!(w.jobs.is_empty());
        assert!(w.status.error.contains("404"), "{}", w.status.error);
        assert!(w.index.seen.contains_key("1.5-a"));
        server.unblock();
    }

    #[test]
    fn waits_for_the_recording_but_not_for_ever() {
        let scratch = Scratch::new("recording");
        let t = now() - 30.0;
        // Recorded only to the middle of it.
        let (session, server) = frigate(json!([]), t + 5.0, |_| (200, video(1000)));
        let mut w = worker(&scratch, &session);
        w.add(item("1.5-a", "front", "alert", &[], t), Duration::ZERO);
        for _ in 0..PATIENCE {
            w.next_job();
            assert_eq!(scratch.names(), Vec::<String>::new());
        }
        w.next_job();
        assert_eq!(scratch.names().len(), 1);
        server.unblock();
    }

    #[test]
    fn a_server_or_folder_that_is_away_costs_no_tries() {
        let scratch = Scratch::new("away");
        let closed = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let base = format!("http://{}", closed.local_addr().unwrap());
        drop(closed);
        let mut w = worker(&scratch, &Session::new(&base, "", &base, Vec::new()));
        w.add(
            item("1.5-a", "front", "alert", &[], now() - 100.0),
            Duration::ZERO,
        );
        w.next_job();
        assert_eq!((w.jobs.len(), w.jobs[0].tries), (1, 0));
        assert!(w.rest_until.is_some() && w.next_wait() > Duration::from_secs(60));
        w.options.folder = scratch.0.join("unplugged");
        w.next_job();
        assert_eq!((w.jobs.len(), w.jobs[0].tries), (1, 0));
        assert!(w.status.error.contains("no folder"), "{}", w.status.error);
        assert!(!w.options.folder.exists());
    }

    #[test]
    fn catching_up_takes_what_was_missed() {
        let scratch = Scratch::new("catchup");
        let t = now();
        let review = |id: &str, severity: &str, ago: f64, ended: bool| {
            json!({"id": id, "camera": "front", "severity": severity, "start_time": t - ago,
                   "end_time": ended.then_some(t - ago + 10.0), "data": {}})
        };
        let reviews = json!([
            review("missed", "alert", 5000.0, true),
            review("seen", "alert", 4000.0, true),
            review("going", "alert", 20.0, false),
            review("detection", "detection", 5000.0, true),
            review("before", "alert", 9000.0, true),
        ]);
        let (session, server) = frigate(reviews, t, |_| (404, Vec::new()));
        let mut w = worker(&scratch, &session);
        w.index.since = t - 8000.0;
        w.index.seen.insert("seen".into(), t - 4000.0);
        w.catch_up();
        let ids: Vec<&str> = w.jobs.iter().map(|j| j.item.id.as_str()).collect();
        assert_eq!(ids, ["missed"]);
        server.unblock();
    }

    #[test]
    fn choices_are_kept_to() {
        let mut o = Options::default();
        let person = item("a", "front", "alert", &["person-verified"], 0.0);
        let both = item("b", "back", "alert", &["car", "person"], 0.0);
        let motion = item("c", "back", "alert", &[], 0.0);
        let detection = item("d", "front", "detection", &["person"], 0.0);
        assert!(o.wants(&person) && !o.wants(&detection));
        o.detections = true;
        assert!(o.wants(&detection));
        o.skip_labels = vec!["person".into()];
        assert!(!o.wants(&person) && o.wants(&both) && o.wants(&motion));
        o.skip_cameras = vec!["back".into()];
        assert!(!o.wants(&both));
    }

    #[test]
    fn names_are_safe_and_short() {
        let evil = item(
            "../../x",
            "../etc/\u{0}pass\nwd",
            "alert",
            &["a/b", "é😀"],
            0.0,
        );
        let name = file_name("2026-12-21 14.03.22", &evil);
        assert!(
            !name.contains('/') && !name.contains(char::is_control),
            "{name:?}"
        );
        assert!(
            name.starts_with("2026-12-21 14.03.22 ") && name.ends_with("(x).mp4"),
            "{name:?}"
        );
        let long = "ж".repeat(500);
        let long = item("1.5-a", &long, "alert", &[&long], 0.0);
        assert!(file_name("2026-12-21 14.03.22", &long).len() < 200);
    }

    #[test]
    fn nothing_is_written_over() {
        let scratch = Scratch::new("over");
        let (from, to) = (scratch.clips().join("from"), scratch.clips().join("to"));
        std::fs::write(&from, "new").unwrap();
        std::fs::write(&to, "mine").unwrap();
        let e = rename_new(&from, &to).unwrap_err();
        assert_eq!(e.kind(), std::io::ErrorKind::AlreadyExists);
        assert_eq!(std::fs::read_to_string(&to).unwrap(), "mine");
    }

    #[test]
    fn what_to_delete() {
        let day = 86_400.0;
        let files = [(5.0 * day, 10), (1.0 * day, 10), (3.0 * day, 10)];
        let gone = |days, max, incoming| to_delete(&files, 6.0 * day, days, max, incoming);
        assert_eq!(gone(30, 100, 0), Vec::<usize>::new());
        assert_eq!(gone(4, 100, 0), [1]);
        assert_eq!(gone(30, 25, 0), [1]);
        assert_eq!(gone(30, 30, 1), [1]);
        assert_eq!(gone(30, 10, 0), [1, 2]);
        assert_eq!(gone(30, 0, 0), [1, 2, 0]);
    }

    #[test]
    fn only_perchs_own_untouched_files_are_deleted() {
        let scratch = Scratch::new("own");
        let (session, server) = frigate(json!([]), 0.0, |_| (404, Vec::new()));
        let mut w = worker(&scratch, &session);
        let old = now() - 90.0 * 86_400.0;
        let mut saved = |name: &str, bytes: u64| {
            let path = scratch.clips().join(name);
            w.index.files.push(Saved {
                path: path.clone(),
                bytes,
                start: old,
            });
            path
        };
        std::fs::write(saved("ours.mp4", 4), "ours").unwrap();
        std::fs::write(saved("edited.mp4", 4), "edited").unwrap();
        let secret = scratch.0.join("elsewhere");
        std::fs::write(&secret, "1234").unwrap();
        std::os::unix::fs::symlink(&secret, saved("link.mp4", 4)).unwrap();
        saved("moved.mp4", 4);
        let unplugged = scratch.0.join("unplugged/there.mp4");
        w.index.files.push(Saved {
            path: unplugged,
            bytes: 4,
            start: old,
        });
        std::fs::write(scratch.clips().join("theirs.mp4"), "theirs").unwrap();
        w.make_room(0);
        assert_eq!(scratch.names(), ["edited.mp4", "link.mp4", "theirs.mp4"]);
        assert!(secret.exists());
        // Still looked after, for when its disk is back.
        assert_eq!(w.index.files.len(), 1);
        server.unblock();
    }

    #[test]
    fn a_hold_stops_a_clip_and_keeps_it_for_later() {
        let scratch = Scratch::new("hold");
        let t = now() - 100.0;
        let (session, server) = frigate(json!([]), t + 100.0, |_| (200, video(1000)));
        let mut w = worker(&scratch, &session);
        w.add(item("1.5-a", "front", "alert", &[], t), Duration::ZERO);
        w.signals.hold.store(true, Ordering::Relaxed);
        assert_eq!(w.next_wait(), TICK);
        w.next_job();
        assert!(scratch.names().is_empty() && w.jobs.len() == 1);
        // And one it comes in the middle of.
        let job = w.jobs.remove(0);
        assert_eq!(w.save(&session, &job, "clip.mp4"), Err(Fault::Interrupted));
        assert!(scratch.names().is_empty() && w.index.partial.is_none());
        w.jobs.push(job);
        w.signals.hold.store(false, Ordering::Relaxed);
        w.next_job();
        assert_eq!(scratch.names().len(), 1);
        server.unblock();
    }

    #[test]
    fn the_thread_saves_what_it_is_told_and_ends() {
        let scratch = Scratch::new("thread");
        let t = now() - 1000.0;
        let missed = json!([{"id": "1.5-a", "camera": "front", "severity": "alert",
            "start_time": t, "end_time": t + 5.0, "data": {}}]);
        let (session, server) = frigate(missed, now(), |_| (200, video(1000)));
        let index = scratch.0.join("copies.json");
        std::fs::write(&index, json!({"since": t - 1.0}).to_string()).unwrap();
        let options = Options {
            folder: scratch.clips(),
            days: 30,
            max_bytes: 1 << 20,
            ..Options::default()
        };
        let (tx, rx) = mpsc::channel();
        let copies = Copies::start(
            options,
            index.clone(),
            move || Some(Arc::clone(&session)),
            move |s| {
                let _ = tx.send(s);
            },
        )
        .unwrap();
        let saved = rx.iter().find(|s| s.count == 1).unwrap();
        assert_eq!((saved.bytes, saved.waiting), (1000, 0));
        copies.forget();
        drop(copies);
        // The thread, and its sender, are gone.
        while rx.recv().is_ok() {}
        let kept = Index::load(&index);
        assert!(kept.since <= 0.0 && kept.files.len() == 1);
        server.unblock();
    }
}
