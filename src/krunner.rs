use crate::bus::{self, Bus};
use crate::krunner_query::{self as query, Calendar, Known, Row, Search};
use crate::{client_object, frigate, period, session};
use cxx_qt_lib::{AspectRatioMode, QDate, QDateTime, QImage, QString, TransformationMode};
use dbus::arg::{PropMap, RefArg, Variant};
use dbus::Message;
use serde_json::Value;
use std::os::unix::net::UnixStream;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{mpsc, Arc, Mutex};
use std::time::{Duration, Instant};

const BUS_NAME: &str = "dev.johnmerchant.Perch.KRunner";
const INTERFACE: &str = "org.kde.krunner1";

const TYPING_PAUSE_BEFORE_SEARCH: Duration = Duration::from_millis(200);
const LEAST_TIME_BETWEEN_SEARCHES: Duration = Duration::from_millis(600);
const ANSWER_KRUNNER_WITHIN: Duration = Duration::from_secs(4);
const FRIGATE_REQUEST_TIMEOUT: Duration = Duration::from_secs(3);
const KEEP_LAST_SEARCH_FOR: Duration = Duration::from_secs(20);
const CHECK_RUNNING_SEARCH_EVERY: Duration = Duration::from_millis(20);
const PICTURE_LONGEST_SIDE_PIXELS: i32 = 96;

const CATEGORY_RELEVANCE_HIGH: i32 = 70;
const CATEGORY_RELEVANCE_LOW: i32 = 30;

pub struct Chosen {
    pub command: &'static str,
    pub argument: String,
    pub activation_token: String,
}

pub type OnChosen = Box<dyn Fn(Chosen) + Send>;

pub struct Runner {
    _closing_this_ends_the_thread: UnixStream,
}

impl Runner {
    pub fn start(known: Arc<Mutex<Known>>, on_chosen: OnChosen) -> std::io::Result<Self> {
        let (ours, theirs) = UnixStream::pair()?;
        std::thread::Builder::new()
            .name("krunner".into())
            .spawn(move || {
                if let Err(e) = serve(known, on_chosen, &theirs) {
                    log::warn!("no results in KRunner: {e}");
                }
            })?;
        Ok(Self {
            _closing_this_ends_the_thread: ours,
        })
    }
}

fn bus_name() -> String {
    bus_name_for(&std::env::var("PERCH_INSTANCE").unwrap_or_default())
}

fn bus_name_for(test_copy: &str) -> String {
    let test_copy: String = test_copy
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '_' })
        .collect();
    if test_copy.is_empty() {
        BUS_NAME.to_owned()
    } else {
        format!("dev.johnmerchant.PerchTest.x{test_copy}.KRunner")
    }
}

fn serve(known: Arc<Mutex<Known>>, on_chosen: OnChosen, stop: &UnixStream) -> Result<(), String> {
    let bus = Bus::session().map_err(|e| e.to_string())?;
    bus.take_name(&bus_name()).map_err(|e| e.to_string())?;

    let mut server = Server {
        known,
        on_chosen,
        activation_token: String::new(),
        waiting: None,
        running: None,
        last_search: None,
        frigate_last_asked: None,
    };
    let mut trusted_sender = String::new();
    loop {
        while let Some(message) = bus.pop_message() {
            if message.msg_type() != dbus::MessageType::MethodCall {
                continue;
            }
            let sender = message.sender().map(|s| s.to_string()).unwrap_or_default();
            if sender != trusted_sender {
                let from_another_user = bus.user_of(&sender) != Some(crate::instance::uid());
                if from_another_user {
                    let refused = message.error(
                        &"org.freedesktop.DBus.Error.AccessDenied".into(),
                        c"Not this user's",
                    );
                    let _ = bus.send(refused);
                    continue;
                }
                trusted_sender = sender;
            }
            for reply in server.handle(message, Instant::now()) {
                let _ = bus.send(reply);
            }
        }
        let now = Instant::now();
        for reply in server.tick(now) {
            let _ = bus.send(reply);
        }
        bus.flush();
        if !bus::wait(stop, &[&bus], server.time_until_next_tick(now)) {
            return Ok(());
        }
        if bus.read_write(Some(Duration::ZERO)).is_err() {
            return Err("the session bus went away".to_owned());
        }
    }
}

#[derive(Clone)]
struct Found {
    row: Row,
    picture: Option<Picture>,
}

#[derive(Clone)]
struct Picture {
    width: i32,
    height: i32,
    rgb_without_padding: Vec<u8>,
}

struct Waiting {
    call: Message,
    cameras: Vec<Row>,
    search: Search,
    ask_frigate_after: Instant,
    answer_krunner_by: Instant,
}

struct Running {
    key: String,
    done: mpsc::Receiver<Vec<Found>>,
    cancel: Arc<AtomicBool>,
}

struct Server {
    known: Arc<Mutex<Known>>,
    on_chosen: OnChosen,
    activation_token: String,
    waiting: Option<Waiting>,
    running: Option<Running>,
    last_search: Option<(String, Vec<Found>, Instant)>,
    frigate_last_asked: Option<Instant>,
}

impl Server {
    fn handle(&mut self, call: Message, now: Instant) -> Vec<Message> {
        let member = call.member().map(|m| m.to_string()).unwrap_or_default();
        if call.interface().is_some_and(|i| &*i != INTERFACE) {
            return dbus::channel::default_reply(&call).into_iter().collect();
        }
        match member.as_str() {
            "Match" => {
                let mut replies = self.answer_waiting_without_objects();
                let text = call.get1::<String>().unwrap_or_default();
                let answer = {
                    let known = crate::sync::lock(&self.known);
                    parse_with_todays_calendar(&text, &known)
                };
                let cameras = query::camera_rows(&answer);
                match answer.search {
                    Some(search) => {
                        let next = self
                            .frigate_last_asked
                            .map_or(now, |t| t + LEAST_TIME_BETWEEN_SEARCHES);
                        self.waiting = Some(Waiting {
                            call,
                            cameras,
                            search,
                            ask_frigate_after: next.max(now + TYPING_PAUSE_BEFORE_SEARCH),
                            answer_krunner_by: now + ANSWER_KRUNNER_WITHIN,
                        });
                    }
                    None => replies.push(match_reply(&call, &cameras, &[])),
                }
                replies
            }
            "Actions" => vec![call
                .method_return()
                .append1(Vec::<(String, String, String)>::new())],
            "Config" => vec![call.method_return().append1(PropMap::new())],
            "SetActivationToken" => {
                self.activation_token = call.get1().unwrap_or_default();
                vec![call.method_return()]
            }
            "Run" => {
                let id = call.get1::<String>().unwrap_or_default();
                let activation_token = std::mem::take(&mut self.activation_token);
                if let Some((command, argument)) = query::command_and_argument(&id) {
                    (self.on_chosen)(Chosen {
                        command,
                        argument: argument.to_owned(),
                        activation_token,
                    });
                }
                vec![call.method_return()]
            }
            "Teardown" => {
                let mut replies = self.answer_waiting_without_objects();
                self.cancel();
                self.last_search = None;
                replies.push(call.method_return());
                replies
            }
            _ => dbus::channel::default_reply(&call).into_iter().collect(),
        }
    }

    fn answer_waiting(&mut self, found: &[Found]) -> Vec<Message> {
        self.waiting
            .take()
            .map(|w| match_reply(&w.call, &w.cameras, found))
            .into_iter()
            .collect()
    }

    fn answer_waiting_without_objects(&mut self) -> Vec<Message> {
        self.answer_waiting(&[])
    }

    fn cancel(&mut self) {
        if let Some(running) = &self.running {
            running.cancel.store(true, Ordering::Relaxed);
        }
    }

    fn tick(&mut self, now: Instant) -> Vec<Message> {
        if let Some(running) = &self.running {
            match running.done.try_recv() {
                Ok(found) => {
                    self.last_search =
                        Some((running.key.clone(), found, now + KEEP_LAST_SEARCH_FOR));
                    self.running = None;
                }
                Err(mpsc::TryRecvError::Disconnected) => self.running = None,
                Err(mpsc::TryRecvError::Empty) => {}
            }
        }
        if self
            .last_search
            .as_ref()
            .is_some_and(|(.., until)| now >= *until)
        {
            self.last_search = None;
        }
        let Some(waiting) = &self.waiting else {
            return Vec::new();
        };
        let Some(session) = session::current() else {
            return self.answer_waiting_without_objects();
        };
        let path = waiting.search.newest_first_path();
        let server_and_path = format!("{}{path}", session.base);
        if let Some((_, found, _)) = self
            .last_search
            .as_ref()
            .filter(|(k, ..)| *k == server_and_path)
        {
            let found = found.clone();
            return self.answer_waiting(&found);
        }
        if now >= waiting.answer_krunner_by {
            self.cancel();
            return self.answer_waiting_without_objects();
        }
        match &self.running {
            Some(running) if running.key != server_and_path => self.cancel(),
            None if now >= waiting.ask_frigate_after => {
                self.frigate_last_asked = Some(now);
                self.running = Some(search_on_own_thread(
                    session,
                    path,
                    server_and_path,
                    crate::sync::lock(&self.known).clone(),
                ));
            }
            _ => {}
        }
        Vec::new()
    }

    fn time_until_next_tick(&self, now: Instant) -> Option<Duration> {
        if self.running.is_some() {
            return Some(CHECK_RUNNING_SEARCH_EVERY);
        }
        let waiting = self.waiting.as_ref().map(|w| w.ask_frigate_after);
        let kept = self.last_search.as_ref().map(|(.., until)| *until);
        let round_up_to_libdbus_millisecond = Duration::from_millis(1);
        waiting
            .into_iter()
            .chain(kept)
            .min()
            .map(|t| t.saturating_duration_since(now) + round_up_to_libdbus_millisecond)
    }
}

fn parse_with_todays_calendar(text: &str, known: &Known) -> query::Answer {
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
            now_unix_seconds: frigate::secs_f64(QDateTime::current_secs_since_epoch()),
            today_since_1970: epoch.days_to(today),
            local_midnight_unix_seconds: &midnight,
        },
    )
}

fn day_and_time_in_users_formats(known: &Known, ts: f64) -> String {
    let now = QDateTime::current_date_time();
    let then = now.add_secs(frigate::whole_secs(ts) - QDateTime::current_secs_since_epoch());
    let day = match then.date().days_to(now.date()) {
        0 => "Today".to_owned(),
        1 => "Yesterday".to_owned(),
        _ => then
            .date()
            .format(&QString::from(known.qt_date_format.as_str()))
            .to_string(),
    };
    let time = then
        .time()
        .format(&QString::from(known.qt_time_format.as_str()));
    format!("{day} {time}")
}

fn search_on_own_thread(
    session: Arc<session::Session>,
    path: String,
    key: String,
    known: Known,
) -> Running {
    let (tx, done) = mpsc::channel();
    let cancel = Arc::new(AtomicBool::new(false));
    let cancelled = cancel.clone();
    std::thread::spawn(move || {
        let events: Value = get(&session, &path)
            .and_then(|body| serde_json::from_slice(&body).ok())
            .unwrap_or_default();
        let mut found = Vec::new();
        for row in query::event_rows(&known, &events, &|ts| {
            day_and_time_in_users_formats(&known, ts)
        }) {
            if cancelled.load(Ordering::Relaxed) {
                return;
            }
            let picture = query::command_and_argument(&row.id)
                .and_then(|(_, id)| get(&session, &format!("/api/events/{id}/thumbnail.webp")))
                .and_then(|image| small_picture(&image));
            found.push(Found { row, picture });
        }
        let _ = tx.send(found);
    });
    Running { key, done, cancel }
}

fn get(session: &session::Session, path: &str) -> Option<Vec<u8>> {
    let mut answer = session
        .send_waiting("GET", path, None, &[], Some(FRIGATE_REQUEST_TIMEOUT))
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

fn small_picture(image: &[u8]) -> Option<Picture> {
    let image = QImage::from_data(image, None)?.scaled(
        PICTURE_LONGEST_SIDE_PIXELS,
        PICTURE_LONGEST_SIDE_PIXELS,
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
    (!rgb.is_empty()).then_some(Picture {
        width,
        height,
        rgb_without_padding: rgb,
    })
}

fn match_reply(call: &Message, cameras: &[Row], found: &[Found]) -> Message {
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
                    p.rgb_without_padding.clone(),
                )),
            );
        }
        (
            row.id.clone(),
            row.text.clone(),
            row.icon.to_owned(),
            if row.exactly_what_was_typed {
                CATEGORY_RELEVANCE_HIGH
            } else {
                CATEGORY_RELEVANCE_LOW
            },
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

#[cfg(test)]
mod tests {
    use super::*;

    fn match_call(text: &str, serial: u32) -> Message {
        let mut call = Message::new_method_call("a.b", "/krunner", INTERFACE, "Match")
            .unwrap()
            .append1(text);
        call.set_serial(serial);
        call
    }

    #[test]
    fn krunner_looks_only_for_a_running_perch() {
        let runner_file =
            include_str!("../data/krunner/dbusplugins/dev.johnmerchant.Perch.desktop");
        let service = format!("X-Plasma-DBusRunner-Service={}*", bus_name_for(""));
        assert!(runner_file.lines().any(|line| line == service));
    }

    #[test]
    fn the_users_krunner_does_not_ask_a_test_copy() {
        let name = bus_name_for("a-1");
        assert_eq!(name, "dev.johnmerchant.PerchTest.xa_1.KRunner");
        assert!(!name.starts_with(BUS_NAME));
    }

    #[test]
    fn typing_more_answers_the_query_before() {
        let known = Known {
            tracked_labels: vec!["person".to_owned()],
            ..Known::default()
        };
        let mut server = Server {
            known: Arc::new(Mutex::new(known)),
            on_chosen: Box::new(|_| {}),
            activation_token: String::new(),
            waiting: None,
            running: None,
            last_search: None,
            frigate_last_asked: None,
        };
        let now = Instant::now();
        assert!(server.handle(match_call("person", 1), now).is_empty());
        let replies = server.handle(match_call("person today", 2), now);
        let answered: Vec<_> = replies.iter().map(Message::get_reply_serial).collect();
        assert_eq!(answered, [Some(1)]);
    }

    #[test]
    fn a_match_reply_has_krunners_signature() {
        let reply = match_reply(&match_call("x", 1), &[], &[]);
        assert_eq!(&*reply.iter_init().signature(), "a(sssida{sv})");
    }
}
