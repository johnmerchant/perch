use crate::fmp4::{Fragment, Init, Part, Reader, Rebase};
use crate::sync::lock;
use crate::{events, frigate, model, proxy, session};
use rustix::fs::{memfd_create, MemfdFlags};
use serde_json::Value;
use std::collections::VecDeque;
use std::fs::File;
use std::io;
use std::os::unix::fs::FileExt;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{mpsc, Arc, Mutex};
use std::time::{Duration, Instant, SystemTime};

#[cfg_attr(target_os = "freebsd", path = "preroll/release_freebsd.rs")]
#[cfg_attr(not(target_os = "freebsd"), path = "preroll/release_linux.rs")]
mod release;
#[cfg(any(test, target_os = "freebsd"))]
mod whole_pages;

pub const MAX_RING_BYTES_PER_CAMERA: u64 = 32 << 20;
pub const MAX_RING_BYTES_ALL_CAMERAS: u64 = 128 << 20;
const MAX_CLIPS: usize = 10;
const MAX_BYTES_ALL_CLIPS: u64 = 64 << 20;
const WORTH_WATCHING: Duration = Duration::from_secs(5);
const CLIP_GOES_ON_FOR: Duration = Duration::from_secs(5);
const MAX_BYTES_AFTER_ALERT: u64 = 8 << 20;
const MAX_AGE_AT_ALERT: Duration = Duration::from_secs(15);
const SPAN_TO_MEASURE_RATE: Duration = Duration::from_secs(5);
const GROUP_BOOKKEEPING_BYTES: u64 = 64;
const FIRST_RECONNECT_WAIT: Duration = Duration::from_secs(1);
const LONGEST_RECONNECT_WAIT: Duration = Duration::from_secs(60);

fn memory_file() -> io::Result<File> {
    Ok(File::from(memfd_create(
        "perch-pre-roll",
        MemfdFlags::CLOEXEC,
    )?))
}

const PAGE_BYTES: u64 = 4096;

#[derive(Debug, Clone, Copy)]
struct KeyFrameGroup {
    at: u64,
    len: u64,
    arrived: Duration,
    timeline: u32,
}

pub struct Ring {
    file: File,
    freed_up_to: u64,
    end: u64,
    keep: Duration,
    cap_bytes: u64,
    init: Option<Arc<Init>>,
    init_from_next_key_frame: Option<Arc<Init>>,
    groups: VecDeque<KeyFrameGroup>,
    held_bytes: u64,
    timeline: u32,
    waiting_for_key_frame: bool,
    video_end_seconds: f64,
    latest: Duration,
    growing: Vec<GrowingClip>,
    live_views: Vec<LiveView>,
    connected: bool,
    closed: bool,
}

struct GrowingClip {
    clip: Arc<Clip>,
    rebase: Rebase,
    timeline: u32,
    first: Duration,
    until: Duration,
}

struct LiveView {
    tx: mpsc::SyncSender<Vec<u8>>,
    rebase: Option<Rebase>,
}

impl Ring {
    pub fn new(keep: Duration, cap_bytes: u64) -> io::Result<Self> {
        Ok(Self {
            file: memory_file()?,
            freed_up_to: 0,
            end: 0,
            keep,
            cap_bytes,
            init: None,
            init_from_next_key_frame: None,
            groups: VecDeque::new(),
            held_bytes: 0,
            timeline: 0,
            waiting_for_key_frame: true,
            video_end_seconds: 0.0,
            latest: Duration::ZERO,
            growing: Vec::new(),
            live_views: Vec::new(),
            connected: false,
            closed: false,
        })
    }

    pub fn limit(&mut self, keep: Duration, cap_bytes: u64) -> io::Result<()> {
        self.keep = keep;
        self.cap_bytes = cap_bytes;
        if !self.make_room(0, true)? {
            self.clear()?;
        }
        self.drop_groups_past_keep(self.latest)
    }

    pub fn len(&self) -> u64 {
        self.held_bytes
    }

    pub fn span(&self) -> Duration {
        self.groups
            .front()
            .map_or(Duration::ZERO, |g| self.latest.saturating_sub(g.arrived))
    }

    fn disconnected(&mut self) {
        self.connected = false;
        self.waiting_for_key_frame = true;
        self.timeline = self.timeline.wrapping_add(1);
        self.live_views.clear();
    }

    fn close(&mut self) {
        self.closed = true;
        self.disconnected();
        self.finish_growing();
        let _ = self.clear();
    }

    fn finish_growing(&mut self) {
        for c in self.growing.drain(..) {
            c.clip.finish();
        }
    }

    fn clear(&mut self) -> io::Result<()> {
        self.groups.clear();
        self.held_bytes = 0;
        self.waiting_for_key_frame = true;
        self.free_before_oldest_group()
    }

    fn free_before_oldest_group(&mut self) -> io::Result<()> {
        let first_page_past_the_end = self.end.div_ceil(PAGE_BYTES) * PAGE_BYTES;
        let to = self
            .groups
            .front()
            .map_or(first_page_past_the_end, |g| g.at / PAGE_BYTES * PAGE_BYTES);
        if to > self.freed_up_to {
            release::pages(&self.file, self.freed_up_to, to)?;
            self.freed_up_to = to;
            self.end = self.end.max(to);
        }
        Ok(())
    }

    fn make_room(&mut self, more: u64, keep_newest: bool) -> io::Result<bool> {
        let mut dropped = false;
        while self.held_bytes.saturating_add(more) > self.cap_bytes
            && self.groups.len() > usize::from(keep_newest)
        {
            self.drop_oldest();
            dropped = true;
        }
        if dropped {
            self.free_before_oldest_group()?;
        }
        Ok(self.held_bytes.saturating_add(more) <= self.cap_bytes)
    }

    fn drop_oldest(&mut self) {
        if let Some(g) = self.groups.pop_front() {
            self.held_bytes = self
                .held_bytes
                .saturating_sub(g.len + GROUP_BOOKKEEPING_BYTES);
        }
    }

    fn drop_groups_past_keep(&mut self, now: Duration) -> io::Result<()> {
        let mut dropped = false;
        while self
            .groups
            .get(1)
            .is_some_and(|g| g.arrived.saturating_add(self.keep) <= now)
        {
            self.drop_oldest();
            dropped = true;
        }
        if dropped {
            self.free_before_oldest_group()?;
        }
        Ok(())
    }

    pub fn push(&mut self, part: Part, now: Duration) -> io::Result<()> {
        if self.closed {
            return Ok(());
        }
        let f = match part {
            Part::Init(init) => {
                self.connected = true;
                self.waiting_for_key_frame = true;
                self.timeline = self.timeline.wrapping_add(1);
                self.end_started_live_views();
                self.init_from_next_key_frame = (self.init.as_ref() != Some(&init)).then_some(init);
                return Ok(());
            }
            Part::Damaged => {
                self.waiting_for_key_frame = true;
                return Ok(());
            }
            Part::Fragment(f) => f,
        };
        if f.key {
            if let Some(init) = self.init_from_next_key_frame.take() {
                self.finish_growing();
                self.clear()?;
                self.init = Some(init);
            }
        }
        let Some(init) = self
            .init
            .clone()
            .filter(|_| f.key || !self.waiting_for_key_frame)
        else {
            return Ok(());
        };
        if !f.follows(&init, self.video_end_seconds) {
            if !f.key {
                self.waiting_for_key_frame = true;
                return Ok(());
            }
            self.timeline = self.timeline.wrapping_add(1);
            self.end_started_live_views();
        }
        let len = f.bytes.len() as u64;
        let fits = self.make_room(len + GROUP_BOOKKEEPING_BYTES, !f.key)?;
        if !fits {
            return self.clear();
        }
        self.file.write_all_at(&f.bytes, self.end)?;
        if let Some(g) = self.groups.back_mut().filter(|_| !f.key) {
            g.len += len;
            self.held_bytes += len;
        } else {
            self.groups.push_back(KeyFrameGroup {
                at: self.end,
                len,
                arrived: now,
                timeline: self.timeline,
            });
            self.held_bytes += len + GROUP_BOOKKEEPING_BYTES;
        }
        self.end += len;
        self.waiting_for_key_frame = false;
        self.latest = now;
        if let Some((_, end)) = f.video(&init) {
            self.video_end_seconds = end;
        }
        self.extend_growing(&init, &f, now);
        self.feed_live_views(&init, &f);
        self.drop_groups_past_keep(now)
    }

    fn extend_growing(&mut self, init: &Init, f: &Fragment, now: Duration) {
        let timeline = self.timeline;
        self.growing.retain_mut(|c| {
            let going = now <= c.until && {
                let mut f = f.clone();
                if c.timeline != timeline {
                    c.timeline = timeline;
                    c.rebase.restart(now.saturating_sub(c.first).as_secs_f64());
                }
                !c.rebase.apply(init, &mut f)
                    || c.clip.append_under_ring_lock(&f.bytes).unwrap_or(false)
            };
            if !going {
                c.clip.finish();
            }
            going
        });
    }

    fn end_started_live_views(&mut self) {
        self.live_views.retain(|l| l.rebase.is_none());
    }

    fn feed_live_views(&mut self, init: &Init, f: &Fragment) {
        self.live_views.retain_mut(|l| {
            let mut bytes = Vec::new();
            if l.rebase.is_none() && f.key {
                bytes.clone_from(&init.bytes);
                l.rebase = Some(Rebase::default());
            }
            let Some(rebase) = &mut l.rebase else {
                return true;
            };
            let mut f = f.clone();
            let only_sound = f.video(init).is_none();
            if !rebase.apply(init, &mut f) {
                return only_sound;
            }
            bytes.extend(f.bytes);
            l.tx.try_send(bytes).is_ok()
        });
    }

    fn join_at_next_key_frame(&mut self) -> Option<mpsc::Receiver<Vec<u8>>> {
        if !self.connected || self.closed {
            return None;
        }
        let (tx, rx) = mpsc::sync_channel(256);
        self.live_views.push(LiveView { tx, rebase: None });
        Some(rx)
    }

    pub fn cut(
        &mut self,
        now: Duration,
        after: Duration,
        now_since_epoch: f64,
    ) -> io::Result<Option<Arc<Clip>>> {
        let (Some(init), Some(first)) = (self.init.clone(), self.groups.front().copied()) else {
            return Ok(None);
        };
        let clip = Clip {
            file: memory_file()?,
            len: AtomicU64::new(0),
            may_grow_to: AtomicU64::new(u64::MAX),
            starts_at_epoch_seconds: now_since_epoch
                - now.saturating_sub(first.arrived).as_secs_f64(),
        };
        clip.append_under_ring_lock(&init.bytes)?;
        let mut rebase = Rebase::default();
        let mut timeline = first.timeline;
        let mut buf = vec![0; 64 << 10];
        let mut out = Vec::new();
        for g in &self.groups {
            if g.timeline != timeline {
                timeline = g.timeline;
                rebase.restart(g.arrived.saturating_sub(first.arrived).as_secs_f64());
            }
            let mut reader = Reader::after(init.clone());
            let mut at = g.at;
            let end = g.at + g.len;
            while at < end {
                let want = usize::try_from(end - at)
                    .unwrap_or(buf.len())
                    .min(buf.len());
                let Some(chunk) = buf.get_mut(..want) else {
                    break;
                };
                self.file.read_exact_at(chunk, at)?;
                at += want as u64;
                reader
                    .feed(chunk, |p| {
                        if let Part::Fragment(mut f) = p {
                            if rebase.apply(&init, &mut f) {
                                out.extend(f.bytes);
                            }
                        }
                    })
                    .map_err(io::Error::other)?;
                clip.append_under_ring_lock(&out)?;
                out.clear();
            }
        }
        let clip = Arc::new(clip);
        if after.is_zero() || timeline != self.timeline {
            clip.finish();
        } else {
            clip.may_grow_to
                .store(clip.len() + MAX_BYTES_AFTER_ALERT, Ordering::Relaxed);
            self.growing.push(GrowingClip {
                clip: clip.clone(),
                rebase,
                timeline,
                first: first.arrived,
                until: now.saturating_add(after),
            });
        }
        Ok(Some(clip))
    }
}

pub struct Clip {
    file: File,
    len: AtomicU64,
    may_grow_to: AtomicU64,
    pub starts_at_epoch_seconds: f64,
}

impl Clip {
    pub fn len(&self) -> u64 {
        self.len.load(Ordering::Acquire)
    }

    fn may_grow_to(&self) -> u64 {
        self.may_grow_to.load(Ordering::Relaxed)
    }

    fn finish(&self) {
        self.may_grow_to.store(self.len(), Ordering::Relaxed);
    }

    fn append_under_ring_lock(&self, bytes: &[u8]) -> io::Result<bool> {
        let len = self.len();
        let to = len + bytes.len() as u64;
        let no_room = to > self.may_grow_to();
        if no_room {
            return Ok(false);
        }
        self.file.write_all_at(bytes, len)?;
        self.len.store(to, Ordering::Release);
        Ok(true)
    }

    pub fn reader(self: &Arc<Self>, from: u64) -> ClipReader {
        ClipReader {
            clip: self.clone(),
            at: from,
        }
    }
}

pub struct ClipReader {
    clip: Arc<Clip>,
    at: u64,
}

impl io::Read for ClipReader {
    fn read(&mut self, out: &mut [u8]) -> io::Result<usize> {
        let n = self.clip.file.read_at(out, self.at)?;
        self.at += n as u64;
        Ok(n)
    }
}

struct Shared {
    ring: Mutex<Ring>,
    stop: AtomicBool,
    open_socket: Mutex<Option<std::net::TcpStream>>,
    began: Instant,
}

impl Shared {
    fn now(&self) -> Duration {
        self.began.elapsed()
    }

    fn stopped(&self) -> bool {
        self.stop.load(Ordering::SeqCst)
    }

    fn cut(&self, after: Duration, max_age: Duration) -> Option<Arc<Clip>> {
        let mut ring = lock(&self.ring);
        let now = self.now();
        if now.saturating_sub(ring.latest) > max_age {
            return None;
        }
        let now_since_epoch = SystemTime::now()
            .duration_since(SystemTime::UNIX_EPOCH)
            .unwrap_or_default()
            .as_secs_f64();
        ring.cut(now, after, now_since_epoch).unwrap_or_else(|e| {
            log::warn!("pre-roll: could not keep a clip: {e}");
            None
        })
    }
}

struct Stream {
    camera: String,
    name: String,
    shared: Arc<Shared>,
    thread: std::thread::Thread,
}

impl Stream {
    fn start(
        camera: &str,
        name: &str,
        server: &ServerLogin,
        keep: Duration,
        cap_bytes: u64,
    ) -> io::Result<Self> {
        let shared = Arc::new(Shared {
            ring: Mutex::new(Ring::new(keep, cap_bytes)?),
            stop: AtomicBool::new(false),
            open_socket: Mutex::new(None),
            began: Instant::now(),
        });
        let (theirs, stream, server) = (shared.clone(), name.to_owned(), server.clone());
        let handle = std::thread::Builder::new()
            .name("pre-roll".into())
            .spawn(move || run(&theirs, &stream, &server))?;
        Ok(Self {
            camera: camera.to_owned(),
            name: name.to_owned(),
            shared,
            thread: handle.thread().clone(),
        })
    }
}

impl Drop for Stream {
    fn drop(&mut self) {
        self.shared.stop.store(true, Ordering::SeqCst);
        if let Some(s) = lock(&self.shared.open_socket).take() {
            let _ = s.shutdown(std::net::Shutdown::Both);
        }
        self.thread.unpark();
        lock(&self.shared.ring).close();
    }
}

fn next_reconnect_wait(last_wait: Duration, connected_for: Duration, refused: bool) -> Duration {
    if refused {
        LONGEST_RECONNECT_WAIT
    } else if connected_for >= events::HEALTHY {
        FIRST_RECONNECT_WAIT
    } else {
        (last_wait * 2).clamp(FIRST_RECONNECT_WAIT, LONGEST_RECONNECT_WAIT)
    }
}

fn run(shared: &Shared, stream: &str, server: &ServerLogin) {
    let mut wait = Duration::ZERO;
    while !shared.stopped() {
        let began = Instant::now();
        let ended = fill_ring_until_disconnected(shared, stream, server);
        lock(&shared.ring).disconnected();
        *lock(&shared.open_socket) = None;
        if shared.stopped() {
            return;
        }
        let (why, refused) = match ended {
            Ok(why) => (why, false),
            Err(proxy::Refusal::Unreachable(e)) => (e, false),
            Err(proxy::Refusal::Refused(e)) => (e, true),
            Err(proxy::Refusal::Closed) => ("closed by the server".to_owned(), false),
            Err(proxy::Refusal::Broken(e)) => (e.to_string(), false),
        };
        wait = next_reconnect_wait(wait, began.elapsed(), refused);
        log::debug!("pre-roll {stream}: {why}; again in {} s", wait.as_secs());
        let until = Instant::now() + wait;
        while !shared.stopped() {
            let left = until.saturating_duration_since(Instant::now());
            if left.is_zero() {
                break;
            }
            std::thread::park_timeout(left);
        }
    }
}

fn fill_ring_until_disconnected(
    shared: &Shared,
    stream: &str,
    server: &ServerLogin,
) -> Result<String, proxy::Refusal> {
    let Some(s) = session::current().filter(|s| ServerLogin::of(s) == *server) else {
        return Ok("not connected".to_owned());
    };
    let mut ws = proxy::dial(&s, stream)?;
    *lock(&shared.open_socket) = session::tcp(&ws).and_then(|t| t.try_clone().ok());
    if shared.stopped() {
        return Ok(String::new());
    }
    let mut reader = Reader::default();
    let mut take = |data: &[u8]| -> Result<(), String> {
        let mut written = Ok(());
        reader.feed(data, |part| {
            if written.is_ok() {
                written = lock(&shared.ring).push(part, shared.now());
            }
        })?;
        written.map_err(|e| {
            log::warn!("pre-roll {stream}: {e}");
            e.to_string()
        })
    };
    let first = proxy::negotiate(&mut ws, stream)?;
    let mut result = first.map_or(Ok(()), |data| take(&data));
    while result.is_ok() {
        let message_or_timeout = ws.read();
        result = match message_or_timeout {
            Ok(tungstenite::Message::Binary(data)) => take(&data),
            Ok(tungstenite::Message::Text(t)) if t.contains("\"error\"") => Err(t.to_string()),
            Ok(tungstenite::Message::Close(_)) => Err("closed by the server".to_owned()),
            Ok(_) => Ok(()),
            Err(e) => Err(e.to_string()),
        };
    }
    let _ = ws.close(None);
    Ok(result.err().unwrap_or_default())
}

#[derive(Clone, PartialEq)]
struct ServerLogin {
    key: String,
    user: String,
}

impl ServerLogin {
    fn of(s: &session::Session) -> Self {
        Self {
            key: s.key.clone(),
            user: s.user.clone(),
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Settings {
    pub cameras_and_streams: Vec<(String, String)>,
    pub keep: Duration,
    pub clips_for_detections: bool,
}

struct Kept {
    id: i32,
    review_unless_asked_for: Option<String>,
    clip: Arc<Clip>,
}

struct Buffers {
    settings: Settings,
    server: ServerLogin,
    streams: Vec<Stream>,
    clips: VecDeque<Kept>,
    changed: Box<dyn Fn() + Send>,
}

static BUFFERS: Mutex<Option<Buffers>> = Mutex::new(None);
static LAST_CLIP_ID: Mutex<i32> = Mutex::new(0);

fn next_clip_id() -> i32 {
    let mut last = lock(&LAST_CLIP_ID);
    *last = last.wrapping_add(1).max(1);
    *last
}

fn cap_for(cameras: usize) -> u64 {
    (MAX_RING_BYTES_ALL_CAMERAS / (cameras.max(1) as u64)).min(MAX_RING_BYTES_PER_CAMERA)
}

pub fn configure(settings: Option<Settings>, changed: impl Fn() + Send + 'static) {
    let mut buffers = lock(&BUFFERS);
    let (Some(settings), Some(s)) = (settings, session::current()) else {
        *buffers = None;
        return;
    };
    let server = ServerLogin::of(&s);
    if buffers.as_ref().is_some_and(|b| b.server != server) {
        *buffers = None;
    }
    let b = buffers.get_or_insert_with(|| Buffers {
        settings: Settings {
            cameras_and_streams: Vec::new(),
            ..settings.clone()
        },
        server,
        streams: Vec::new(),
        clips: VecDeque::new(),
        changed: Box::new(changed),
    });
    if b.settings == settings {
        return;
    }
    let cap_bytes = cap_for(settings.cameras_and_streams.len());
    b.streams.retain(|s| {
        settings
            .cameras_and_streams
            .iter()
            .any(|(c, n)| *c == s.camera && *n == s.name)
    });
    for s in &b.streams {
        if let Err(e) = lock(&s.shared.ring).limit(settings.keep, cap_bytes) {
            log::warn!("pre-roll {}: {e}", s.name);
        }
    }
    for (camera, name) in &settings.cameras_and_streams {
        if b.streams.iter().any(|s| s.camera == *camera) {
            continue;
        }
        match Stream::start(camera, name, &b.server, settings.keep, cap_bytes) {
            Ok(s) => b.streams.push(s),
            Err(e) => log::warn!("pre-roll {name}: could not start: {e}"),
        }
    }
    b.settings = settings;
}

fn shared(camera: &str) -> Option<Arc<Shared>> {
    let buffers = lock(&BUFFERS);
    let stream = buffers
        .as_ref()?
        .streams
        .iter()
        .find(|s| s.camera == camera)?;
    Some(stream.shared.clone())
}

fn keep_clip(from: &Arc<Shared>, review: Option<&str>, clip: Arc<Clip>) -> Option<i32> {
    let mut buffers = lock(&BUFFERS);
    let b = buffers.as_mut()?;
    let stopped_meanwhile = !b.streams.iter().any(|s| Arc::ptr_eq(&s.shared, from));
    let already_kept = review.is_some()
        && b.clips
            .iter()
            .any(|k| k.review_unless_asked_for.as_deref() == review);
    if stopped_meanwhile || already_kept {
        return None;
    }
    let id = next_clip_id();
    if review.is_none() {
        b.clips.retain(|k| k.review_unless_asked_for.is_some());
    }
    b.clips.push_back(Kept {
        id,
        review_unless_asked_for: review.map(str::to_owned),
        clip,
    });
    drop_oldest_over_bounds(&mut b.clips);
    (b.changed)();
    Some(id)
}

fn drop_oldest_over_bounds(clips: &mut VecDeque<Kept>) {
    while clips.len() > MAX_CLIPS
        || (clips.len() > 1
            && clips.iter().map(|k| k.clip.may_grow_to()).sum::<u64>() > MAX_BYTES_ALL_CLIPS)
    {
        clips.pop_front();
    }
}

pub fn review(update: &Value) {
    let detections = match lock(&BUFFERS).as_ref() {
        Some(b) => b.settings.clips_for_detections,
        None => return,
    };
    let update: model::ReviewUpdate = model::from_value(update);
    if !frigate::worth_notifying(&update, true, detections, &[]) || update.after.id.is_empty() {
        return;
    }
    let Some(from) = shared(&update.after.camera) else {
        return;
    };
    let copy_off_the_qt_thread = move || {
        if let Some(clip) = from.cut(CLIP_GOES_ON_FOR, MAX_AGE_AT_ALERT) {
            keep_clip(&from, Some(&update.after.id), clip);
        }
    };
    std::thread::spawn(copy_off_the_qt_thread);
}

pub fn keeps(camera: &str) -> bool {
    shared(camera).is_some()
}

pub fn recent(camera: &str) -> i32 {
    let no_use_waiting_for_more = |from: &Shared| {
        let ring = lock(&from.ring);
        !ring.connected || ring.span() >= WORTH_WATCHING
    };
    shared(camera)
        .filter(|from| no_use_waiting_for_more(from))
        .and_then(|from| keep_clip(&from, None, from.cut(Duration::ZERO, Duration::MAX)?))
        .unwrap_or(0)
}

pub fn clip_for(review: &str) -> i32 {
    let buffers = lock(&BUFFERS);
    buffers
        .iter()
        .flat_map(|b| &b.clips)
        .find(|k| k.review_unless_asked_for.as_deref() == Some(review))
        .map_or(0, |k| k.id)
}

pub fn clip(id: i32) -> Option<Arc<Clip>> {
    let buffers = lock(&BUFFERS);
    let clips = &buffers.as_ref()?.clips;
    clips.iter().find(|k| k.id == id).map(|k| k.clip.clone())
}

pub fn join(stream: &str) -> Option<mpsc::Receiver<Vec<u8>>> {
    let buffers = lock(&BUFFERS);
    let streams = &buffers.as_ref()?.streams;
    let s = streams.iter().find(|s| s.name == stream)?;
    let rx = lock(&s.shared.ring).join_at_next_key_frame();
    rx
}

#[derive(Default)]
pub struct Usage {
    pub downloaded_bytes_per_second: f64,
    pub held_bytes: u64,
}

pub fn usage() -> Usage {
    let buffers = lock(&BUFFERS);
    let Some(b) = buffers.as_ref() else {
        return Usage::default();
    };
    let mut downloaded_bytes_per_second = 0.0;
    let mut held_bytes = b.clips.iter().map(|k| k.clip.len()).sum();
    for s in &b.streams {
        let ring = lock(&s.shared.ring);
        held_bytes += ring.len();
        if ring.connected && ring.span() >= SPAN_TO_MEASURE_RATE {
            #[allow(clippy::cast_precision_loss)]
            let bytes = ring.len() as f64;
            downloaded_bytes_per_second += bytes / ring.span().as_secs_f64();
        }
    }
    Usage {
        downloaded_bytes_per_second,
        held_bytes,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fmp4::sample::{self, frame, video, KEY};
    use std::io::Read;

    const KEEP: Duration = Duration::from_secs(5);

    fn at(n: u64) -> Duration {
        Duration::from_millis(n * 100)
    }

    struct Feed(Ring, Reader);

    impl Feed {
        fn new(cap_bytes: u64) -> Self {
            let mut f = Self(Ring::new(KEEP, cap_bytes).unwrap(), Reader::default());
            f.send(&sample::init(0), at(0));
            f
        }
        fn send(&mut self, bytes: &[u8], now: Duration) {
            let ring = &mut self.0;
            self.1.feed(bytes, |p| ring.push(p, now).unwrap()).unwrap();
            assert_within_bounds(ring);
        }
        fn frames(&mut self, n: std::ops::Range<u64>, size: usize) {
            for i in n {
                self.send(&video(i, size), at(i));
            }
        }
        fn reconnect(&mut self, mark: u8, now: Duration) {
            self.0.disconnected();
            self.1 = Reader::default();
            self.send(&sample::init(mark), now);
        }
        fn cut(&mut self, now: Duration, after: Duration) -> Arc<Clip> {
            self.0.cut(now, after, 1000.0).unwrap().unwrap()
        }
    }

    fn assert_within_bounds(r: &Ring) {
        assert!(
            r.held_bytes <= r.cap_bytes,
            "{} over {}",
            r.held_bytes,
            r.cap_bytes
        );
        let sum: u64 = r
            .groups
            .iter()
            .map(|g| g.len + GROUP_BOOKKEEPING_BYTES)
            .sum();
        assert_eq!(sum, r.held_bytes);
        assert!(allocated(&r.file) <= r.held_bytes + 2 * PAGE_BYTES);
    }

    fn allocated(f: &File) -> u64 {
        use std::os::unix::fs::MetadataExt;
        let bytes_a_block_counts = if cfg!(target_os = "freebsd") {
            let one_page = memory_file().unwrap();
            one_page.write_all_at(&[1; 4096], 0).unwrap();
            PAGE_BYTES / one_page.metadata().unwrap().blocks()
        } else {
            512
        };
        f.metadata().unwrap().blocks() * bytes_a_block_counts
    }

    fn video_times(clip: &Arc<Clip>) -> Vec<(f64, bool)> {
        let mut bytes = Vec::new();
        clip.reader(0).read_to_end(&mut bytes).unwrap();
        assert_eq!(bytes.len() as u64, clip.len());
        let (mut init, mut out) = (None, Vec::new());
        Reader::default()
            .feed(&bytes, |p| match p {
                Part::Init(i) => init = Some(i),
                Part::Fragment(f) => {
                    if let Some((start, _)) = f.video(init.as_ref().unwrap()) {
                        out.push(((start * 10.0).round() / 10.0, f.key));
                    }
                }
                Part::Damaged => panic!("damaged"),
            })
            .unwrap();
        assert!(out.first().is_none_or(|f| *f == (0.0, true)));
        assert!(out.windows(2).all(|w| w[0].0 < w[1].0), "{out:?}");
        out
    }

    #[test]
    fn keeps_the_last_seconds_from_a_key_frame() {
        let mut f = Feed::new(1 << 20);
        f.frames(0..204, 500);
        assert_eq!(f.0.groups.front().unwrap().arrived, at(150));
        let clip = f.cut(at(203), Duration::ZERO);
        let t = video_times(&clip);
        assert_eq!(t.len(), 54);
        assert_eq!(t.last().unwrap().0, 5.3);
        assert!((clip.starts_at_epoch_seconds - (1000.0 - 5.3)).abs() < 1e-6);
    }

    #[test]
    fn keeping_fewer_seconds_gives_memory_back_at_once() {
        let mut f = Feed::new(1 << 20);
        f.frames(0..204, 500);
        f.0.limit(Duration::from_secs(1), 1 << 20).unwrap();
        assert_within_bounds(&f.0);
        assert_eq!(f.0.groups.len(), 2);
    }

    #[test]
    fn never_goes_over_its_cap() {
        let mut f = Feed::new(20_000);
        f.frames(0..100, 500);
        let t = video_times(&f.cut(at(99), Duration::ZERO));
        assert!((20..=30).contains(&t.len()), "{}", t.len());
    }

    #[test]
    fn a_group_too_big_to_keep_is_let_go_until_a_key_frame() {
        let mut f = Feed::new(20_000);
        f.frames(0..100, 500);
        for i in 101..200 {
            f.send(&frame(1, i * 9000, 9000, sample::DELTA, &[1; 500]), at(i));
        }
        assert!(f.0.groups.is_empty());
        assert!(f.0.cut(at(200), Duration::ZERO, 0.0).unwrap().is_none());
        assert_eq!(allocated(&f.0.file), 0);
        let larger_than_all_of_it = video(200, 30_000);
        f.send(&larger_than_all_of_it, at(200));
        assert!(f.0.groups.is_empty());
        f.frames(210..215, 100);
        assert_eq!(video_times(&f.cut(at(214), Duration::ZERO)).len(), 5);
    }

    #[test]
    fn a_lower_cap_applies_at_once() {
        let mut f = Feed::new(20_000);
        f.frames(0..100, 500);
        f.0.limit(KEEP, 8_000).unwrap();
        assert_within_bounds(&f.0);
        assert!(!f.0.groups.is_empty());
        f.0.limit(KEEP, 100).unwrap();
        assert_within_bounds(&f.0);
        assert!(f.0.groups.is_empty());
    }

    #[test]
    fn a_clip_goes_on_after_the_alert() {
        let mut f = Feed::new(1 << 20);
        f.frames(0..35, 100);
        let clip = f.cut(at(34), Duration::from_secs(1));
        let before = clip.len();
        assert_eq!(video_times(&clip).len(), 35);
        assert_eq!(clip.may_grow_to(), before + MAX_BYTES_AFTER_ALERT);
        f.frames(35..60, 100);
        assert_eq!(video_times(&clip).len(), 45);
        assert_eq!(clip.may_grow_to(), clip.len());
        assert!(f.0.growing.is_empty());
    }

    #[test]
    fn a_growing_clip_never_changes_what_a_player_has_read() {
        let read = |clip: &Arc<Clip>| {
            let mut bytes = Vec::new();
            clip.reader(0).read_to_end(&mut bytes).unwrap();
            bytes
        };
        let mut f = Feed::new(1 << 20);
        f.frames(0..35, 100);
        let clip = f.cut(at(34), Duration::from_secs(1));
        let before = read(&clip);
        f.frames(35..60, 100);
        let after = read(&clip);
        assert!(after.len() > before.len() && after.starts_with(&before));
    }

    #[test]
    fn what_follows_an_alert_is_bounded_in_bytes() {
        let mut f = Feed::new(4 << 20);
        f.frames(0..5, 100);
        let clip = f.cut(at(4), Duration::from_secs(100));
        let most = clip.len() + MAX_BYTES_AFTER_ALERT;
        f.frames(5..50, 300_000);
        assert!(clip.len() <= most && f.0.growing.is_empty());
        assert_eq!(clip.may_grow_to(), clip.len());
    }

    #[test]
    fn a_lost_connection_keeps_the_video_and_a_new_one_adds_to_it() {
        let mut f = Feed::new(1 << 20);
        f.frames(0..25, 100);
        f.0.disconnected();
        assert_eq!(video_times(&f.cut(at(900), Duration::ZERO)).len(), 25);
        f.reconnect(0, at(30));
        let not_a_key_frame = video(3, 100);
        f.send(&not_a_key_frame, at(33));
        let clip = f.cut(at(33), Duration::from_secs(9));
        assert_eq!(video_times(&clip).len(), 25);
        for i in 0..5 {
            f.send(&video(i, 100), at(40 + i));
        }
        let t = video_times(&f.cut(at(44), Duration::ZERO));
        assert_eq!(t.len(), 30);
        assert_eq!((t[24].0, t[25].0), (2.4, 4.0));
    }

    #[test]
    fn a_stream_of_another_kind_replaces_the_old_at_its_key_frame() {
        let mut f = Feed::new(1 << 20);
        f.frames(0..30, 100);
        f.cut(at(30), Duration::from_secs(9));
        f.reconnect(1, at(50));
        assert_eq!(video_times(&f.cut(at(50), Duration::ZERO)).len(), 30);
        f.send(&video(0, 100), at(51));
        assert_eq!(video_times(&f.cut(at(51), Duration::ZERO)).len(), 1);
        assert!(f.0.growing.is_empty());
    }

    #[test]
    fn a_clip_being_cut_survives_a_reconnection() {
        let mut f = Feed::new(1 << 20);
        f.frames(0..20, 100);
        let clip = f.cut(at(19), Duration::from_secs(3));
        f.reconnect(0, at(25));
        for i in 0..5 {
            f.send(&video(i, 100), at(30 + i));
        }
        let t = video_times(&clip);
        assert_eq!(t.len(), 25);
        assert_eq!(t[20].0, 3.0);
    }

    #[test]
    fn damage_waits_for_a_key_frame() {
        let mut f = Feed::new(1 << 20);
        f.frames(0..5, 100);
        f.send(&frame(7, 0, 1, KEY, b"unknown track"), at(5));
        f.frames(6..15, 100);
        let t = video_times(&f.cut(at(14), Duration::ZERO));
        let (before_it, from_the_key_frame) = t.split_at(5);
        assert_eq!((before_it[4].0, from_the_key_frame.len()), (0.4, 5));
        assert_eq!(from_the_key_frame[0], (1.0, true));
    }

    #[test]
    fn times_that_leap_go_on_after_a_gap_at_a_key_frame() {
        let mut f = Feed::new(1 << 20);
        f.frames(0..15, 100);
        f.send(
            &frame(1, u64::MAX - 9000, 9000, sample::DELTA, b"x"),
            at(15),
        );
        f.send(&frame(1, 1 << 40, 9000, KEY, b"x"), at(20));
        let t = video_times(&f.cut(at(20), Duration::ZERO));
        assert_eq!(t.last(), Some(&(2.0, true)));
    }

    #[test]
    fn a_live_view_joins_at_a_key_frame() {
        let mut f = Feed::new(1 << 20);
        f.frames(0..15, 100);
        let rx = f.0.join_at_next_key_frame().unwrap();
        f.frames(15..25, 100);
        let sent: Vec<u8> = rx.try_iter().flatten().collect();
        let (mut keys, mut n) = (Vec::new(), 0);
        let mut init = None;
        Reader::default()
            .feed(&sent, |p| match p {
                Part::Init(i) => init = Some(i),
                Part::Fragment(f) => {
                    n += 1;
                    if f.key {
                        keys.push(f.video(init.as_ref().unwrap()).unwrap().0);
                    }
                }
                Part::Damaged => panic!("damaged"),
            })
            .unwrap();
        assert_eq!((keys, n), (vec![0.0], 5));
    }

    #[test]
    fn a_live_view_that_stops_reading_is_dropped() {
        let mut f = Feed::new(1 << 20);
        let _never_read = f.0.join_at_next_key_frame().unwrap();
        f.frames(0..400, 100);
        assert!(f.0.live_views.is_empty());
        assert_eq!(f.0.latest, at(399));
    }

    #[test]
    fn a_live_view_ends_when_the_times_leap() {
        let mut f = Feed::new(1 << 20);
        let _started = f.0.join_at_next_key_frame().unwrap();
        f.frames(0..5, 100);
        assert_eq!(f.0.live_views.len(), 1);
        f.send(&frame(1, 1 << 40, 9000, KEY, b"x"), at(5));
        assert!(f.0.live_views.is_empty());
    }

    #[test]
    fn a_new_init_segment_ends_started_live_views_only() {
        let mut f = Feed::new(1 << 20);
        let _started = f.0.join_at_next_key_frame().unwrap();
        f.frames(0..5, 100);
        let _not_started = f.0.join_at_next_key_frame().unwrap();
        f.send(&sample::init(0), at(5));
        assert_eq!(f.0.live_views.len(), 1);
        assert!(f.0.live_views[0].rebase.is_none());
    }

    #[test]
    fn a_lost_connection_ends_live_views_and_none_can_join() {
        let mut f = Feed::new(1 << 20);
        f.frames(0..15, 100);
        let rx = f.0.join_at_next_key_frame().unwrap();
        f.0.disconnected();
        assert!(matches!(
            rx.try_recv(),
            Err(mpsc::TryRecvError::Disconnected)
        ));
        assert!(f.0.join_at_next_key_frame().is_none());
    }

    #[test]
    fn closing_frees_everything_for_good() {
        let mut f = Feed::new(1 << 20);
        f.frames(0..50, 1000);
        assert!(allocated(&f.0.file) > 0);
        f.0.close();
        assert_eq!((allocated(&f.0.file), f.0.len()), (0, 0));
        f.frames(50..70, 1000);
        assert_eq!(f.0.len(), 0);
    }

    #[test]
    fn clips_and_rings_are_bounded_in_number_and_size() {
        let clip = |id: i32, limit: u64| Kept {
            id,
            review_unless_asked_for: Some(id.to_string()),
            clip: Arc::new(Clip {
                file: memory_file().unwrap(),
                len: AtomicU64::new(0),
                may_grow_to: AtomicU64::new(limit),
                starts_at_epoch_seconds: 0.0,
            }),
        };
        let mut clips: VecDeque<Kept> = (0..15).map(|i| clip(i, 10)).collect();
        drop_oldest_over_bounds(&mut clips);
        assert_eq!((clips.len(), clips[0].id), (MAX_CLIPS, 5));
        clips.push_back(clip(20, MAX_BYTES_ALL_CLIPS - 15));
        drop_oldest_over_bounds(&mut clips);
        assert_eq!(clips.len(), 2);
        assert!(cap_for(0) == MAX_RING_BYTES_PER_CAMERA && cap_for(4) == MAX_RING_BYTES_PER_CAMERA);
        assert_eq!(cap_for(16) * 16, MAX_RING_BYTES_ALL_CAMERAS);
    }

    #[test]
    fn a_clip_id_is_never_used_twice() {
        assert!(next_clip_id() < next_clip_id());
    }

    #[test]
    fn waits_double_but_not_after_a_good_run_or_a_refusal() {
        let short = Duration::from_millis(5);
        let mut wait = Duration::ZERO;
        let mut waits = Vec::new();
        for _ in 0..8 {
            wait = next_reconnect_wait(wait, short, false);
            waits.push(wait.as_secs());
        }
        assert_eq!(waits, [1, 2, 4, 8, 16, 32, 60, 60]);
        assert_eq!(
            next_reconnect_wait(wait, events::HEALTHY, false),
            FIRST_RECONNECT_WAIT
        );
        assert_eq!(
            next_reconnect_wait(FIRST_RECONNECT_WAIT, short, true),
            LONGEST_RECONNECT_WAIT
        );
    }

    fn go2rtc(stop: &Arc<AtomicBool>) -> (String, Arc<AtomicU64>) {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let base = format!("http://{}", listener.local_addr().unwrap());
        let (stop, asked) = (stop.clone(), Arc::new(AtomicU64::new(0)));
        let count = asked.clone();
        std::thread::spawn(move || {
            for tcp in listener.incoming() {
                if stop.load(Ordering::SeqCst) {
                    return;
                }
                let stop = stop.clone();
                count.fetch_add(1, Ordering::SeqCst);
                std::thread::spawn(move || {
                    let mut ws = tungstenite::accept(tcp.unwrap()).unwrap();
                    ws.read().unwrap();
                    ws.send(tungstenite::Message::text(r#"{"type":"mse"}"#))
                        .unwrap();
                    ws.send(tungstenite::Message::binary(sample::init(0)))
                        .unwrap();
                    for n in 0.. {
                        let sent = ws.send(tungstenite::Message::binary(video(n, 200)));
                        if stop.load(Ordering::SeqCst) || sent.is_err() {
                            return;
                        }
                        std::thread::sleep(Duration::from_millis(10));
                    }
                });
            }
        });
        (base, asked)
    }

    fn soon(what: &str, mut done: impl FnMut() -> bool) {
        let until = Instant::now() + Duration::from_secs(10);
        while !done() {
            assert!(Instant::now() < until, "{what}");
            std::thread::sleep(Duration::from_millis(20));
        }
    }

    #[test]
    fn from_off_to_off_in_one_test_as_buffers_are_global() {
        let settings = Settings {
            cameras_and_streams: vec![("a".into(), "a_sub".into())],
            keep: KEEP,
            clips_for_detections: false,
        };
        let alert = |id: &str, severity: &str| {
            review(&serde_json::json!({"type": "new",
                "after": {"id": id, "camera": "a", "severity": severity}}));
        };
        let nothing = || {
            assert!(lock(&BUFFERS).is_none());
            alert("1", "alert");
            assert_eq!((recent("a"), clip_for("1")), (0, 0));
            assert!(clip(1).is_none() && join("a_sub").is_none() && !keeps("a"));
            assert_eq!(usage().held_bytes, 0);
        };
        nothing();
        let not_connected = session::current().is_none();
        assert!(not_connected);
        configure(Some(settings.clone()), || {});
        nothing();

        let stop = Arc::new(AtomicBool::new(false));
        let (base, asked) = go2rtc(&stop);
        session::set_current(Some(session::Session::new(&base, "", &base, Vec::new())));
        configure(Some(settings.clone()), || {});
        let shared = super::shared("a").unwrap();
        soon("video", || lock(&shared.ring).groups.len() > 2);
        let too_little_and_more_coming = recent("a");
        assert_eq!(too_little_and_more_coming, 0);
        let live = join("a_sub").unwrap();
        assert_ne!(live.recv_timeout(KEEP).unwrap().len(), 0);
        let connections = asked.load(Ordering::SeqCst);
        assert_eq!(connections, 1);
        alert("2", "detection");
        alert("3", "alert");
        soon("a clip", || clip_for("3") != 0);
        let id = clip_for("3");
        alert("3", "alert");
        let held_off = Settings {
            cameras_and_streams: Vec::new(),
            ..settings.clone()
        };
        configure(Some(held_off), || {});
        assert_eq!((clip_for("3"), clip_for("2"), recent("a")), (id, 0, 0));
        assert_eq!(lock(&shared.ring).len(), 0);
        configure(Some(settings), || {});
        let shared = super::shared("a").unwrap();
        soon("video again", || lock(&shared.ring).groups.len() > 2);

        stop.store(true, Ordering::SeqCst);
        soon("the end", || !lock(&shared.ring).connected);
        let last = recent("a");
        assert!(last > id);
        let len = clip(last).unwrap().len();
        assert_ne!(video_times(&clip(last).unwrap()).len(), 0);
        proxy::start();
        let url = proxy::clip_url(last);
        let path = url
            .find("127.0.0.1:")
            .and_then(|i| url[i..].find('/').map(|j| i + j));
        let (host, path) = url.split_at(path.unwrap());
        let get = |path: &str, range: &str| {
            let s = session::Session::new(host, "", host, Vec::new());
            let mut r = s.send("GET", path, None, &[("range", range)]).unwrap();
            let total = r
                .headers()
                .get("content-range")
                .map(|v| v.to_str().unwrap().to_owned());
            (
                r.status().as_u16(),
                total,
                r.body_mut().read_to_vec().unwrap(),
            )
        };
        let (status, range, body) = get(path, "bytes=4-7");
        assert_eq!((status, body), (206, b"ftyp".to_vec()));
        assert_eq!(range, Some(format!("bytes 4-7/{len}")));
        assert_eq!(get(path, "bytes=0-").2.len() as u64, len);
        assert_eq!(get(&format!("{path}9"), "bytes=0-").0, 404);

        let signed_out = None;
        session::set_current(signed_out);
        configure(None, || {});
        nothing();
        assert!(clip(last).is_none());
        let weak = Arc::downgrade(&shared);
        drop(shared);
        soon("its thread to end", || weak.upgrade().is_none());
    }
}
