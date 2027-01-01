use crate::frigate::{encode, label_name, secs_f64, title_words, whole_secs};
use crate::model::{self, Review, Severity};
use crate::session::Session;
use openssl::sha::Sha256;
use rustix::fs::statvfs;
#[cfg(not(target_os = "freebsd"))]
use rustix::fs::{renameat_with, RenameFlags, CWD};
#[cfg(not(target_os = "freebsd"))]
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

const WAIT_FOR_RECORDING_ON_DISK: Duration = Duration::from_secs(20);
const RETRY_WAITS_SECONDS: [u64; 6] = [20, 30, 60, 120, 300, 900];
const TRIES_BEFORE_TAKING_IT_SHORT: usize = 3;
const PADDING_SECONDS: f64 = 2.0;
const CATCH_UP_SECONDS: i64 = 3 * 86_400;
const MAX_WAITING: usize = 200;
const IDLE_LOOK_INTERVAL: Duration = Duration::from_hours(1);
const REST_WHEN_NO_CLIP_WOULD_DO: Duration = Duration::from_mins(5);
const DISK_BYTES_LEFT_FREE: u64 = 1 << 30;
const BYTES_BETWEEN_SPACE_CHECKS: u64 = 16 << 20;
const CLIP_ANSWERED_WITHIN: Duration = Duration::from_mins(5);
const CLIP_WHOLE_WITHIN: Duration = Duration::from_mins(30);

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Options {
    pub folder: PathBuf,
    pub detections_too: bool,
    pub skip_cameras: Vec<String>,
    pub skip_labels: Vec<String>,
    pub days: i64,
    pub max_bytes: u64,
}

impl Options {
    pub fn wants(&self, item: &Review) -> bool {
        let mut labels = item.data.objects.iter().chain(&item.data.audio).peekable();
        (item.severity == Severity::Alert
            || (self.detections_too && item.severity == Severity::Detection))
            && !self.skip_cameras.contains(&item.camera)
            && (labels.peek().is_none()
                || labels.any(|l| {
                    let l = l.strip_suffix("-verified").unwrap_or(l);
                    !self.skip_labels.iter().any(|s| s == l)
                }))
    }
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
struct Saved {
    path: PathBuf,
    bytes: u64,
    start: f64,
    #[serde(default)]
    sha256: Option<String>,
}

#[derive(Debug, PartialEq)]
struct Written {
    bytes: u64,
    sha256: String,
}

#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(default)]
struct Index {
    since: f64,
    files: Vec<Saved>,
    seen: BTreeMap<String, f64>,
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
        crate::files::replace_private(file, &serde_json::to_string(self)?)
    }
}

pub fn index_file() -> Option<PathBuf> {
    use etcetera::BaseStrategy as _;
    Some(
        etcetera::choose_base_strategy()
            .ok()?
            .data_dir()
            .join("perch")
            .join("copies.json"),
    )
}

fn looks_as_perch_wrote_it(file: &Saved) -> bool {
    std::fs::symlink_metadata(&file.path).is_ok_and(|m| m.is_file() && m.len() == file.bytes)
}

fn holds_what_perch_wrote(file: &Saved) -> std::io::Result<bool> {
    match &file.sha256 {
        Some(written) => Ok(sha256_of(&file.path)? == *written),
        None => Ok(true),
    }
}

fn sha256_of(path: &Path) -> std::io::Result<String> {
    let mut file = std::fs::File::open(path)?;
    let mut buffer = vec![0u8; 64 * 1024];
    let mut sha = Sha256::new();
    loop {
        match file.read(&mut buffer) {
            Ok(0) => return Ok(hex::encode(sha.finish())),
            Ok(n) => sha.update(&buffer[..n]),
            Err(e) if e.kind() == std::io::ErrorKind::Interrupted => {}
            Err(e) => return Err(e),
        }
    }
}

fn expired_or_over_the_limit(
    files: &[(f64, u64)],
    now: f64,
    days: i64,
    max: u64,
    incoming: u64,
) -> Vec<usize> {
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

fn safe_in_a_file_name(text: &str) -> String {
    let mut out = String::new();
    for c in crate::files::sanitized_name(text).chars() {
        if out.len() + c.len_utf8() > 60 {
            break;
        }
        out.push(c);
    }
    out.trim().to_owned()
}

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
        safe_in_a_file_name(&names.join(", "))
    };
    format!(
        "{} {} - {what} ({id}).mp4",
        safe_in_a_file_name(stamp).replace('_', "."),
        safe_in_a_file_name(&title_words(&item.camera)),
    )
}

fn free_space_if_told(path: &Path) -> Option<u64> {
    let fs = statvfs(path).ok()?;
    (fs.f_blocks > 0).then(|| fs.f_bavail.saturating_mul(fs.f_frsize))
}

#[cfg(not(target_os = "freebsd"))]
fn rename_unless_taken(from: &Path, to: &Path) -> std::io::Result<()> {
    match renameat_with(CWD, from, CWD, to, RenameFlags::NOREPLACE) {
        Err(e) if filesystem_cannot_promise_that(e) => look_then_rename(from, to),
        r => r.map_err(Into::into),
    }
}

#[cfg(target_os = "freebsd")]
fn rename_unless_taken(from: &Path, to: &Path) -> std::io::Result<()> {
    link_then_unlink(from, to)
}

#[cfg(any(test, target_os = "freebsd"))]
fn link_then_unlink(from: &Path, to: &Path) -> std::io::Result<()> {
    match std::fs::hard_link(from, to) {
        Ok(()) => {
            let _ = std::fs::remove_file(from);
            Ok(())
        }
        Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => Err(e),
        Err(_no_hard_links_here) => look_then_rename(from, to),
    }
}

#[cfg(not(target_os = "freebsd"))]
fn filesystem_cannot_promise_that(e: Errno) -> bool {
    matches!(e, Errno::INVAL | Errno::NOSYS | Errno::OPNOTSUPP)
}

fn look_then_rename(from: &Path, to: &Path) -> std::io::Result<()> {
    if std::fs::symlink_metadata(to).is_ok() {
        return Err(std::io::ErrorKind::AlreadyExists.into());
    }
    std::fs::rename(from, to)
}

#[derive(Debug, PartialEq)]
enum Fault {
    RetryThisClip(String),
    NeverComing(String),
    NoClipWouldDo(String),
    Interrupted,
}

fn disk(what: &str, e: &std::io::Error) -> Fault {
    Fault::NoClipWouldDo(format!("{what}: {e}"))
}

#[derive(Default)]
struct Signals {
    stop: AtomicBool,
    hold_while_metered: AtomicBool,
}

impl Signals {
    fn interrupted(&self) -> bool {
        self.stop.load(Ordering::Relaxed) || self.hold_while_metered.load(Ordering::Relaxed)
    }
}

enum Message {
    Options(Options),
    ReviewEnded(Review),
    Connected,
    LookAtSignals,
    StartAfreshNextTime,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Status {
    pub count: usize,
    pub bytes: u64,
    pub waiting: usize,
    pub last_saved: String,
    pub last_error: String,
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
    rest_until: Option<Instant>,
    signals: Arc<Signals>,
    sessions: Sessions,
    status: Status,
    report: Box<dyn Fn(Status) + Send>,
}

pub struct Copies {
    tx: mpsc::Sender<Message>,
    signals: Arc<Signals>,
}

impl Drop for Copies {
    fn drop(&mut self) {
        self.signals.stop.store(true, Ordering::Relaxed);
        let _ = self.tx.send(Message::LookAtSignals);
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
        if self
            .signals
            .hold_while_metered
            .swap(hold, Ordering::Relaxed)
            != hold
        {
            let _ = self.tx.send(Message::LookAtSignals);
        }
    }

    pub fn ended(&self, item: Review) {
        let _ = self.tx.send(Message::ReviewEnded(item));
    }

    pub fn connected(&self) {
        let _ = self.tx.send(Message::Connected);
    }

    pub fn start_afresh_next_time(&self) {
        let _ = self.tx.send(Message::StartAfreshNextTime);
    }
}

fn now() -> f64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0.0, |d| d.as_secs_f64())
}

impl Worker {
    fn run(mut self, rx: &mpsc::Receiver<Message>) {
        static ONLY_ONE_HAS_THE_LIST: Mutex<()> = Mutex::new(());
        let _the_list = crate::sync::lock(&ONLY_ONE_HAS_THE_LIST);
        self.index = Index::load(&self.index_file);
        if self.index.since <= 0.0 {
            self.index.since = now();
        }
        if let Some(partial) = self.index.partial.take() {
            let _ = std::fs::remove_file(partial);
        }
        self.keep_index();
        self.make_room(0);
        self.fingerprint_those_saved_without();
        self.catch_up();
        loop {
            self.tell();
            let message = rx.recv_timeout(self.next_wait());
            if self.signals.stop.load(Ordering::Relaxed) {
                if let Ok(Message::StartAfreshNextTime) = message {
                    self.start_afresh_next_time();
                }
                while let Ok(sent_just_before_the_end) = rx.try_recv() {
                    if matches!(sent_just_before_the_end, Message::StartAfreshNextTime) {
                        self.start_afresh_next_time();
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
                        self.status.last_error.clear();
                    }
                    self.make_room(0);
                }
                Ok(Message::ReviewEnded(item)) => self.add(item, WAIT_FOR_RECORDING_ON_DISK),
                Ok(Message::Connected) => {
                    self.rest_until = None;
                    self.queue_afresh_for_this_server();
                }
                Ok(Message::LookAtSignals) => {}
                Ok(Message::StartAfreshNextTime) => self.start_afresh_next_time(),
                Err(RecvTimeoutError::Timeout) => {
                    if self.jobs.is_empty() {
                        self.make_room(0);
                        self.fingerprint_those_saved_without();
                        self.catch_up();
                    } else {
                        self.next_job();
                    }
                }
                Err(RecvTimeoutError::Disconnected) => return,
            }
        }
    }

    fn start_afresh_next_time(&mut self) {
        self.index.since = 0.0;
        self.keep_index();
    }

    fn next_wait(&self) -> Duration {
        if self.signals.hold_while_metered.load(Ordering::Relaxed) || (self.sessions)().is_none() {
            return IDLE_LOOK_INTERVAL;
        }
        let Some(due) = self.jobs.iter().map(|j| j.due).min() else {
            return IDLE_LOOK_INTERVAL;
        };
        self.rest_until
            .map_or(due, |r| due.max(r))
            .saturating_duration_since(Instant::now())
            .min(IDLE_LOOK_INTERVAL)
    }

    fn keep_index(&mut self) {
        let oldest = now() - secs_f64(CATCH_UP_SECONDS + 86_400);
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
            || self.jobs.len() >= MAX_WAITING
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

    fn queue_afresh_for_this_server(&mut self) {
        self.jobs.clear();
        self.catch_up();
    }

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
            .max(now() - secs_f64(CATCH_UP_SECONDS.min(self.options.days.saturating_mul(86_400))));
        let mut path = format!("/api/review?limit=1000&after={}", whole_secs(after.floor()));
        if !self.options.detections_too {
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
            let ended_seconds_ago = now() - item.end_time.unwrap_or(0.0);
            let until_on_disk = WAIT_FOR_RECORDING_ON_DISK
                .saturating_sub(Duration::from_secs_f64(ended_seconds_ago.clamp(0.0, 60.0)));
            self.add(item, until_on_disk);
        }
    }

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
                self.status.last_error.clear();
                self.done(&job);
            }
            Err(Fault::Interrupted) => self.jobs.push(job),
            Err(Fault::NoClipWouldDo(why)) => {
                log::warn!("local copies: {why}; trying again later");
                self.status.last_error = why;
                self.rest_until = Some(Instant::now() + REST_WHEN_NO_CLIP_WOULD_DO);
                self.jobs.push(job);
            }
            Err(Fault::RetryThisClip(why)) => {
                if let Some(wait) = RETRY_WAITS_SECONDS.get(job.tries) {
                    log::debug!("local copies: {title}: {why}");
                    job.tries += 1;
                    job.due = Instant::now() + Duration::from_secs(*wait);
                    self.jobs.push(job);
                } else {
                    self.give_up(&job, &title, &why);
                }
            }
            Err(Fault::NeverComing(why)) => self.give_up(&job, &title, &why),
        }
    }

    fn give_up(&mut self, job: &Job, title: &str, why: &str) {
        log::warn!("local copies: {title}: {why}");
        self.status.last_error = format!("{title}: {why}");
        self.done(job);
    }

    fn done(&mut self, job: &Job) {
        self.index
            .seen
            .insert(job.item.id.clone(), job.item.start_time);
        self.keep_index();
    }

    fn check_recorded(&self, session: &Session, job: &Job) -> Result<(), Fault> {
        let (start, end) = (job.item.start_time, job.end);
        let path = format!(
            "/api/{}/recordings?after={}&before={}",
            encode(&job.item.camera),
            whole_secs((start - PADDING_SECONDS).floor()),
            whole_secs((end + 60.0).ceil())
        );
        let mut answer = session
            .send("GET", &path, None, &[])
            .map_err(|e| Fault::NoClipWouldDo(format!("could not reach Frigate: {e}")))?;
        let segments_if_frigate_can_say = answer
            .status()
            .is_success()
            .then(|| answer.body_mut().read_to_string().ok())
            .flatten()
            .and_then(|t| serde_json::from_str::<Value>(&t).ok())
            .filter(Value::is_array);
        let Some(segments) = segments_if_frigate_can_say else {
            return Ok(());
        };
        let reached = segments
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|s| s["end_time"].as_f64())
            .fold(0.0, f64::max);
        let whole = reached >= end + PADDING_SECONDS || now() - end > 600.0;
        if !whole && job.tries < TRIES_BEFORE_TAKING_IT_SHORT {
            return Err(Fault::RetryThisClip("still being recorded".into()));
        }
        if crate::cases::coverage(&segments, start, end).covered <= 0.0 {
            return Err(Fault::RetryThisClip(
                "Frigate has no recording of it".into(),
            ));
        }
        Ok(())
    }

    fn save(&mut self, session: &Session, job: &Job, name: &str) -> Result<(), Fault> {
        let folder = self.options.folder.clone();
        if !folder.is_dir() {
            return Err(Fault::NoClipWouldDo(format!(
                "there is no folder {}",
                folder.display()
            )));
        }
        let dest = folder.join(name);
        let saved_before_the_list_was_lost = std::fs::symlink_metadata(&dest).is_ok();
        if saved_before_the_list_was_lost {
            return Ok(());
        }
        self.check_recorded(session, job)?;
        let path = format!(
            "/api/{}/start/{}/end/{}/clip.mp4",
            encode(&job.item.camera),
            whole_secs((job.item.start_time - PADDING_SECONDS).floor()),
            whole_secs((job.end + PADDING_SECONDS).ceil())
        );
        let answer = session
            .send_within(
                "GET",
                &path,
                None,
                &[],
                CLIP_ANSWERED_WITHIN,
                CLIP_WHOLE_WITHIN,
            )
            .map_err(|e| Fault::RetryThisClip(format!("Frigate did not send it: {e}")))?;
        if !answer.status().is_success() {
            return Err(Fault::RetryThisClip(format!(
                "Frigate answered HTTP {}",
                answer.status().as_u16()
            )));
        }
        let mut body = answer.into_body();
        let length = body.content_length();
        if length.is_some_and(|l| l > self.options.max_bytes) {
            return Err(Fault::NeverComing(
                "it is larger than all clips may be".into(),
            ));
        }
        self.make_room(length.unwrap_or(0));
        check_disk_has_room(&folder, length.unwrap_or(0))?;

        let part = folder.join(format!(".{name}.part"));
        self.index.partial = Some(part.clone());
        self.keep_index();
        let reader = body.with_config().limit(u64::MAX).reader();
        let result = self
            .write(reader, length, &part, &folder)
            .and_then(|written| match rename_unless_taken(&part, &dest) {
                Ok(()) => Ok(Some(written)),
                Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => Ok(None),
                Err(e) => Err(disk("could not name the clip", &e)),
            });
        if !matches!(result, Ok(Some(_))) {
            let _ = std::fs::remove_file(&part);
        }
        self.index.partial = None;
        if let Some(Written { bytes, sha256 }) = result? {
            self.index.files.push(Saved {
                path: dest,
                bytes,
                start: job.item.start_time,
                sha256: Some(sha256),
            });
            name.clone_into(&mut self.status.last_saved);
            log::info!("local copies: saved {name}");
            self.make_room(0);
        }
        Ok(())
    }

    fn write(
        &self,
        mut from: impl Read,
        length: Option<u64>,
        part: &Path,
        folder: &Path,
    ) -> Result<Written, Fault> {
        let mut file = std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(part)
            .map_err(|e| disk("could not write to the folder", &e))?;
        let mut buffer = vec![0u8; 64 * 1024];
        let (mut written, mut checked) = (0u64, 0u64);
        let mut first_box = Vec::new();
        let mut sha = Sha256::new();
        loop {
            if self.signals.interrupted() {
                return Err(Fault::Interrupted);
            }
            let n = match from.read(&mut buffer) {
                Ok(0) => break,
                Ok(n) => n,
                Err(e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
                Err(e) => return Err(Fault::RetryThisClip(format!("the clip was cut off: {e}"))),
            };
            if first_box.len() < 8 {
                first_box.extend_from_slice(&buffer[..n.min(8)]);
            }
            file.write_all(&buffer[..n])
                .map_err(|e| disk("could not write the clip", &e))?;
            sha.update(&buffer[..n]);
            written += n as u64;
            if written > self.options.max_bytes {
                return Err(Fault::NeverComing(
                    "it is larger than all clips may be".into(),
                ));
            }
            if written - checked >= BYTES_BETWEEN_SPACE_CHECKS {
                checked = written;
                check_disk_has_room(folder, 0)?;
            }
        }
        if length.is_some_and(|l| l != written) {
            return Err(Fault::RetryThisClip("the clip was cut off".into()));
        }
        let is_mp4 = first_box.get(4..8) == Some(b"ftyp".as_slice());
        if !is_mp4 {
            return Err(Fault::RetryThisClip("Frigate sent no video".into()));
        }
        file.sync_all()
            .map_err(|e| disk("could not write the clip", &e))?;
        Ok(Written {
            bytes: written,
            sha256: hex::encode(sha.finish()),
        })
    }

    fn fingerprint_those_saved_without(&mut self) {
        let mut changed = false;
        for file in self.index.files.iter_mut().filter(|f| f.sha256.is_none()) {
            if self.signals.stop.load(Ordering::Relaxed) {
                break;
            }
            if looks_as_perch_wrote_it(file) {
                file.sha256 = sha256_of(&file.path).ok();
                changed |= file.sha256.is_some();
            }
        }
        if changed {
            self.keep_index();
        }
    }

    fn make_room(&mut self, incoming: u64) {
        let before = self.index.files.len();
        let on_an_absent_disk = |f: &Saved| !f.path.parent().is_some_and(Path::is_dir);
        self.index
            .files
            .retain(|f| looks_as_perch_wrote_it(f) || on_an_absent_disk(f));
        let sizes: Vec<(f64, u64)> = self
            .index
            .files
            .iter()
            .map(|f| (f.start, f.bytes))
            .collect();
        let mut gone = expired_or_over_the_limit(
            &sizes,
            now(),
            self.options.days,
            self.options.max_bytes,
            incoming,
        );
        gone.sort_unstable();
        for i in gone.into_iter().rev() {
            let file = &self.index.files[i];
            if !looks_as_perch_wrote_it(file) {
                continue;
            }
            let deleted_if_perchs = holds_what_perch_wrote(file).and_then(|perchs| {
                if perchs {
                    std::fs::remove_file(&file.path)?;
                }
                Ok(perchs)
            });
            match deleted_if_perchs {
                Ok(perchs) => {
                    let what = if perchs { "deleted" } else { "no longer ours:" };
                    log::info!("local copies: {what} {}", file.path.display());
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

fn check_disk_has_room(folder: &Path, incoming: u64) -> Result<(), Fault> {
    match free_space_if_told(folder) {
        Some(free) if free < DISK_BYTES_LEFT_FREE.saturating_add(incoming) => {
            Err(Fault::NoClipWouldDo("the disk is nearly full".into()))
        }
        _ => Ok(()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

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
    fn a_clip_is_saved_whole_and_once_even_after_a_restart() {
        let scratch = Scratch::new("saved");
        let t = now() - 100.0;
        let (session, server) = frigate(json!([]), t + 100.0, |_| (200, video(200_000)));
        let mut w = worker(&scratch, &session);
        let i = item("1.5-abcdef", "front_door", "alert", &["person"], t);
        w.add(i.clone(), Duration::ZERO);
        w.next_job();
        let names = scratch.names();
        assert_eq!(names.len(), 1, "{names:?} {}", w.status.last_error);
        assert!(
            names[0].ends_with(" Front Door - Person (15abcdef).mp4"),
            "{names:?}"
        );
        assert_eq!(
            std::fs::read(scratch.clips().join(&names[0])).unwrap(),
            video(200_000)
        );
        assert_eq!(w.status.last_saved, names[0]);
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
        let error_in_place_of_a_video = br#"{"success": false}"#;
        let (session, server) = frigate(json!([]), t + 100.0, |n| match n {
            0 => (404, b"{}".to_vec()),
            1 => (200, error_in_place_of_a_video.to_vec()),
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
                .map(|written| written.bytes)
        };
        assert_eq!(write(Some(1000), 5000), Ok(1000));
        assert_eq!(write(None, 5000), Ok(1000));
        assert!(matches!(
            write(Some(5000), 5000),
            Err(Fault::RetryThisClip(_))
        ));
        assert!(matches!(write(None, 500), Err(Fault::NeverComing(_))));
    }

    #[test]
    fn a_file_already_there_is_never_written_over() {
        let scratch = Scratch::new("there");
        let closed = "http://127.0.0.1:9";
        let w = worker(&scratch, &Session::new(closed, "", closed, Vec::new()));
        let part = scratch.0.join("part");
        std::fs::write(&part, "mine").unwrap();
        let e = w.write(video(9).as_slice(), None, &part, &scratch.0);
        assert!(matches!(e, Err(Fault::NoClipWouldDo(_))));
        assert_eq!(std::fs::read_to_string(&part).unwrap(), "mine");
    }

    #[test]
    fn a_clip_that_never_comes_is_given_up() {
        let scratch = Scratch::new("never");
        let t = now() - 100.0;
        let (session, server) = frigate(json!([]), t + 100.0, |_| (404, Vec::new()));
        let mut w = worker(&scratch, &session);
        w.add(item("1.5-a", "front", "alert", &[], t), Duration::ZERO);
        for _ in 0..=RETRY_WAITS_SECONDS.len() {
            assert_eq!(w.jobs.len(), 1);
            w.next_job();
        }
        assert!(w.jobs.is_empty());
        assert!(
            w.status.last_error.contains("404"),
            "{}",
            w.status.last_error
        );
        assert!(w.index.seen.contains_key("1.5-a"));
        server.unblock();
    }

    #[test]
    fn waits_for_the_recording_but_not_for_ever() {
        let scratch = Scratch::new("recording");
        let t = now() - 30.0;
        let the_middle_of_it = t + 5.0;
        let (session, server) = frigate(json!([]), the_middle_of_it, |_| (200, video(1000)));
        let mut w = worker(&scratch, &session);
        w.add(item("1.5-a", "front", "alert", &[], t), Duration::ZERO);
        for _ in 0..TRIES_BEFORE_TAKING_IT_SHORT {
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
        assert!(
            w.status.last_error.contains("no folder"),
            "{}",
            w.status.last_error
        );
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
        o.detections_too = true;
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
    fn names_differ_by_the_end_of_the_id() {
        let name = |id| file_name("2026-12-21 14.03.22", &item(id, "front", "alert", &[], 0.0));
        assert_ne!(name("1.5-abcdef"), name("1.5-abcdeg"));
    }

    #[test]
    fn a_rename_never_replaces_a_file() {
        let scratch = Scratch::new("over");
        let (from, to) = (scratch.clips().join("from"), scratch.clips().join("to"));
        std::fs::write(&from, "new").unwrap();
        std::fs::write(&to, "mine").unwrap();
        for rename in [rename_unless_taken, look_then_rename, link_then_unlink] {
            let e = rename(&from, &to).unwrap_err();
            assert_eq!(e.kind(), std::io::ErrorKind::AlreadyExists);
            assert_eq!(std::fs::read_to_string(&to).unwrap(), "mine");
            assert_eq!(std::fs::read_to_string(&from).unwrap(), "new");
        }
    }

    #[test]
    fn a_free_name_is_taken_and_the_old_one_given_up() {
        let scratch = tempfile::tempdir().unwrap();
        for (n, rename) in [rename_unless_taken, look_then_rename, link_then_unlink]
            .into_iter()
            .enumerate()
        {
            let from = scratch.path().join("from");
            let to = scratch.path().join(format!("to-{n}"));
            std::fs::write(&from, "new").unwrap();
            rename(&from, &to).unwrap();
            assert_eq!(std::fs::read_to_string(&to).unwrap(), "new");
            assert!(!from.exists());
        }
    }

    #[test]
    fn the_expired_go_then_the_oldest_until_the_rest_fit() {
        let day = 86_400.0;
        let files = [(5.0 * day, 10), (1.0 * day, 10), (3.0 * day, 10)];
        let gone =
            |days, max, incoming| expired_or_over_the_limit(&files, 6.0 * day, days, max, incoming);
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
                sha256: None,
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
            sha256: None,
        });
        std::fs::write(scratch.clips().join("theirs.mp4"), "theirs").unwrap();
        w.make_room(0);
        assert_eq!(scratch.names(), ["edited.mp4", "link.mp4", "theirs.mp4"]);
        assert!(secret.exists());
        assert_eq!(w.index.files.len(), 1);
        server.unblock();
    }

    fn write_and_list(w: &mut Worker, path: PathBuf, start: f64) {
        std::fs::write(&path, "ours").unwrap();
        w.index.files.push(Saved {
            path,
            bytes: 4,
            start,
            sha256: None,
        });
    }

    fn offline_worker(scratch: &Scratch) -> Worker {
        let closed = "http://127.0.0.1:9";
        worker(scratch, &Session::new(closed, "", closed, Vec::new()))
    }

    #[test]
    fn a_file_of_the_same_size_put_in_a_clips_place_is_kept() {
        let scratch = Scratch::new("replaced");
        let t = now() - 100.0;
        let (session, server) = frigate(json!([]), t + 100.0, |_| (200, video(1000)));
        let mut w = worker(&scratch, &session);
        for (id, start) in [("1.5-replaced", t), ("1.5-untouched", t - 1.0)] {
            w.add(item(id, "front", "alert", &[], start), Duration::ZERO);
            w.next_job();
        }
        let theirs = w.index.files[0].path.clone();
        let mut same_size = video(1000);
        same_size[999] = 8;
        std::fs::write(&theirs, &same_size).unwrap();
        w.index = Index::load(&w.index_file);
        w.options.max_bytes = 0;
        w.make_room(0);
        assert_eq!(scratch.names().len(), 1);
        assert_eq!(std::fs::read(&theirs).unwrap(), same_size);
        assert_eq!(Index::load(&w.index_file).files, []);
        server.unblock();
    }

    #[test]
    fn a_clip_listed_by_an_older_perch_is_told_apart_from_then_on() {
        let scratch = Scratch::new("older");
        let mut w = offline_worker(&scratch);
        let (kept, replaced) = (scratch.clips().join("a.mp4"), scratch.clips().join("b.mp4"));
        for path in [&kept, &replaced] {
            std::fs::write(path, "ours").unwrap();
        }
        let listed = |path: &Path| json!({"path": path, "bytes": 4, "start": now()});
        let list = json!({"since": 1.0, "files": [listed(&kept), listed(&replaced)]});
        std::fs::write(&w.index_file, list.to_string()).unwrap();
        w.index = Index::load(&w.index_file);
        assert_eq!(w.index.files.len(), 2);
        w.fingerprint_those_saved_without();
        w.index = Index::load(&w.index_file);
        std::fs::write(&replaced, "mine").unwrap();
        w.options.max_bytes = 0;
        w.make_room(0);
        assert_eq!(scratch.names(), ["b.mp4"]);
        assert_eq!(w.index.files, []);
    }

    #[test]
    fn a_fingerprint_is_the_files_sha256() {
        let scratch = Scratch::new("sha256");
        let path = scratch.0.join("abc");
        std::fs::write(&path, "abc").unwrap();
        assert_eq!(
            sha256_of(&path).unwrap(),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
    }

    #[test]
    fn over_the_limit_the_oldest_listed_go_and_unlisted_stay() {
        let scratch = Scratch::new("limit");
        let mut w = offline_worker(&scratch);
        for (name, ago) in [("b.mp4", 200.0), ("a.mp4", 100.0), ("c.mp4", 300.0)] {
            write_and_list(&mut w, scratch.clips().join(name), now() - ago);
        }
        std::fs::write(scratch.clips().join("theirs.mp4"), "theirs").unwrap();
        w.options.max_bytes = 12;
        w.make_room(0);
        assert_eq!(scratch.names().len(), 4);
        w.make_room(1);
        assert_eq!(scratch.names(), ["a.mp4", "b.mp4", "theirs.mp4"]);
        w.options.max_bytes = 0;
        w.make_room(0);
        assert_eq!(scratch.names(), ["theirs.mp4"]);
        assert_eq!(Index::load(&w.index_file).files, []);
    }

    #[test]
    fn a_clip_on_an_absent_disk_stays_listed_until_it_is_back() {
        let scratch = Scratch::new("absent");
        let mut w = offline_worker(&scratch);
        let (disk, away) = (scratch.0.join("disk"), scratch.0.join("away"));
        std::fs::create_dir(&disk).unwrap();
        let clip = disk.join("ours.mp4");
        write_and_list(&mut w, clip.clone(), now() - 90.0 * 86_400.0);
        std::fs::rename(&disk, &away).unwrap();
        w.make_room(0);
        assert_eq!(w.index.files.len(), 1);
        std::fs::rename(&away, &disk).unwrap();
        w.make_room(0);
        assert!(!clip.exists() && w.index.files.is_empty());
    }

    #[test]
    fn a_file_under_a_clips_name_is_left_be_and_never_listed() {
        let scratch = Scratch::new("named");
        let mut w = offline_worker(&scratch);
        w.add(item("1.5-a", "front", "alert", &[], now()), Duration::ZERO);
        let job = w.jobs.remove(0);
        let theirs = scratch.clips().join("clip.mp4");
        std::fs::write(&theirs, "theirs").unwrap();
        let session = (w.sessions)().unwrap();
        assert_eq!(w.save(&session, &job, "clip.mp4"), Ok(()));
        assert_eq!(std::fs::read_to_string(&theirs).unwrap(), "theirs");
        assert_eq!(w.index.files, []);
    }

    #[test]
    fn a_clip_of_unknown_size_still_makes_the_older_go() {
        let scratch = Scratch::new("unknown");
        let t = now() - 100.0;
        let sent_in_chunks_without_a_length = 200_000;
        let (session, server) = frigate(json!([]), t + 100.0, move |_| {
            (200, video(sent_in_chunks_without_a_length))
        });
        let mut w = worker(&scratch, &session);
        w.options.max_bytes = 300_000;
        for (id, start) in [("1.5-old", t - 50.0), ("1.5-new", t)] {
            w.add(item(id, "front", "alert", &[], start), Duration::ZERO);
            w.next_job();
        }
        let names = scratch.names();
        assert_eq!(names.len(), 1, "{names:?}");
        assert!(names[0].ends_with("(15new).mp4"), "{names:?}");
        assert_eq!(w.index.files.len(), 1);
        server.unblock();
    }

    #[test]
    fn a_new_connection_drops_what_waited_for_another_server() {
        let scratch = Scratch::new("another");
        let (session, server) = frigate(json!([]), 0.0, |_| (404, Vec::new()));
        let mut w = worker(&scratch, &session);
        w.add(item("1.5-a", "front", "alert", &[], now()), Duration::ZERO);
        w.queue_afresh_for_this_server();
        assert!(w.jobs.is_empty());
        server.unblock();
    }

    #[test]
    fn a_hold_stops_a_clip_and_keeps_it_for_later() {
        let scratch = Scratch::new("hold");
        let t = now() - 100.0;
        let (session, server) = frigate(json!([]), t + 100.0, |_| (200, video(1000)));
        let mut w = worker(&scratch, &session);
        w.add(item("1.5-a", "front", "alert", &[], t), Duration::ZERO);
        w.signals.hold_while_metered.store(true, Ordering::Relaxed);
        assert_eq!(w.next_wait(), IDLE_LOOK_INTERVAL);
        w.next_job();
        assert!(scratch.names().is_empty() && w.jobs.len() == 1);
        let job_under_way = w.jobs.remove(0);
        let stopped = w.save(&session, &job_under_way, "clip.mp4");
        assert_eq!(stopped, Err(Fault::Interrupted));
        assert!(scratch.names().is_empty() && w.index.partial.is_none());
        w.jobs.push(job_under_way);
        w.signals.hold_while_metered.store(false, Ordering::Relaxed);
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
        copies.start_afresh_next_time();
        drop(copies);
        let ended_with_its_sender = || rx.recv().is_err();
        while !ended_with_its_sender() {}
        let kept = Index::load(&index);
        assert!(kept.since <= 0.0 && kept.files.len() == 1);
        server.unblock();
    }

    #[test]
    fn turning_on_fetches_nothing_older_and_clears_a_cut_short_file() {
        let scratch = Scratch::new("turned-on");
        let t = now();
        let missed = json!([{"id": "1.5-a", "camera": "front", "severity": "alert",
            "start_time": t - 100.0, "end_time": t - 90.0, "data": {}}]);
        let (session, server) = frigate(missed, t, |_| (200, video(1000)));
        let index = scratch.0.join("copies.json");
        let partial = scratch.clips().join(".clip.mp4.part");
        let theirs = scratch.clips().join(".other.mp4.part");
        for file in [&partial, &theirs] {
            std::fs::write(file, "half").unwrap();
        }
        std::fs::write(
            &index,
            json!({"since": 0.0, "partial": partial}).to_string(),
        )
        .unwrap();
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
        let first = rx.recv().unwrap();
        assert_eq!((first.count, first.waiting), (0, 0));
        drop(copies);
        while rx.recv().is_ok() {}
        assert_eq!(scratch.names(), [".other.mp4.part"]);
        let kept = Index::load(&index);
        assert!(kept.since >= t && kept.partial.is_none());
        server.unblock();
    }
}
