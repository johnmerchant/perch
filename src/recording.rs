use crate::bus::{self, Bus, PROPERTIES};
use dbus::arg::{Append, PropMap, RefArg, Variant};
use dbus::strings::Path;
use dbus::Message;
use std::io::Write;
use std::os::unix::net::UnixStream;
use std::sync::Mutex;
use std::time::{Duration, Instant};

const MPRIS_PREFIX: &str = "org.mpris.MediaPlayer2.";
const PATH: &str = "/org/mpris/MediaPlayer2";
const ROOT: &str = "org.mpris.MediaPlayer2";
const PLAYER: &str = "org.mpris.MediaPlayer2.Player";
const LEAST_JUMP_THAT_IS_A_SEEK_SECONDS: f64 = 2.0;

#[derive(Clone, Debug, PartialEq)]
pub struct Recording {
    pub title: String,
    pub subtitle: String,
    pub playing: bool,
    pub rate: f64,
    pub length_seconds: f64,
    pub position_seconds: f64,
    pub position_taken_at: Instant,
    pub can_skip: bool,
}

impl Recording {
    fn position_at(&self, now: Instant) -> f64 {
        let on = if self.playing {
            now.saturating_duration_since(self.position_taken_at)
                .as_secs_f64()
                * self.rate
        } else {
            0.0
        };
        let end = if self.length_seconds > 0.0 {
            self.length_seconds
        } else {
            f64::INFINITY
        };
        (self.position_seconds + on).clamp(0.0, end.max(self.position_seconds))
    }

    fn plays_on_to(&self, next: &Self) -> bool {
        self.same_but_position(next) && !self.jumps_to(next)
    }

    fn same_but_position(&self, next: &Self) -> bool {
        let moved = Self {
            position_seconds: self.position_seconds,
            position_taken_at: self.position_taken_at,
            ..next.clone()
        };
        *self == moved
    }

    fn jumps_to(&self, next: &Self) -> bool {
        (self.position_at(next.position_taken_at) - next.position_seconds).abs()
            > LEAST_JUMP_THAT_IS_A_SEEK_SECONDS
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Ask {
    Play,
    Pause,
    Skip(i32),
    SeekToSeconds(f64),
    Raise,
}

pub const TO_NEXT: i32 = 1;
pub const TO_PREVIOUS: i32 = -1;

struct Open {
    key: u64,
    recording: Recording,
    ask: Box<dyn Fn(Ask) + Send>,
}

struct Recordings {
    open: Vec<Open>,
    next: u64,
    waker_ending_thread_when_closed: Option<UnixStream>,
}

static RECORDINGS: Mutex<Recordings> = Mutex::new(Recordings {
    open: Vec::new(),
    next: 1,
    waker_ending_thread_when_closed: None,
});

pub fn open(recording: Recording, ask: Box<dyn Fn(Ask) + Send>) -> u64 {
    let mut all = crate::sync::lock(&RECORDINGS);
    let key = all.next;
    all.next += 1;
    all.open.push(Open {
        key,
        recording,
        ask,
    });
    if all.waker_ending_thread_when_closed.is_some() {
        all.wake();
    } else {
        match start() {
            Ok(wake) => all.waker_ending_thread_when_closed = Some(wake),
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
    let quiet = open.recording.plays_on_to(&recording);
    open.recording = recording;
    if !quiet {
        all.wake();
    }
}

pub fn close(key: u64) {
    let mut all = crate::sync::lock(&RECORDINGS);
    all.open.retain(|o| o.key != key);
    if all.open.is_empty() {
        all.waker_ending_thread_when_closed = None;
    } else {
        all.wake();
    }
}

impl Recordings {
    fn wake(&self) {
        if let Some(mut wake) = self.waker_ending_thread_when_closed.as_ref() {
            let _when_full_it_already_wakes = wake.write(&[1]);
        }
    }
}

fn opened_last() -> Option<(u64, Recording)> {
    let all = crate::sync::lock(&RECORDINGS);
    all.open.last().map(|o| (o.key, o.recording.clone()))
}

fn ask(key: u64, what: Ask) {
    let all = crate::sync::lock(&RECORDINGS);
    if let Some(open) = all.open.iter().find(|o| o.key == key) {
        (open.ask)(what);
    }
}

pub fn bus_name() -> String {
    match std::env::var("SNAP_INSTANCE_NAME") {
        Ok(snap) if !snap.is_empty() => format!("{MPRIS_PREFIX}{snap}"),
        _ => format!("{MPRIS_PREFIX}{}", crate::taskbar::desktop_id()),
    }
}

fn start() -> std::io::Result<UnixStream> {
    let (ours, theirs) = UnixStream::pair()?;
    ours.set_nonblocking(true)?;
    theirs.set_nonblocking(true)?;
    std::thread::Builder::new()
        .name("recording".into())
        .spawn(move || {
            if let Err(e) = serve_until_closed(&theirs) {
                log::warn!("no playback controls for other programs: {e}");
            }
        })?;
    Ok(ours)
}

fn serve_until_closed(wake: &UnixStream) -> Result<(), String> {
    let bus = Bus::session().map_err(|e| e.to_string())?;
    let name_or_place_in_line = bus.take_name(&bus_name());
    name_or_place_in_line.map_err(|e| e.to_string())?;

    let Some((mut key, mut told)) = opened_last() else {
        return Ok(());
    };
    loop {
        while let Some(call) = bus.pop_message() {
            if call.msg_type() != dbus::MessageType::MethodCall {
                continue;
            }
            let Some((key, now)) = opened_last() else {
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
        let Some((new_key, now)) = opened_last() else {
            return Ok(());
        };
        for signal in signals_for_change(key, &told, new_key, &now) {
            let _ = bus.send(signal);
        }
        (key, told) = (new_key, now);
        bus.flush();
        if !bus.is_connected() {
            return Err("the session bus went away".to_owned());
        }
        if !bus::wait(wake, &[&bus], None) {
            return Ok(());
        }
        let _ = bus.read_write(Some(Duration::ZERO));
    }
}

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
        (ROOT, "Quit") => (done(), None),
        (PLAYER, "Play") => (done(), Some(Ask::Play)),
        (PLAYER, "Pause" | "Stop") => (done(), Some(Ask::Pause)),
        (PLAYER, "PlayPause") => {
            let what = if now.playing { Ask::Pause } else { Ask::Play };
            (done(), Some(what))
        }
        (PLAYER, "Next") => (done(), now.can_skip.then_some(Ask::Skip(TO_NEXT))),
        (PLAYER, "Previous") => (done(), now.can_skip.then_some(Ask::Skip(TO_PREVIOUS))),
        (PLAYER, "Seek") => {
            let to = call
                .get1::<i64>()
                .map(|by| now.position_at(Instant::now()) + seconds(by));
            (done(), to.map(|t| Ask::SeekToSeconds(within(t, now))))
        }
        (PLAYER, "SetPosition") => {
            let (track, to) = call.get2::<Path, i64>();
            let is_open = track == Some(track_id(key));
            let to = to
                .map(seconds)
                .filter(|t| is_open && within(*t, now).total_cmp(t).is_eq());
            (done(), to.map(Ask::SeekToSeconds))
        }
        _ => (dbus::channel::default_reply(call), None),
    }
}

fn signals_for_change(
    old_key: u64,
    old: &Recording,
    new_key: u64,
    new: &Recording,
) -> Vec<Message> {
    let mut signals = Vec::new();
    let same = old_key == new_key;
    if !same || !old.same_but_position(new) {
        let mut changed = properties(PLAYER, new_key, new);
        changed.remove("Position");
        if let Ok(signal) = Message::new_signal(PATH, PROPERTIES, "PropertiesChanged") {
            signals.push(signal.append3(PLAYER, changed, Vec::<String>::new()));
        }
    }
    if !same || old.jumps_to(new) {
        if let Ok(signal) = Message::new_signal(PATH, PLAYER, "Seeked") {
            signals.push(signal.append1(micros(new.position_seconds)));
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
            put(&mut map, "CanSeek", now.length_seconds > 0.0);
            put(&mut map, "CanGoNext", now.can_skip);
            put(&mut map, "CanGoPrevious", now.can_skip);
        }
        _ => {}
    }
    map
}

fn metadata(key: u64, now: &Recording) -> PropMap {
    let mut map = PropMap::new();
    put(&mut map, "mpris:trackid", track_id(key));
    put(&mut map, "xesam:title", now.title.clone());
    put(&mut map, "xesam:artist", vec![now.subtitle.clone()]);
    if now.length_seconds > 0.0 {
        put(&mut map, "mpris:length", micros(now.length_seconds));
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
    let end = if now.length_seconds > 0.0 {
        now.length_seconds
    } else {
        t
    };
    t.min(end).max(0.0)
}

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
            length_seconds: 20.0,
            position_seconds: 5.0,
            position_taken_at: Instant::now(),
            can_skip: false,
        }
    }

    fn later(r: &Recording, seconds: u64, position: f64) -> Recording {
        Recording {
            position_taken_at: r.position_taken_at + Duration::from_secs(seconds),
            position_seconds: position,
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
        assert!(r.plays_on_to(&later(&r, 3, 8.1)));
        assert!(!r.plays_on_to(&later(&r, 3, 15.0)));
        assert!(signals_for_change(1, &r, 1, &later(&r, 3, 8.1)).is_empty());
        assert_eq!(
            members(&signals_for_change(1, &r, 1, &later(&r, 3, 1.0))),
            ["Seeked"]
        );
        let fast = Recording {
            rate: 4.0,
            ..clip()
        };
        assert!(fast.plays_on_to(&later(&fast, 3, 17.0)));
    }

    #[test]
    fn changes_are_told_without_the_position() {
        let r = clip();
        let paused = Recording {
            playing: false,
            ..r.clone()
        };
        let signals = signals_for_change(1, &r, 1, &paused);
        assert_eq!(members(&signals), ["PropertiesChanged"]);
        let (interface, changed) = signals[0].get2::<String, PropMap>();
        let changed = changed.unwrap();
        assert_eq!(interface.as_deref(), Some(PLAYER));
        assert_eq!(changed["PlaybackStatus"].0.as_str(), Some("Paused"));
        assert!(!changed.contains_key("Position"));
    }

    #[test]
    fn everything_about_another_recording_is_new() {
        let r = clip();
        assert_eq!(
            members(&signals_for_change(1, &r, 2, &r)),
            ["PropertiesChanged", "Seeked"]
        );
    }

    #[test]
    fn the_position_stays_inside() {
        let r = clip();
        let at = |s| r.position_at(r.position_taken_at + Duration::from_secs(s));
        assert!((at(10) - 15.0).abs() < 1e-9);
        assert!((at(60) - 20.0).abs() < 1e-9);
        let paused = Recording {
            playing: false,
            ..r.clone()
        };
        assert!(
            (paused.position_at(r.position_taken_at + Duration::from_secs(60)) - 5.0).abs() < 1e-9
        );
    }

    #[test]
    fn has_no_picture_so_plasma_previews_the_window() {
        let m = metadata(7, &clip());
        assert_eq!(m["xesam:title"].0.as_str(), Some("Person detected"));
        assert_eq!(m["mpris:length"].0.as_i64(), Some(20_000_000));
        assert!(!m.contains_key("mpris:artUrl"));
    }

    #[test]
    fn a_live_camera_has_no_length() {
        let live = Recording {
            length_seconds: 0.0,
            ..clip()
        };
        assert!(!metadata(7, &live).contains_key("mpris:length"));
    }

    #[test]
    fn buttons_and_keys() {
        let r = clip();
        let asked = |member: &str, r: &Recording| answer(&call(PLAYER, member), 1, r).1;
        assert_eq!(asked("PlayPause", &r), Some(Ask::Pause));
        assert_eq!(asked("Play", &r), Some(Ask::Play));
        let history = Recording {
            can_skip: true,
            ..clip()
        };
        assert_eq!(asked("Next", &history), Some(Ask::Skip(TO_NEXT)));
        assert_eq!(asked("Previous", &history), Some(Ask::Skip(TO_PREVIOUS)));
        assert_eq!(answer(&call(ROOT, "Raise"), 1, &r).1, Some(Ask::Raise));
    }

    #[test]
    fn stopping_only_pauses_so_it_can_play_again() {
        let asked = answer(&call(PLAYER, "Stop"), 1, &clip()).1;
        assert_eq!(asked, Some(Ask::Pause));
    }

    #[test]
    fn a_single_clip_has_nothing_to_skip_to() {
        assert_eq!(answer(&call(PLAYER, "Next"), 1, &clip()).1, None);
    }

    #[test]
    fn other_programs_cannot_quit_perch() {
        assert_eq!(answer(&call(ROOT, "Quit"), 1, &clip()).1, None);
        assert_eq!(properties(ROOT, 1, &clip())["CanQuit"].0.as_i64(), Some(0));
    }

    #[test]
    fn seeking() {
        let r = Recording {
            playing: false,
            ..clip()
        };
        let seek = |by: i64| answer(&call(PLAYER, "Seek").append1(by), 1, &r).1;
        assert_eq!(seek(5_000_000), Some(Ask::SeekToSeconds(10.0)));
        assert_eq!(seek(-9_000_000), Some(Ask::SeekToSeconds(0.0)));
        assert_eq!(seek(90_000_000), Some(Ask::SeekToSeconds(20.0)));
    }

    #[test]
    fn a_position_outside_or_of_a_closed_recording_is_ignored() {
        let r = clip();
        let to = |key: u64, t: i64| {
            answer(
                &call(PLAYER, "SetPosition").append2(track_id(key), t),
                1,
                &r,
            )
            .1
        };
        assert_eq!(to(1, 3_000_000), Some(Ask::SeekToSeconds(3.0)));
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
