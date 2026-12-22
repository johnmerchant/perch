//! Pre-roll: the last seconds of chosen cameras' live video, kept on this
//! computer, so that what led up to an alert can be watched at once, even
//! when Frigate is slow or gone.
//!
//! A thread per camera reads go2rtc's stream, as the live view does, and
//! puts it in a `Ring` as it comes: nothing is decoded. An alert (or the
//! user) cuts a `Clip` from the ring, which the media proxy serves.
//!
//! Both live in memory files (`memfd`), not on the heap: a stream is a
//! churn of small pieces, and measured over two hours of four cameras the
//! heap grew to 1.2 to 3 times what was kept, and gave none of it back
//! when freed. A hole punched in a memory file gives back its pages at
//! once. No other process or user can open one, it never reaches a disk
//! (but by swapping), and it is gone with Perch, however Perch ends.
//!
//! With pre-roll off there is no `Buffers`: no thread, socket or memory.

use crate::fmp4::{Fragment, Init, Part, Reader, Rebase};
use crate::sync::lock;
use crate::{events, frigate, model, proxy, session};
use rustix::fs::{fallocate, memfd_create, FallocateFlags, MemfdFlags};
use serde_json::Value;
use std::collections::VecDeque;
use std::fs::File;
use std::io;
use std::os::unix::fs::FileExt;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{mpsc, Arc, Mutex};
use std::time::{Duration, Instant, SystemTime};

/// The most one camera's ring holds, and all of them together (shared
/// evenly), in bytes. Hard limits: the oldest video goes first.
pub const PER_CAMERA: u64 = 32 << 20;
pub const ALL_CAMERAS: u64 = 128 << 20;
/// The clips kept, the oldest going first, and all their bytes.
const MAX_CLIPS: usize = 10;
const ALL_CLIPS: u64 = 64 << 20;
/// The least `recent` keeps while more is coming.
const ENOUGH: Duration = Duration::from_secs(5);
/// How long after an alert its clip goes on, and how much that may add.
const AFTER: Duration = Duration::from_secs(5);
const AFTER_BYTES: u64 = 8 << 20;
/// An alert makes a clip only of video newer than this.
const FRESH: Duration = Duration::from_secs(15);
/// What keeping count of a key frame's worth of video costs, about.
const GROUP_COST: u64 = 64;
/// The wait before opening a stream again: at first, and at most, doubling
/// between. One go2rtc refuses waits the longest at once.
const FIRST_WAIT: Duration = Duration::from_secs(1);
const LONGEST_WAIT: Duration = Duration::from_secs(60);

// ---- Storage ----------------------------------------------------------------

fn memory_file() -> io::Result<File> {
    Ok(File::from(memfd_create(
        "perch-pre-roll",
        MemfdFlags::CLOEXEC,
    )?))
}

const PAGE: u64 = 4096;

/// A key frame and what follows it, up to the next: the least that plays.
#[derive(Debug, Clone, Copy)]
struct Group {
    at: u64,
    len: u64,
    arrived: Duration,
    /// Which run of times it belongs to: each connection starts its own.
    timeline: u32,
}

/// The last `keep` of a stream, in whole groups, within `cap` bytes.
pub struct Ring {
    file: File,
    /// Everything before this has been given back.
    freed: u64,
    end: u64,
    keep: Duration,
    cap: u64,
    init: Option<Arc<Init>>,
    /// A changed init segment, in force from the next key frame, so that
    /// the old video stays until there is new.
    next_init: Option<Arc<Init>>,
    groups: VecDeque<Group>,
    /// Bytes in the groups, with `GROUP_COST` for each.
    held: u64,
    timeline: u32,
    /// Something was lost: only a key frame can follow.
    waiting: bool,
    /// Where the video so far ends, by the stream's own clock.
    video_end: f64,
    latest: Duration,
    cuts: Vec<Cut>,
    live: Vec<Live>,
    connected: bool,
    closed: bool,
}

/// A clip still being added to.
struct Cut {
    clip: Arc<Clip>,
    rebase: Rebase,
    timeline: u32,
    first: Duration,
    until: Duration,
}

/// A live view fed from this ring.
struct Live {
    tx: mpsc::SyncSender<Vec<u8>>,
    /// None until a key frame comes.
    rebase: Option<Rebase>,
}

impl Ring {
    pub fn new(keep: Duration, cap: u64) -> io::Result<Self> {
        Ok(Self {
            file: memory_file()?,
            freed: 0,
            end: 0,
            keep,
            cap,
            init: None,
            next_init: None,
            groups: VecDeque::new(),
            held: 0,
            timeline: 0,
            waiting: true,
            video_end: 0.0,
            latest: Duration::ZERO,
            cuts: Vec::new(),
            live: Vec::new(),
            connected: false,
            closed: false,
        })
    }

    pub fn limit(&mut self, keep: Duration, cap: u64) -> io::Result<()> {
        self.keep = keep;
        self.cap = cap;
        if !self.make_room(0, true)? {
            self.clear()?;
        }
        self.trim(self.latest)
    }

    /// The bytes held.
    pub fn len(&self) -> u64 {
        self.held
    }

    /// From the oldest video held to the newest.
    pub fn span(&self) -> Duration {
        self.groups
            .front()
            .map_or(Duration::ZERO, |g| self.latest.saturating_sub(g.arrived))
    }

    /// The connection ended: what is held stays, and what comes next is on
    /// a timeline of its own.
    fn disconnected(&mut self) {
        self.connected = false;
        self.waiting = true;
        self.timeline = self.timeline.wrapping_add(1);
        self.live.clear();
    }

    /// Let go of everything, for good.
    fn close(&mut self) {
        self.closed = true;
        self.disconnected();
        self.finish_cuts();
        let _ = self.clear();
    }

    fn finish_cuts(&mut self) {
        for c in self.cuts.drain(..) {
            c.clip.finish();
        }
    }

    fn clear(&mut self) -> io::Result<()> {
        self.groups.clear();
        self.held = 0;
        self.waiting = true;
        self.give_back()
    }

    /// Free the memory before the oldest group.
    fn give_back(&mut self) -> io::Result<()> {
        // A whole page past the end, when nothing is held.
        let to = match self.groups.front() {
            Some(g) => g.at / PAGE * PAGE,
            None => self.end.div_ceil(PAGE) * PAGE,
        };
        if to > self.freed {
            fallocate(
                &self.file,
                FallocateFlags::PUNCH_HOLE | FallocateFlags::KEEP_SIZE,
                self.freed,
                to - self.freed,
            )?;
            self.freed = to;
            self.end = self.end.max(to);
        }
        Ok(())
    }

    /// Drop old groups until `more` bytes fit; the last one too, unless
    /// `last` (it is still being added to). False if they can't.
    fn make_room(&mut self, more: u64, last: bool) -> io::Result<bool> {
        let mut dropped = false;
        while self.held.saturating_add(more) > self.cap && self.groups.len() > usize::from(last) {
            self.drop_oldest();
            dropped = true;
        }
        if dropped {
            self.give_back()?;
        }
        Ok(self.held.saturating_add(more) <= self.cap)
    }

    fn drop_oldest(&mut self) {
        if let Some(g) = self.groups.pop_front() {
            self.held = self.held.saturating_sub(g.len + GROUP_COST);
        }
    }

    /// Drop groups not needed for the last `keep` before `now`.
    fn trim(&mut self, now: Duration) -> io::Result<()> {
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
            self.give_back()?;
        }
        Ok(())
    }

    /// Take the next part of the stream, which came at `now` (on any clock
    /// that only goes forward).
    pub fn push(&mut self, part: Part, now: Duration) -> io::Result<()> {
        if self.closed {
            return Ok(());
        }
        let f = match part {
            Part::Init(init) => {
                self.connected = true;
                self.waiting = true;
                self.timeline = self.timeline.wrapping_add(1);
                self.live.retain(|l| l.rebase.is_none());
                self.next_init = (self.init.as_ref() != Some(&init)).then_some(init);
                return Ok(());
            }
            Part::Damaged => {
                self.waiting = true;
                return Ok(());
            }
            Part::Fragment(f) => f,
        };
        if f.key {
            if let Some(init) = self.next_init.take() {
                self.finish_cuts();
                self.clear()?;
                self.init = Some(init);
            }
        }
        let Some(init) = self.init.clone().filter(|_| f.key || !self.waiting) else {
            return Ok(());
        };
        if !f.follows(&init, self.video_end) {
            if !f.key {
                self.waiting = true;
                return Ok(());
            }
            self.timeline = self.timeline.wrapping_add(1);
            // Their players start again on the new timeline.
            self.live.retain(|l| l.rebase.is_none());
        }
        let len = f.bytes.len() as u64;
        if !self.make_room(len + GROUP_COST, !f.key)? {
            // One group too big to keep: wait for another.
            return self.clear();
        }
        self.file.write_all_at(&f.bytes, self.end)?;
        if let Some(g) = self.groups.back_mut().filter(|_| !f.key) {
            g.len += len;
            self.held += len;
        } else {
            self.groups.push_back(Group {
                at: self.end,
                len,
                arrived: now,
                timeline: self.timeline,
            });
            self.held += len + GROUP_COST;
        }
        self.end += len;
        self.waiting = false;
        self.latest = now;
        if let Some((_, end)) = f.video(&init) {
            self.video_end = end;
        }
        self.extend_cuts(&init, &f, now);
        self.feed_live(&init, &f);
        self.trim(now)
    }

    fn extend_cuts(&mut self, init: &Init, f: &Fragment, now: Duration) {
        let timeline = self.timeline;
        self.cuts.retain_mut(|c| {
            let going = now <= c.until && {
                let mut f = f.clone();
                if c.timeline != timeline {
                    c.timeline = timeline;
                    c.rebase.restart(now.saturating_sub(c.first).as_secs_f64());
                }
                !c.rebase.apply(init, &mut f) || c.clip.append(&f.bytes).unwrap_or(false)
            };
            if !going {
                c.clip.finish();
            }
            going
        });
    }

    fn feed_live(&mut self, init: &Init, f: &Fragment) {
        self.live.retain_mut(|l| {
            let mut bytes = Vec::new();
            if l.rebase.is_none() && f.key {
                bytes.clone_from(&init.bytes);
                l.rebase = Some(Rebase::default());
            }
            let Some(rebase) = &mut l.rebase else {
                return true;
            };
            let mut f = f.clone();
            if !rebase.apply(init, &mut f) {
                // Sound that doesn't fit is left out; a picture ends it.
                return f.video(init).is_none();
            }
            bytes.extend(f.bytes);
            // A player that stopped reading must not hold up the ring.
            l.tx.try_send(bytes).is_ok()
        });
    }

    /// Video as it comes, from the next key frame, as go2rtc would send it.
    fn join(&mut self) -> Option<mpsc::Receiver<Vec<u8>>> {
        if !self.connected || self.closed {
            return None;
        }
        let (tx, rx) = mpsc::sync_channel(256);
        self.live.push(Live { tx, rebase: None });
        Some(rx)
    }

    /// Copy what is held into a clip, and go on adding to it for `after`.
    /// `now` is also `clock` (seconds since the epoch). None when nothing
    /// is held.
    pub fn cut(
        &mut self,
        now: Duration,
        after: Duration,
        clock: f64,
    ) -> io::Result<Option<Arc<Clip>>> {
        let (Some(init), Some(first)) = (self.init.clone(), self.groups.front().copied()) else {
            return Ok(None);
        };
        let clip = Clip {
            file: memory_file()?,
            len: AtomicU64::new(0),
            limit: AtomicU64::new(u64::MAX),
            start: clock - now.saturating_sub(first.arrived).as_secs_f64(),
        };
        clip.append(&init.bytes)?;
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
                clip.append(&out)?;
                out.clear();
            }
        }
        let clip = Arc::new(clip);
        if after.is_zero() || timeline != self.timeline {
            clip.finish();
        } else {
            clip.limit
                .store(clip.len() + AFTER_BYTES, Ordering::Relaxed);
            self.cuts.push(Cut {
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

/// A stretch of video cut from a ring: a fragmented MP4 that starts at 0.
/// It only grows, so what a player has read of it stays true.
pub struct Clip {
    file: File,
    len: AtomicU64,
    /// The most it may grow to; its length, once it is done growing.
    limit: AtomicU64,
    /// When it starts, by this computer's clock (seconds since the epoch).
    pub start: f64,
}

impl Clip {
    pub fn len(&self) -> u64 {
        self.len.load(Ordering::Acquire)
    }

    fn limit(&self) -> u64 {
        self.limit.load(Ordering::Relaxed)
    }

    fn finish(&self) {
        self.limit.store(self.len(), Ordering::Relaxed);
    }

    /// Add to the end; false when there is no more room. Only under the
    /// lock of the ring it is cut from.
    fn append(&self, bytes: &[u8]) -> io::Result<bool> {
        let len = self.len();
        let to = len + bytes.len() as u64;
        if to > self.limit() {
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

// ---- Streams ------------------------------------------------------------------

/// What a stream's thread and everyone else share.
struct Shared {
    ring: Mutex<Ring>,
    stop: AtomicBool,
    /// The open connection, to break it off.
    socket: Mutex<Option<std::net::TcpStream>>,
    began: Instant,
}

impl Shared {
    fn now(&self) -> Duration {
        self.began.elapsed()
    }

    fn stopped(&self) -> bool {
        self.stop.load(Ordering::SeqCst)
    }

    fn cut(&self, after: Duration, oldest: Duration) -> Option<Arc<Clip>> {
        let mut ring = lock(&self.ring);
        let now = self.now();
        if now.saturating_sub(ring.latest) > oldest {
            return None;
        }
        let clock = SystemTime::now()
            .duration_since(SystemTime::UNIX_EPOCH)
            .unwrap_or_default()
            .as_secs_f64();
        ring.cut(now, after, clock).unwrap_or_else(|e| {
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
        server: &Server,
        keep: Duration,
        cap: u64,
    ) -> io::Result<Self> {
        let shared = Arc::new(Shared {
            ring: Mutex::new(Ring::new(keep, cap)?),
            stop: AtomicBool::new(false),
            socket: Mutex::new(None),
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
    /// Its thread ends at once, or, if it is waiting for a server that
    /// doesn't answer, when that times out; the video goes now.
    fn drop(&mut self) {
        self.shared.stop.store(true, Ordering::SeqCst);
        if let Some(s) = lock(&self.shared.socket).take() {
            let _ = s.shutdown(std::net::Shutdown::Both);
        }
        self.thread.unpark();
        lock(&self.shared.ring).close();
    }
}

/// The wait after a connection that lasted `lasted`, the wait before it
/// having been `last`.
fn next_wait(last: Duration, lasted: Duration, refused: bool) -> Duration {
    if refused {
        LONGEST_WAIT
    } else if lasted >= events::HEALTHY {
        FIRST_WAIT
    } else {
        (last * 2).clamp(FIRST_WAIT, LONGEST_WAIT)
    }
}

fn run(shared: &Shared, stream: &str, server: &Server) {
    let mut wait = Duration::ZERO;
    while !shared.stopped() {
        let began = Instant::now();
        let ended = receive(shared, stream, server);
        lock(&shared.ring).disconnected();
        *lock(&shared.socket) = None;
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
        wait = next_wait(wait, began.elapsed(), refused);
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

/// Fill the ring from one connection, until it ends: why it did.
fn receive(shared: &Shared, stream: &str, server: &Server) -> Result<String, proxy::Refusal> {
    let Some(s) = session::current().filter(|s| Server::of(s) == *server) else {
        return Ok("not connected".to_owned());
    };
    let mut ws = proxy::dial(&s, stream)?;
    *lock(&shared.socket) = session::tcp(&ws).and_then(|t| t.try_clone().ok());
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
        // The socket's own time limit ends a stream that goes quiet.
        result = match ws.read() {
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

// ---- All of it ------------------------------------------------------------------

/// Which server and login the video is from.
#[derive(Clone, PartialEq)]
struct Server {
    key: String,
    user: String,
}

impl Server {
    fn of(s: &session::Session) -> Self {
        Self {
            key: s.key.clone(),
            user: s.user.clone(),
        }
    }
}

/// What to keep.
#[derive(Clone, Debug, PartialEq)]
pub struct Settings {
    /// Each camera, and its go2rtc stream to keep.
    pub cameras: Vec<(String, String)>,
    pub keep: Duration,
    /// Keep clips for detections, not only alerts.
    pub detections: bool,
}

struct Kept {
    id: i32,
    /// The review item it led up to; "" when the user asked for it.
    review: String,
    clip: Arc<Clip>,
}

struct Buffers {
    settings: Settings,
    server: Server,
    streams: Vec<Stream>,
    clips: VecDeque<Kept>,
    changed: Box<dyn Fn() + Send>,
}

static BUFFERS: Mutex<Option<Buffers>> = Mutex::new(None);
/// Never used twice, so an old clip's address never plays another.
static LAST_ID: Mutex<i32> = Mutex::new(0);

fn cap_for(cameras: usize) -> u64 {
    (ALL_CAMERAS / (cameras.max(1) as u64)).min(PER_CAMERA)
}

/// Keep what `settings` says from now on; None stops, and frees all of it,
/// clips too. `changed` is called when a clip comes or goes.
pub fn configure(settings: Option<Settings>, changed: impl Fn() + Send + 'static) {
    let mut buffers = lock(&BUFFERS);
    let (Some(settings), Some(s)) = (settings, session::current()) else {
        *buffers = None;
        return;
    };
    let server = Server::of(&s);
    if buffers.as_ref().is_some_and(|b| b.server != server) {
        *buffers = None;
    }
    let b = buffers.get_or_insert_with(|| Buffers {
        settings: Settings {
            cameras: Vec::new(),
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
    let cap = cap_for(settings.cameras.len());
    b.streams.retain(|s| {
        settings
            .cameras
            .iter()
            .any(|(c, n)| *c == s.camera && *n == s.name)
    });
    for s in &b.streams {
        if let Err(e) = lock(&s.shared.ring).limit(settings.keep, cap) {
            log::warn!("pre-roll {}: {e}", s.name);
        }
    }
    for (camera, name) in &settings.cameras {
        if b.streams.iter().any(|s| s.camera == *camera) {
            continue;
        }
        match Stream::start(camera, name, &b.server, settings.keep, cap) {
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

/// Add a clip, cut from `from`, dropping the oldest to stay within bounds;
/// its id.
fn keep(from: &Arc<Shared>, review: &str, clip: Arc<Clip>) -> Option<i32> {
    let mut buffers = lock(&BUFFERS);
    // Stopped meanwhile, or already kept.
    let b = buffers.as_mut()?;
    if !b.streams.iter().any(|s| Arc::ptr_eq(&s.shared, from))
        || (!review.is_empty() && b.clips.iter().any(|k| k.review == review))
    {
        return None;
    }
    let id = {
        let mut last = lock(&LAST_ID);
        *last = last.wrapping_add(1).max(1);
        *last
    };
    if review.is_empty() {
        b.clips.retain(|k| !k.review.is_empty());
    }
    b.clips.push_back(Kept {
        id,
        review: review.to_owned(),
        clip,
    });
    bound(&mut b.clips);
    (b.changed)();
    Some(id)
}

fn bound(clips: &mut VecDeque<Kept>) {
    while clips.len() > MAX_CLIPS
        || (clips.len() > 1 && clips.iter().map(|k| k.clip.limit()).sum::<u64>() > ALL_CLIPS)
    {
        clips.pop_front();
    }
}

/// A review item started or changed: keep what led up to an alert.
pub fn review(update: &Value) {
    let detections = match lock(&BUFFERS).as_ref() {
        Some(b) => b.settings.detections,
        None => return,
    };
    let update: model::ReviewUpdate = model::from_value(update);
    if !frigate::worth_notifying(&update, true, detections, &[]) || update.after.id.is_empty() {
        return;
    }
    let Some(from) = shared(&update.after.camera) else {
        return;
    };
    // Copying it may take a moment: not on the Qt thread.
    std::thread::spawn(move || {
        if let Some(clip) = from.cut(AFTER, FRESH) {
            keep(&from, &update.after.id, clip);
        }
    });
}

/// `camera`'s video is being kept.
pub fn keeps(camera: &str) -> bool {
    shared(camera).is_some()
}

/// Keep `camera`'s video up to now, however old; its id, or 0 when there
/// is none, or not yet enough to be worth watching with more on its way.
pub fn recent(camera: &str) -> i32 {
    let enough = |from: &Shared| {
        let ring = lock(&from.ring);
        !ring.connected || ring.span() >= ENOUGH
    };
    shared(camera)
        .filter(|from| enough(from))
        .and_then(|from| keep(&from, "", from.cut(Duration::ZERO, Duration::MAX)?))
        .unwrap_or(0)
}

/// The clip that led up to a review item, or 0.
pub fn clip_for(review: &str) -> i32 {
    let buffers = lock(&BUFFERS);
    buffers
        .iter()
        .flat_map(|b| &b.clips)
        .find(|k| !review.is_empty() && k.review == review)
        .map_or(0, |k| k.id)
}

pub fn clip(id: i32) -> Option<Arc<Clip>> {
    let buffers = lock(&BUFFERS);
    let clips = &buffers.as_ref()?.clips;
    clips.iter().find(|k| k.id == id).map(|k| k.clip.clone())
}

/// `stream`'s live video from the connection already open for it, if there
/// is one.
pub fn join(stream: &str) -> Option<mpsc::Receiver<Vec<u8>>> {
    let buffers = lock(&BUFFERS);
    let streams = &buffers.as_ref()?.streams;
    let s = streams.iter().find(|s| s.name == stream)?;
    let rx = lock(&s.shared.ring).join();
    rx
}

/// What pre-roll takes now: bytes a second downloaded, as measured over
/// what is held (0 until there is enough), and bytes of memory, clips
/// included.
pub fn usage() -> (f64, u64) {
    let buffers = lock(&BUFFERS);
    let Some(b) = buffers.as_ref() else {
        return (0.0, 0);
    };
    let mut rate = 0.0;
    let mut held = b.clips.iter().map(|k| k.clip.len()).sum();
    for s in &b.streams {
        let ring = lock(&s.shared.ring);
        held += ring.len();
        if ring.connected && ring.span() >= Duration::from_secs(5) {
            #[allow(clippy::cast_precision_loss)]
            let bytes = ring.len() as f64;
            rate += bytes / ring.span().as_secs_f64();
        }
    }
    (rate, held)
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

    /// A ring being fed one connection.
    struct Feed(Ring, Reader);

    impl Feed {
        fn new(cap: u64) -> Self {
            let mut f = Self(Ring::new(KEEP, cap).unwrap(), Reader::default());
            f.send(&sample::init(0), at(0));
            f
        }
        fn send(&mut self, bytes: &[u8], now: Duration) {
            let ring = &mut self.0;
            self.1.feed(bytes, |p| ring.push(p, now).unwrap()).unwrap();
            check(ring);
        }
        /// Video frames `n`, which came when they should.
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

    /// What must hold of a ring at any time.
    fn check(r: &Ring) {
        assert!(r.held <= r.cap, "{} over {}", r.held, r.cap);
        let sum: u64 = r.groups.iter().map(|g| g.len + GROUP_COST).sum();
        assert_eq!(sum, r.held);
        assert!(allocated(&r.file) <= r.held + 2 * PAGE);
    }

    fn allocated(f: &File) -> u64 {
        use std::os::unix::fs::MetadataExt;
        f.metadata().unwrap().blocks() * 512
    }

    /// The video times of a clip's fragments, each a key frame or not;
    /// nothing in it may be damaged, and it must start with a key frame.
    fn times(clip: &Arc<Clip>) -> Vec<(f64, bool)> {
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
        // From 15 s, the key frame at least 5 s before 20.3 s.
        assert_eq!(f.0.groups.front().unwrap().arrived, at(150));
        let clip = f.cut(at(203), Duration::ZERO);
        let t = times(&clip);
        assert_eq!(t.len(), 54);
        assert_eq!(t.last().unwrap().0, 5.3);
        assert!((clip.start - (1000.0 - 5.3)).abs() < 1e-6);
        // Fewer seconds, and memory given back at once.
        f.0.limit(Duration::from_secs(1), 1 << 20).unwrap();
        check(&f.0);
        assert_eq!(f.0.groups.len(), 2);
    }

    #[test]
    fn never_goes_over_its_cap() {
        let mut f = Feed::new(20_000);
        f.frames(0..100, 500);
        // A second takes about 7 KB: two and a part fit.
        let t = times(&f.cut(at(99), Duration::ZERO));
        assert!((20..=30).contains(&t.len()), "{}", t.len());
        // A group that never ends is let go, and then only a key frame will do.
        for i in 101..200 {
            f.send(&frame(1, i * 9000, 9000, sample::DELTA, &[1; 500]), at(i));
        }
        assert!(f.0.groups.is_empty());
        assert!(f.0.cut(at(200), Duration::ZERO, 0.0).unwrap().is_none());
        assert_eq!(allocated(&f.0.file), 0);
        // So is a frame larger than all of it.
        f.send(&video(200, 30_000), at(200));
        assert!(f.0.groups.is_empty());
        f.frames(210..215, 100);
        assert_eq!(times(&f.cut(at(214), Duration::ZERO)).len(), 5);
        // A lower cap applies at once.
        f.0.limit(KEEP, 100).unwrap();
        check(&f.0);
    }

    #[test]
    fn a_clip_goes_on_after_the_alert() {
        let mut f = Feed::new(1 << 20);
        f.frames(0..35, 100);
        let clip = f.cut(at(34), Duration::from_secs(1));
        let before = clip.len();
        assert_eq!(times(&clip).len(), 35);
        assert_eq!(clip.limit(), before + AFTER_BYTES);
        f.frames(35..60, 100);
        assert_eq!(times(&clip).len(), 45);
        assert_eq!(clip.limit(), clip.len());
        assert!(f.0.cuts.is_empty());
    }

    #[test]
    fn a_lost_connection_keeps_the_video_and_a_new_one_adds_to_it() {
        let mut f = Feed::new(1 << 20);
        f.frames(0..25, 100);
        f.0.disconnected();
        assert_eq!(times(&f.cut(at(900), Duration::ZERO)).len(), 25);
        // Connected again, and no key frame yet: still there.
        f.reconnect(0, at(30));
        f.send(&video(3, 100), at(33));
        let clip = f.cut(at(33), Duration::from_secs(9));
        assert_eq!(times(&clip).len(), 25);
        // The new connection's times start at 0 again.
        for i in 0..5 {
            f.send(&video(i, 100), at(40 + i));
        }
        let t = times(&f.cut(at(44), Duration::ZERO));
        assert_eq!(t.len(), 30);
        assert_eq!((t[24].0, t[25].0), (2.4, 4.0));
        // A stream of another kind can't follow in the same clip.
        f.reconnect(1, at(50));
        assert_eq!(times(&f.cut(at(50), Duration::ZERO)).len(), 30);
        f.send(&video(0, 100), at(51));
        assert_eq!(times(&f.cut(at(51), Duration::ZERO)).len(), 1);
        assert!(f.0.cuts.is_empty());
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
        let t = times(&clip);
        assert_eq!(t.len(), 25);
        assert_eq!(t[20].0, 3.0);
    }

    #[test]
    fn damage_waits_for_a_key_frame() {
        let mut f = Feed::new(1 << 20);
        f.frames(0..5, 100);
        f.send(&frame(7, 0, 1, KEY, b"unknown track"), at(5));
        f.frames(6..15, 100);
        let t = times(&f.cut(at(14), Duration::ZERO));
        // 5 before it, then from the key frame at 1 s.
        assert_eq!(t.len(), 10);
        assert_eq!(t[5], (1.0, true));
        // Times that leap go on after a gap, at a key frame.
        f.send(
            &frame(1, u64::MAX - 9000, 9000, sample::DELTA, b"x"),
            at(15),
        );
        f.send(&frame(1, 1 << 40, 9000, KEY, b"x"), at(20));
        let t = times(&f.cut(at(20), Duration::ZERO));
        assert_eq!(t.last(), Some(&(2.0, true)));
    }

    #[test]
    fn a_live_view_joins_at_a_key_frame() {
        let mut f = Feed::new(1 << 20);
        f.frames(0..15, 100);
        let rx = f.0.join().unwrap();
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
        // One that stops reading is dropped, and holds nothing up.
        f.frames(25..400, 100);
        assert!(f.0.live.is_empty());
        // Losing the connection ends the view, and none can join.
        let rx = {
            let rx = f.0.join().unwrap();
            f.0.disconnected();
            rx
        };
        assert!(matches!(
            rx.try_recv(),
            Err(mpsc::TryRecvError::Disconnected)
        ));
        assert!(f.0.join().is_none());
    }

    #[test]
    fn closing_frees_everything() {
        let mut f = Feed::new(1 << 20);
        f.frames(0..50, 1000);
        assert!(allocated(&f.0.file) > 0);
        f.0.close();
        assert_eq!((allocated(&f.0.file), f.0.len()), (0, 0));
        f.frames(50..70, 1000);
        assert_eq!(f.0.len(), 0);
    }

    #[test]
    fn clips_are_bounded_in_number_and_size() {
        let clip = |id: i32, limit: u64| Kept {
            id,
            review: id.to_string(),
            clip: Arc::new(Clip {
                file: memory_file().unwrap(),
                len: AtomicU64::new(0),
                limit: AtomicU64::new(limit),
                start: 0.0,
            }),
        };
        let mut clips: VecDeque<Kept> = (0..15).map(|i| clip(i, 10)).collect();
        bound(&mut clips);
        assert_eq!((clips.len(), clips[0].id), (MAX_CLIPS, 5));
        clips.push_back(clip(20, ALL_CLIPS - 15));
        bound(&mut clips);
        assert_eq!(clips.len(), 2);
        assert!(cap_for(0) == PER_CAMERA && cap_for(4) == PER_CAMERA);
        assert_eq!(cap_for(16) * 16, ALL_CAMERAS);
    }

    #[test]
    fn waits_longer_each_time_but_not_after_a_good_run() {
        let short = Duration::from_millis(5);
        let mut wait = Duration::ZERO;
        let mut waits = Vec::new();
        for _ in 0..8 {
            wait = next_wait(wait, short, false);
            waits.push(wait.as_secs());
        }
        assert_eq!(waits, [1, 2, 4, 8, 16, 32, 60, 60]);
        assert_eq!(next_wait(wait, events::HEALTHY, false), FIRST_WAIT);
        assert_eq!(next_wait(FIRST_WAIT, short, true), LONGEST_WAIT);
    }

    /// go2rtc, as far as this needs: frames as fast as 100 a second to all
    /// who ask, until `stop`; how many asked.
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

    /// Off, on, the server gone, and off again: one test, as there is one
    /// session and one set of buffers.
    #[test]
    fn from_off_to_off() {
        let settings = Settings {
            cameras: vec![("a".into(), "a_sub".into())],
            keep: KEEP,
            detections: false,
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
            assert_eq!(usage().1, 0);
        };
        nothing();
        // Not connected: still nothing.
        configure(Some(settings.clone()), || {});
        nothing();

        let stop = Arc::new(AtomicBool::new(false));
        let (base, asked) = go2rtc(&stop);
        session::set_current(Some(session::Session::new(&base, "", &base, Vec::new())));
        configure(Some(settings.clone()), || {});
        let shared = super::shared("a").unwrap();
        soon("video", || lock(&shared.ring).groups.len() > 2);
        // Too little yet, and more is coming.
        assert_eq!(recent("a"), 0);
        // A live view of the same stream takes no connection of its own.
        let live = join("a_sub").unwrap();
        assert_ne!(live.recv_timeout(KEEP).unwrap().len(), 0);
        assert_eq!(asked.load(Ordering::SeqCst), 1);
        // An alert makes one clip; a detection none.
        alert("2", "detection");
        alert("3", "alert");
        soon("a clip", || clip_for("3") != 0);
        let id = clip_for("3");
        alert("3", "alert");
        // Held off, the stream stops, and the clip stays.
        let held = Settings {
            cameras: Vec::new(),
            ..settings.clone()
        };
        configure(Some(held), || {});
        assert_eq!((clip_for("3"), clip_for("2"), recent("a")), (id, 0, 0));
        assert_eq!(lock(&shared.ring).len(), 0);
        configure(Some(settings), || {});
        let shared = super::shared("a").unwrap();
        soon("video again", || lock(&shared.ring).groups.len() > 2);

        // The server goes: what is held can still be made into a clip,
        // and played through the proxy.
        stop.store(true, Ordering::SeqCst);
        soon("the end", || !lock(&shared.ring).connected);
        let last = recent("a");
        assert!(last > id);
        let len = clip(last).unwrap().len();
        assert_ne!(times(&clip(last).unwrap()).len(), 0);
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

        // Signed out, then off: all of it goes.
        session::set_current(None);
        configure(None, || {});
        nothing();
        assert!(clip(last).is_none());
        let weak = Arc::downgrade(&shared);
        drop(shared);
        soon("its thread to end", || weak.upgrade().is_none());
    }
}
