//! Perch's results in KRunner and the application launcher, over KRunner's
//! D-Bus interface for runners (`org.kde.krunner1`). KRunner finds Perch
//! through `data/krunner/dbusplugins`, which asks for bus names that begin
//! with [`BUS_NAME`]: only a running Perch has one, so typing in KRunner
//! never starts Perch.
//!
//! One thread, asleep on the bus until KRunner calls, and only while the
//! setting is on. Cameras are matched against what Perch already knows. A
//! search of tracked objects (see `krunner_query`) waits for a pause in the
//! typing, runs one at a time, is dropped when more is typed, and gives up
//! after a few seconds.

use crate::krunner_query::{self as query, Calendar, Known, Row, Search};
use crate::{client_object, frigate, period, session};
use cxx_qt_lib::{AspectRatioMode, QDate, QDateTime, QImage, QString, TransformationMode};
use dbus::arg::{PropMap, RefArg, Variant};
use dbus::channel::{BusType, Channel};
use dbus::Message;
use serde_json::Value;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{mpsc, Arc, Mutex};
use std::time::{Duration, Instant};

/// The bus name, under the app's own so a Flatpak may have it. The runner
/// file names it with a `*`.
const BUS_NAME: &str = "dev.johnmerchant.Perch.KRunner";
const PATH: &str = "/krunner";
const INTERFACE: &str = "org.kde.krunner1";
/// Wakes the thread to see that it should stop.
const WAKE: &str = "Wake";

/// A pause in the typing before Frigate is asked.
const PAUSE: Duration = Duration::from_millis(200);
/// The least time from one search to the next.
const BETWEEN: Duration = Duration::from_millis(600);
/// KRunner has its answer by now, with or without tracked objects.
const GIVE_UP: Duration = Duration::from_secs(4);
/// How long Frigate has to answer each request.
const FRIGATE: Duration = Duration::from_secs(3);
/// How long the last search is kept, for typing back to it.
const KEEP: Duration = Duration::from_secs(20);
/// While a search runs, how often to see whether it is done.
const LOOK: Duration = Duration::from_millis(20);
/// The longest side of a result's picture, in pixels.
const PICTURE: i32 = 96;

/// KRunner's `QueryMatch::CategoryRelevance`: High and Low.
const HIGH: i32 = 70;
const LOW: i32 = 30;

/// Asked to do something: a command of the app's, its argument, and the
/// token that lets a window come forward.
pub type Chosen = Box<dyn Fn(&'static str, String, String) + Send>;

/// The runner, while this exists.
pub struct Runner {
    stop: Arc<AtomicBool>,
}

impl Runner {
    pub fn start(known: Arc<Mutex<Known>>, chosen: Chosen) -> std::io::Result<Self> {
        let stop = Arc::new(AtomicBool::new(false));
        let stopping = stop.clone();
        std::thread::Builder::new()
            .name("krunner".into())
            .spawn(move || {
                if let Err(e) = serve(known, chosen, &stopping) {
                    log::warn!("no results in KRunner: {e}");
                }
            })?;
        Ok(Self { stop })
    }
}

impl Drop for Runner {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        std::thread::spawn(|| {
            let name = bus_name();
            if let (Ok(bus), Ok(wake)) = (
                Channel::get_private(BusType::Session),
                Message::new_method_call(name, PATH, INTERFACE, WAKE),
            ) {
                let _ = bus.send(wake);
                bus.flush();
            }
        });
    }
}

/// A test copy (`PERCH_INSTANCE`) has a name the installed runner file
/// doesn't match, so the user's KRunner doesn't ask it.
fn bus_name() -> String {
    let instance: String = std::env::var("PERCH_INSTANCE")
        .unwrap_or_default()
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '_' })
        .collect();
    if instance.is_empty() {
        BUS_NAME.to_owned()
    } else {
        format!("dev.johnmerchant.PerchTest.x{instance}.KRunner")
    }
}

fn serve(known: Arc<Mutex<Known>>, chosen: Chosen, stop: &AtomicBool) -> Result<(), String> {
    let bus = Channel::get_private(BusType::Session).map_err(|e| e.to_string())?;
    let ask = |method: &str| {
        Message::new_method_call(
            "org.freedesktop.DBus",
            "/org/freedesktop/DBus",
            "org.freedesktop.DBus",
            method,
        )
    };
    // No flags: when another copy has the name, wait in line for it.
    bus.send_with_reply_and_block(
        ask("RequestName")?.append2(bus_name(), 0u32),
        Duration::from_secs(5),
    )
    .map_err(|e| e.to_string())?;

    let mut server = Server {
        known,
        chosen,
        token: String::new(),
        waiting: None,
        running: None,
        kept: None,
        searched: None,
    };
    // KRunner's connection, once it is known to be this user's.
    let mut trusted = String::new();
    loop {
        while let Some(message) = bus.pop_message() {
            if stop.load(Ordering::Relaxed) {
                return Ok(());
            }
            if message.msg_type() != dbus::MessageType::MethodCall {
                continue;
            }
            // The session bus is the user's own, but a bus can be set up to
            // let others in.
            let sender = message.sender().map(|s| s.to_string()).unwrap_or_default();
            if sender != trusted {
                let uid = ask("GetConnectionUnixUser")
                    .map(|m| m.append1(sender.as_str()))
                    .ok()
                    .and_then(|m| {
                        bus.send_with_reply_and_block(m, Duration::from_secs(1))
                            .ok()
                    })
                    .and_then(|r| r.get1::<u32>());
                if uid != Some(crate::instance::uid()) {
                    let refused = message.error(
                        &"org.freedesktop.DBus.Error.AccessDenied".into(),
                        c"Not this user's",
                    );
                    let _ = bus.send(refused);
                    continue;
                }
                trusted = sender;
            }
            for reply in server.handle(message, Instant::now()) {
                let _ = bus.send(reply);
            }
        }
        if stop.load(Ordering::Relaxed) {
            return Ok(());
        }
        let now = Instant::now();
        for reply in server.tick(now) {
            let _ = bus.send(reply);
        }
        if bus.read_write(server.sleep(now)).is_err() {
            return Err("the session bus went away".to_owned());
        }
    }
}

/// A tracked object found, with its picture.
#[derive(Clone)]
struct Found {
    row: Row,
    picture: Option<Picture>,
}

#[derive(Clone)]
struct Picture {
    width: i32,
    height: i32,
    /// Red, green and blue bytes, without padding.
    rgb: Vec<u8>,
}

/// A query KRunner waits on while Frigate is asked.
struct Waiting {
    call: Message,
    cameras: Vec<Row>,
    search: Search,
    /// When Frigate may be asked, and when KRunner is answered regardless.
    due: Instant,
    give_up: Instant,
}

/// A search on its own thread.
struct Running {
    key: String,
    done: mpsc::Receiver<Vec<Found>>,
    cancel: Arc<AtomicBool>,
}

struct Server {
    known: Arc<Mutex<Known>>,
    chosen: Chosen,
    token: String,
    waiting: Option<Waiting>,
    running: Option<Running>,
    /// The last search and what it found.
    kept: Option<(String, Vec<Found>, Instant)>,
    /// When Frigate was last asked.
    searched: Option<Instant>,
}

impl Server {
    /// Answer a call: the replies to send now, to it or to an earlier one.
    fn handle(&mut self, call: Message, now: Instant) -> Vec<Message> {
        let member = call.member().map(|m| m.to_string()).unwrap_or_default();
        if call.interface().is_some_and(|i| &*i != INTERFACE) {
            return dbus::channel::default_reply(&call).into_iter().collect();
        }
        match member.as_str() {
            "Match" => {
                // More was typed: the query before is no longer wanted.
                let mut replies = self.answer_waiting(&[]);
                let text = call.get1::<String>().unwrap_or_default();
                let answer = {
                    let known = crate::sync::lock(&self.known);
                    read(&text, &known)
                };
                let cameras = query::camera_rows(&answer);
                match answer.search {
                    Some(search) => {
                        let next = self.searched.map_or(now, |t| t + BETWEEN);
                        self.waiting = Some(Waiting {
                            call,
                            cameras,
                            search,
                            due: next.max(now + PAUSE),
                            give_up: now + GIVE_UP,
                        });
                    }
                    None => replies.push(matches(&call, &cameras, &[])),
                }
                replies
            }
            "Actions" => vec![call
                .method_return()
                .append1(Vec::<(String, String, String)>::new())],
            "Config" => vec![call.method_return().append1(PropMap::new())],
            "SetActivationToken" => {
                self.token = call.get1().unwrap_or_default();
                vec![call.method_return()]
            }
            "Run" => {
                let id = call.get1::<String>().unwrap_or_default();
                let token = std::mem::take(&mut self.token);
                if let Some((command, argument)) = query::chosen(&id) {
                    (self.chosen)(command, argument.to_owned(), token);
                }
                vec![call.method_return()]
            }
            // KRunner was closed.
            "Teardown" => {
                let mut replies = self.answer_waiting(&[]);
                self.cancel();
                self.kept = None;
                replies.push(call.method_return());
                replies
            }
            _ => dbus::channel::default_reply(&call).into_iter().collect(),
        }
    }

    /// Answer the query being waited on, if there is one, with `found`.
    fn answer_waiting(&mut self, found: &[Found]) -> Vec<Message> {
        self.waiting
            .take()
            .map(|w| matches(&w.call, &w.cameras, found))
            .into_iter()
            .collect()
    }

    fn cancel(&mut self) {
        if let Some(running) = &self.running {
            running.cancel.store(true, Ordering::Relaxed);
        }
    }

    /// Move the search along: take in what one found, start the next.
    fn tick(&mut self, now: Instant) -> Vec<Message> {
        if let Some(running) = &self.running {
            match running.done.try_recv() {
                Ok(found) => {
                    self.kept = Some((running.key.clone(), found, now + KEEP));
                    self.running = None;
                }
                // Cancelled.
                Err(mpsc::TryRecvError::Disconnected) => self.running = None,
                Err(mpsc::TryRecvError::Empty) => {}
            }
        }
        if self.kept.as_ref().is_some_and(|(.., until)| now >= *until) {
            self.kept = None;
        }
        let Some(waiting) = &self.waiting else {
            return Vec::new();
        };
        let Some(session) = session::current() else {
            return self.answer_waiting(&[]);
        };
        let path = waiting.search.path();
        // The address too: another server's results are not this one's.
        let key = format!("{}{path}", session.base);
        if let Some((_, found, _)) = self.kept.as_ref().filter(|(k, ..)| *k == key) {
            let found = found.clone();
            return self.answer_waiting(&found);
        }
        if now >= waiting.give_up {
            self.cancel();
            return self.answer_waiting(&[]);
        }
        match &self.running {
            Some(running) if running.key != key => self.cancel(),
            Some(_) => {}
            None if now >= waiting.due => {
                self.searched = Some(now);
                self.running = Some(search(
                    session,
                    path,
                    key,
                    crate::sync::lock(&self.known).clone(),
                ));
            }
            None => {}
        }
        Vec::new()
    }

    /// How long to sleep if nothing comes; None when only a call matters.
    fn sleep(&self, now: Instant) -> Option<Duration> {
        if self.running.is_some() {
            return Some(LOOK);
        }
        let waiting = self.waiting.as_ref().map(|w| w.due);
        let kept = self.kept.as_ref().map(|(.., until)| *until);
        waiting
            .into_iter()
            .chain(kept)
            .min()
            // Rounded up: libdbus counts whole milliseconds.
            .map(|t| t.saturating_duration_since(now) + Duration::from_millis(1))
    }
}

/// `query::parse` with today's calendar.
fn read(text: &str, known: &Known) -> query::Answer {
    let today = QDateTime::current_date_time().date();
    let epoch = QDate::new(1970, 1, 1);
    let midnight = |day: i64| {
        let date = epoch.add_days(day);
        period::local_secs(&format!(
            "{}T00:00:00",
            date.format(&QString::from("yyyy-MM-dd"))
        ))
    };
    query::parse(
        text,
        known,
        &Calendar {
            now: frigate::secs_f64(QDateTime::current_secs_since_epoch()),
            today: epoch.days_to(today),
            midnight: &midnight,
        },
    )
}

/// "Today 14:05", in the user's locale's formats.
fn when(known: &Known, ts: f64) -> String {
    let now = QDateTime::current_date_time();
    let then = now.add_secs(frigate::whole_secs(ts) - QDateTime::current_secs_since_epoch());
    let day = match then.date().days_to(now.date()) {
        0 => "Today".to_owned(),
        1 => "Yesterday".to_owned(),
        _ => then
            .date()
            .format(&QString::from(known.date_format.as_str()))
            .to_string(),
    };
    let time = then
        .time()
        .format(&QString::from(known.time_format.as_str()));
    format!("{day} {time}")
}

/// Ask Frigate, on a thread of its own.
fn search(session: Arc<session::Session>, path: String, key: String, known: Known) -> Running {
    let (tx, done) = mpsc::channel();
    let cancel = Arc::new(AtomicBool::new(false));
    let cancelled = cancel.clone();
    std::thread::spawn(move || {
        let events: Value = get(&session, &path)
            .and_then(|body| serde_json::from_slice(&body).ok())
            .unwrap_or_default();
        let mut found = Vec::new();
        for row in query::event_rows(&known, &events, &|ts| when(&known, ts)) {
            if cancelled.load(Ordering::Relaxed) {
                return;
            }
            let picture = query::chosen(&row.id)
                .and_then(|(_, id)| get(&session, &format!("/api/events/{id}/thumbnail.webp")))
                .and_then(|image| picture(&image));
            found.push(Found { row, picture });
        }
        let _ = tx.send(found);
    });
    Running { key, done, cancel }
}

fn get(session: &session::Session, path: &str) -> Option<Vec<u8>> {
    let mut answer = session
        .send_waiting("GET", path, None, &[], Some(FRIGATE))
        .inspect_err(|e| log::debug!("KRunner search: {e}"))
        .ok()?;
    if !client_object::success(i32::from(answer.status().as_u16())) {
        return None;
    }
    answer
        .body_mut()
        .with_config()
        .limit(2 * 1024 * 1024)
        .read_to_vec()
        .ok()
}

/// A thumbnail as KRunner takes pictures: small, and as plain pixels.
fn picture(image: &[u8]) -> Option<Picture> {
    let image = QImage::from_data(image, None)?.scaled(
        PICTURE,
        PICTURE,
        AspectRatioMode::KeepAspectRatio,
        TransformationMode::SmoothTransformation,
    );
    let (width, height) = (image.width(), image.height());
    let rgb = (0..height)
        .flat_map(|y| (0..width).map(move |x| (x, y)))
        .flat_map(|(x, y)| {
            let c = image.pixel_color(x, y);
            [c.red(), c.green(), c.blue()].map(|v| u8::try_from(v).unwrap_or(0))
        })
        .collect::<Vec<u8>>();
    (!rgb.is_empty()).then_some(Picture { width, height, rgb })
}

/// The reply to a Match: `a(sssida{sv})`, a line each.
fn matches(call: &Message, cameras: &[Row], found: &[Found]) -> Message {
    let line = |row: &Row, picture: Option<&Picture>| {
        let mut extra = PropMap::new();
        let mut put = |key: &str, value: Box<dyn RefArg>| {
            extra.insert(key.to_owned(), Variant(value));
        };
        put("category", Box::new("Perch".to_owned()));
        put("subtext", Box::new(row.subtext.clone()));
        if let Some(p) = picture {
            put(
                "icon-data",
                Box::new((
                    p.width,
                    p.height,
                    p.width * 3,
                    false,
                    8i32,
                    3i32,
                    p.rgb.clone(),
                )),
            );
        }
        (
            row.id.clone(),
            row.text.clone(),
            row.icon.to_owned(),
            if row.whole { HIGH } else { LOW },
            row.relevance,
            extra,
        )
    };
    let lines: Vec<_> = cameras
        .iter()
        .map(|row| line(row, None))
        .chain(found.iter().map(|f| line(&f.row, f.picture.as_ref())))
        .collect();
    call.method_return().append1(lines)
}
