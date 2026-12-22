//! The recording open in Perch, as a media player other programs can see and
//! control (MPRIS): Plasma puts its play, pause, next and previous buttons in
//! the task manager's window preview, and the media keys work.
//!
//! The name is on the bus only while a recording is open, and with it one
//! thread that sleeps until something is asked or changes. Live video is
//! never here. With several recordings open (one full screen over its page),
//! the one opened last is the player.

use dbus::arg::{Append, PropMap, RefArg, Variant};
use dbus::channel::{BusType, Channel};
use dbus::strings::Path;
use dbus::Message;
use rustix::event::{poll, PollFd, PollFlags};
use std::io::{ErrorKind, Read, Write};
use std::os::fd::BorrowedFd;
use std::os::unix::net::UnixStream;
use std::sync::Mutex;
use std::time::{Duration, Instant};

const PREFIX: &str = "org.mpris.MediaPlayer2.";
const PATH: &str = "/org/mpris/MediaPlayer2";
const ROOT: &str = "org.mpris.MediaPlayer2";
const PLAYER: &str = "org.mpris.MediaPlayer2.Player";
const PROPERTIES: &str = "org.freedesktop.DBus.Properties";
/// A position this far from where playing on would have led is a seek.
const SEEK: f64 = 2.0;

/// What a recording is and how it stands. Times are in seconds.
#[derive(Clone, Debug, PartialEq)]
pub struct Recording {
    /// What happened, and where and when.
    pub title: String,
    pub subtitle: String,
    pub playing: bool,
    pub rate: f64,
    pub length: f64,
    /// Where it was `at` that moment.
    pub position: f64,
    pub at: Instant,
    /// There are alerts and detections before and after to go to.
    pub can_skip: bool,
}

impl Recording {
    fn position_at(&self, now: Instant) -> f64 {
        let on = if self.playing {
            now.saturating_duration_since(self.at).as_secs_f64() * self.rate
        } else {
            0.0
        };
        let end = if self.length > 0.0 {
            self.length
        } else {
            f64::INFINITY
        };
        (self.position + on).clamp(0.0, end.max(self.position))
    }

    /// `next` is the same recording, played on: nothing to tell anyone.
    fn leads_to(&self, next: &Self) -> bool {
        self.same_but_position(next) && !self.jumps_to(next)
    }

    fn same_but_position(&self, next: &Self) -> bool {
        let moved = Self {
            position: self.position,
            at: self.at,
            ..next.clone()
        };
        *self == moved
    }

    fn jumps_to(&self, next: &Self) -> bool {
        (self.position_at(next.at) - next.position).abs() > SEEK
    }
}

/// What somebody asks of the recording.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Ask {
    Play,
    Pause,
    /// To the next alert or detection (1) or the one before (-1).
    Skip(i32),
    /// To this many seconds in.
    Seek(f64),
    /// Show the window.
    Raise,
}

struct Open {
    key: u64,
    recording: Recording,
    ask: Box<dyn Fn(Ask) + Send>,
}

struct Recordings {
    open: Vec<Open>,
    next: u64,
    /// Written to wake the thread; closed to end it.
    wake: Option<UnixStream>,
}

static RECORDINGS: Mutex<Recordings> = Mutex::new(Recordings {
    open: Vec::new(),
    next: 1,
    wake: None,
});

/// A recording is open; `ask` is called, on another thread, with what is
/// asked of it. The key is for `update` and `close`.
pub fn open(recording: Recording, ask: Box<dyn Fn(Ask) + Send>) -> u64 {
    let mut all = crate::sync::lock(&RECORDINGS);
    let key = all.next;
    all.next += 1;
    all.open.push(Open {
        key,
        recording,
        ask,
    });
    if all.wake.is_some() {
        all.wake();
    } else {
        match start() {
            Ok(wake) => all.wake = Some(wake),
            Err(e) => log::warn!("no playback controls for other programs: {e}"),
        }
    }
    key
}

pub fn update(key: u64, recording: Recording) {
    let mut all = crate::sync::lock(&RECORDINGS);
    let Some(open) = all.open.iter_mut().find(|o| o.key == key) else {
        return;
    };
    let quiet = open.recording.leads_to(&recording);
    open.recording = recording;
    if !quiet {
        all.wake();
    }
}

pub fn close(key: u64) {
    let mut all = crate::sync::lock(&RECORDINGS);
    all.open.retain(|o| o.key != key);
    if all.open.is_empty() {
        all.wake = None;
    } else {
        all.wake();
    }
}

impl Recordings {
    fn wake(&self) {
        if let Some(mut wake) = self.wake.as_ref() {
            // Full means it has yet to look: it will.
            let _ = wake.write(&[1]);
        }
    }
}

/// The recording opened last, and its key.
fn current() -> Option<(u64, Recording)> {
    let all = crate::sync::lock(&RECORDINGS);
    all.open.last().map(|o| (o.key, o.recording.clone()))
}

fn ask(key: u64, what: Ask) {
    let all = crate::sync::lock(&RECORDINGS);
    if let Some(open) = all.open.iter().find(|o| o.key == key) {
        (open.ask)(what);
    }
}

/// Perch's name on the bus as a player. A Flatpak may have one that ends in
/// the app's id without asking, a Snap one that ends in the snap's name.
/// Whatever looks for other players skips this one.
pub fn bus_name() -> String {
    match std::env::var("SNAP_INSTANCE_NAME") {
        Ok(snap) if !snap.is_empty() => format!("{PREFIX}{snap}"),
        _ => format!("{PREFIX}{}", crate::taskbar::desktop_id()),
    }
}

fn start() -> std::io::Result<UnixStream> {
    let (ours, theirs) = UnixStream::pair()?;
    ours.set_nonblocking(true)?;
    theirs.set_nonblocking(true)?;
    std::thread::Builder::new()
        .name("recording".into())
        .spawn(move || {
            if let Err(e) = serve(&theirs) {
                log::warn!("no playback controls for other programs: {e}");
            }
        })?;
    Ok(ours)
}

/// Be the player until told to stop. Leaving the bus gives up the name.
fn serve(wake: &UnixStream) -> Result<(), String> {
    let mut bus = Channel::get_private(BusType::Session).map_err(|e| e.to_string())?;
    bus.set_watch_enabled(true);
    let name = Message::new_method_call(
        "org.freedesktop.DBus",
        "/org/freedesktop/DBus",
        "org.freedesktop.DBus",
        "RequestName",
    )?
    // No flags: if the thread before this one still has it, wait in line.
    .append2(bus_name(), 0u32);
    bus.send_with_reply_and_block(name, Duration::from_secs(5))
        .map_err(|e| e.to_string())?;

    let Some((mut key, mut told)) = current() else {
        return Ok(());
    };
    loop {
        while let Some(call) = bus.pop_message() {
            if call.msg_type() != dbus::MessageType::MethodCall {
                continue;
            }
            let Some((key, now)) = current() else {
                return Ok(());
            };
            let (reply, asked) = answer(&call, key, &now);
            if let Some(what) = asked {
                ask(key, what);
            }
            if let Some(reply) = reply.filter(|_| !call.get_no_reply()) {
                let _ = bus.send(reply);
            }
        }
        let Some((new_key, now)) = current() else {
            return Ok(());
        };
        for signal in news(key, &told, new_key, &now) {
            let _ = bus.send(signal);
        }
        (key, told) = (new_key, now);
        bus.flush();
        if !bus.is_connected() {
            return Err("the session bus went away".to_owned());
        }
        if !wait(wake, &bus) {
            return Ok(());
        }
        let _ = bus.read_write(Some(Duration::ZERO));
    }
}

/// Sleep until the bus or Perch has something to say; false to stop.
fn wait(mut wake: &UnixStream, bus: &Channel) -> bool {
    // SAFETY: the channel's own socket, which stays open as long as the
    // channel, borrowed for longer than `fds`. libdbus gives only its number.
    #[allow(unsafe_code)]
    let fd = unsafe { BorrowedFd::borrow_raw(bus.watch().fd) };
    let mut fds = [
        PollFd::new(wake, PollFlags::IN),
        PollFd::from_borrowed_fd(fd, PollFlags::IN),
    ];
    loop {
        match poll(&mut fds, None) {
            Ok(_) => break,
            Err(rustix::io::Errno::INTR) => {}
            Err(e) => {
                log::warn!("playback controls stopped: {e}");
                return false;
            }
        }
    }
    let mut bytes = [0; 64];
    loop {
        match wake.read(&mut bytes) {
            Ok(0) => return false,
            Ok(_) => {}
            Err(e) if e.kind() == ErrorKind::Interrupted => {}
            Err(e) => return e.kind() == ErrorKind::WouldBlock,
        }
    }
}

/// Answer a call: the reply, and what it asks of the recording.
fn answer(call: &Message, key: u64, now: &Recording) -> (Option<Message>, Option<Ask>) {
    let interface = call.interface().map(|i| i.to_string()).unwrap_or_default();
    let member = call.member().map(|m| m.to_string()).unwrap_or_default();
    let done = || Some(call.method_return());
    match (interface.as_str(), member.as_str()) {
        (PROPERTIES, "GetAll") => {
            let all = properties(&call.get1::<String>().unwrap_or_default(), key, now);
            (Some(call.method_return().append1(all)), None)
        }
        (PROPERTIES, "Get") => {
            let (interface, name) = call.get2::<String, String>();
            let value = properties(&interface.unwrap_or_default(), key, now)
                .remove(&name.unwrap_or_default());
            let reply = match value {
                Some(value) => call.method_return().append1(value),
                None => call.error(
                    &"org.freedesktop.DBus.Error.UnknownProperty".into(),
                    c"No such property",
                ),
            };
            (Some(reply), None)
        }
        (PROPERTIES, "Set") => {
            let reply = call.error(
                &"org.freedesktop.DBus.Error.PropertyReadOnly".into(),
                c"Perch's player cannot be set",
            );
            (Some(reply), None)
        }
        (ROOT, "Raise") => (done(), Some(Ask::Raise)),
        // CanQuit is false.
        (ROOT, "Quit") => (done(), None),
        (PLAYER, "Play") => (done(), Some(Ask::Play)),
        // Stopped, it would no longer be a player to start again.
        (PLAYER, "Pause" | "Stop") => (done(), Some(Ask::Pause)),
        (PLAYER, "PlayPause") => {
            let what = if now.playing { Ask::Pause } else { Ask::Play };
            (done(), Some(what))
        }
        (PLAYER, "Next") => (done(), now.can_skip.then_some(Ask::Skip(1))),
        (PLAYER, "Previous") => (done(), now.can_skip.then_some(Ask::Skip(-1))),
        (PLAYER, "Seek") => {
            let to = call
                .get1::<i64>()
                .map(|by| now.position_at(Instant::now()) + seconds(by));
            (done(), to.map(|t| Ask::Seek(within(t, now))))
        }
        (PLAYER, "SetPosition") => {
            let (track, to) = call.get2::<Path, i64>();
            // For a recording no longer open, or out of it: ignored.
            let to = to
                .map(seconds)
                .filter(|t| track == Some(track_id(key)) && within(*t, now).total_cmp(t).is_eq());
            (done(), to.map(Ask::Seek))
        }
        _ => (dbus::channel::default_reply(call), None),
    }
}

/// What to tell listeners when `old` becomes `new`.
fn news(old_key: u64, old: &Recording, new_key: u64, new: &Recording) -> Vec<Message> {
    let mut signals = Vec::new();
    let same = old_key == new_key;
    if !same || !old.same_but_position(new) {
        // The spec leaves Position out of these.
        let mut changed = properties(PLAYER, new_key, new);
        changed.remove("Position");
        if let Ok(signal) = Message::new_signal(PATH, PROPERTIES, "PropertiesChanged") {
            signals.push(signal.append3(PLAYER, changed, Vec::<String>::new()));
        }
    }
    if !same || old.jumps_to(new) {
        if let Ok(signal) = Message::new_signal(PATH, PLAYER, "Seeked") {
            signals.push(signal.append1(micros(new.position)));
        }
    }
    signals
}

fn properties(interface: &str, key: u64, now: &Recording) -> PropMap {
    let mut map = PropMap::new();
    match interface {
        ROOT => {
            put(&mut map, "Identity", "Perch".to_owned());
            put(&mut map, "DesktopEntry", crate::taskbar::desktop_id());
            put(&mut map, "CanRaise", true);
            put(&mut map, "CanQuit", false);
            put(&mut map, "HasTrackList", false);
            put(&mut map, "SupportedUriSchemes", Vec::<String>::new());
            put(&mut map, "SupportedMimeTypes", Vec::<String>::new());
        }
        PLAYER => {
            let status = if now.playing { "Playing" } else { "Paused" };
            put(&mut map, "PlaybackStatus", status.to_owned());
            put(&mut map, "Metadata", metadata(key, now));
            put(
                &mut map,
                "Position",
                micros(now.position_at(Instant::now())),
            );
            put(&mut map, "Rate", now.rate);
            put(&mut map, "MinimumRate", now.rate);
            put(&mut map, "MaximumRate", now.rate);
            put(&mut map, "Volume", 1.0);
            put(&mut map, "CanControl", true);
            put(&mut map, "CanPlay", true);
            put(&mut map, "CanPause", true);
            put(&mut map, "CanSeek", now.length > 0.0);
            put(&mut map, "CanGoNext", now.can_skip);
            put(&mut map, "CanGoPrevious", now.can_skip);
        }
        _ => {}
    }
    map
}

/// No picture (`mpris:artUrl`): Plasma's task manager shows one in place of
/// the window's own preview, which already is the video.
fn metadata(key: u64, now: &Recording) -> PropMap {
    let mut map = PropMap::new();
    put(&mut map, "mpris:trackid", track_id(key));
    put(&mut map, "xesam:title", now.title.clone());
    put(&mut map, "xesam:artist", vec![now.subtitle.clone()]);
    if now.length > 0.0 {
        put(&mut map, "mpris:length", micros(now.length));
    }
    map
}

fn put<T: RefArg + Append + 'static>(map: &mut PropMap, name: &str, value: T) {
    map.insert(name.to_owned(), Variant(Box::new(value)));
}

fn track_id(key: u64) -> Path<'static> {
    Path::from(format!("/dev/johnmerchant/Perch/recording/{key}"))
}

fn within(t: f64, now: &Recording) -> f64 {
    let end = if now.length > 0.0 { now.length } else { t };
    t.min(end).max(0.0)
}

/// MPRIS counts in microseconds.
fn micros(seconds: f64) -> i64 {
    i64::try_from(Duration::try_from_secs_f64(seconds).map_or(0, |d| d.as_micros())).unwrap_or(0)
}

#[allow(clippy::cast_precision_loss)]
fn seconds(micros: i64) -> f64 {
    micros as f64 / 1e6
}

#[cfg(test)]
mod tests {
    use super::*;

    fn clip() -> Recording {
        Recording {
            title: "Person detected".into(),
            subtitle: "Front Door · 14:05".into(),
            playing: true,
            rate: 1.0,
            length: 20.0,
            position: 5.0,
            at: Instant::now(),
            can_skip: false,
        }
    }

    fn later(r: &Recording, seconds: u64, position: f64) -> Recording {
        Recording {
            at: r.at + Duration::from_secs(seconds),
            position,
            ..r.clone()
        }
    }

    fn call(interface: &str, member: &str) -> Message {
        let mut m = Message::new_method_call("a.b", PATH, interface, member).unwrap();
        m.set_serial(1);
        m
    }

    fn members(signals: &[Message]) -> Vec<String> {
        signals
            .iter()
            .map(|s| s.member().unwrap().to_string())
            .collect()
    }

    #[test]
    fn playing_on_is_no_news() {
        let r = clip();
        assert!(r.leads_to(&later(&r, 3, 8.1)));
        assert!(!r.leads_to(&later(&r, 3, 15.0)));
        assert!(news(1, &r, 1, &later(&r, 3, 8.1)).is_empty());
        assert_eq!(members(&news(1, &r, 1, &later(&r, 3, 1.0))), ["Seeked"]);
        let fast = Recording {
            rate: 4.0,
            ..clip()
        };
        assert!(fast.leads_to(&later(&fast, 3, 17.0)));
    }

    #[test]
    fn changes_are_told() {
        let r = clip();
        let paused = Recording {
            playing: false,
            ..r.clone()
        };
        let signals = news(1, &r, 1, &paused);
        assert_eq!(members(&signals), ["PropertiesChanged"]);
        let (interface, changed) = signals[0].get2::<String, PropMap>();
        let changed = changed.unwrap();
        assert_eq!(interface.as_deref(), Some(PLAYER));
        assert_eq!(changed["PlaybackStatus"].0.as_str(), Some("Paused"));
        assert!(!changed.contains_key("Position"));
        // Another recording: everything is new.
        assert_eq!(
            members(&news(1, &r, 2, &r)),
            ["PropertiesChanged", "Seeked"]
        );
    }

    #[test]
    fn the_position_stays_inside() {
        let r = clip();
        let at = |s| r.position_at(r.at + Duration::from_secs(s));
        assert!((at(10) - 15.0).abs() < 1e-9);
        assert!((at(60) - 20.0).abs() < 1e-9);
        let paused = Recording {
            playing: false,
            ..r.clone()
        };
        assert!((paused.position_at(r.at + Duration::from_secs(60)) - 5.0).abs() < 1e-9);
    }

    #[test]
    fn describes_the_recording_without_a_picture() {
        let m = metadata(7, &clip());
        assert_eq!(m["xesam:title"].0.as_str(), Some("Person detected"));
        assert_eq!(m["mpris:length"].0.as_i64(), Some(20_000_000));
        assert!(!m.contains_key("mpris:artUrl"));
        let unknown = Recording {
            length: 0.0,
            ..clip()
        };
        assert!(!metadata(7, &unknown).contains_key("mpris:length"));
    }

    #[test]
    fn buttons_and_keys() {
        let r = clip();
        let asked = |member: &str, r: &Recording| answer(&call(PLAYER, member), 1, r).1;
        assert_eq!(asked("PlayPause", &r), Some(Ask::Pause));
        assert_eq!(asked("Play", &r), Some(Ask::Play));
        assert_eq!(asked("Stop", &r), Some(Ask::Pause));
        // Nowhere to go from a single clip.
        assert_eq!(asked("Next", &r), None);
        let history = Recording {
            can_skip: true,
            ..clip()
        };
        assert_eq!(asked("Next", &history), Some(Ask::Skip(1)));
        assert_eq!(asked("Previous", &history), Some(Ask::Skip(-1)));
        assert_eq!(answer(&call(ROOT, "Raise"), 1, &r).1, Some(Ask::Raise));
        assert_eq!(answer(&call(ROOT, "Quit"), 1, &r).1, None);
    }

    #[test]
    fn seeking() {
        let r = Recording {
            playing: false,
            ..clip()
        };
        let seek = |by: i64| answer(&call(PLAYER, "Seek").append1(by), 1, &r).1;
        assert_eq!(seek(5_000_000), Some(Ask::Seek(10.0)));
        assert_eq!(seek(-9_000_000), Some(Ask::Seek(0.0)));
        assert_eq!(seek(90_000_000), Some(Ask::Seek(20.0)));
        let to = |key: u64, t: i64| {
            answer(
                &call(PLAYER, "SetPosition").append2(track_id(key), t),
                1,
                &r,
            )
            .1
        };
        assert_eq!(to(1, 3_000_000), Some(Ask::Seek(3.0)));
        assert_eq!(to(2, 3_000_000), None);
        assert_eq!(to(1, 30_000_000), None);
    }

    #[test]
    fn properties_can_be_read_but_not_set() {
        let r = clip();
        let get = |i: &str, p: &str| answer(&call(PROPERTIES, "Get").append2(i, p), 1, &r).0;
        let identity = get(ROOT, "Identity").unwrap();
        assert_eq!(
            identity.get1::<Variant<String>>().map(|v| v.0).as_deref(),
            Some("Perch")
        );
        for refused in [
            get(ROOT, "Nonsense"),
            answer(&call(PROPERTIES, "Set"), 1, &r).0,
        ] {
            assert_eq!(refused.unwrap().msg_type(), dbus::MessageType::Error);
        }
    }
}
