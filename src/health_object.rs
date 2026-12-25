//! `FrigateHealth`: watches Frigate's server while Perch runs. It reads
//! `/api/stats` every 15 seconds (as often as Frigate refreshes them) and
//! `/api/recordings/storage` every few minutes, keeps a few hours of
//! history for the System page's charts, and tells whether Frigate is still
//! watching: `problems` now, and `notice` for notifications. The figures are
//! in `health`, the rules in `watch`, and what a picture shows in `view`;
//! this runs them and hands QML the results.

// cxx-qt's bridge needs `unsafe extern "C++"` and generates unsafe FFI glue,
// and it takes no attribute on the bridge module, so the crate's
// `unsafe_code = "deny"` is lifted for this file only. The generated code
// also boxes the Rust struct and compares the f64 properties for changes.
#![allow(
    unsafe_code,
    clippy::multiple_unsafe_ops_per_block,
    clippy::unnecessary_box_returns,
    clippy::float_cmp
)]

#[cxx_qt::bridge]
pub mod qobject {
    unsafe extern "C++" {
        include!("cxx-qt-lib/qstring.h");
        type QString = cxx_qt_lib::QString;
        include!("cxx-qt-lib/qvariant.h");
        type QVariant = cxx_qt_lib::QVariant;
        include!("cxx-qt-lib/qurl.h");
        type QUrl = cxx_qt_lib::QUrl;
        include!("cxx-qt-lib/qcolor.h");
        type QColor = cxx_qt_lib::QColor;
    }

    extern "RustQt" {
        #[qobject]
        #[qml_element]
        /// Frigate's `/api/config`, as JSON (`FrigateClient.configJson`):
        /// camera names, and which are turned off.
        #[qproperty(QString, config_json, READ, WRITE = set_config_json, NOTIFY, cxx_name = "configJson")]
        /// The event socket's camera state (`FrigateClient.cameraState`),
        /// for cameras turned off since.
        #[qproperty(QVariant, camera_state, READ, WRITE = set_camera_state, NOTIFY, cxx_name = "cameraState")]
        /// Stats Frigate pushed on the event socket (`FrigateClient.stats`):
        /// taken as they come when newer than the last read.
        #[qproperty(QVariant, pushed_stats, READ, WRITE = set_pushed_stats, NOTIFY, cxx_name = "pushedStats")]
        /// The health watch, and which of its checks are on: the server,
        /// the cameras' frames, black or covered cameras, moved ones.
        #[qproperty(bool, watching)]
        #[qproperty(bool, watch_server, cxx_name = "watchServer")]
        #[qproperty(bool, watch_frames, cxx_name = "watchFrames")]
        #[qproperty(bool, watch_covered, cxx_name = "watchCovered")]
        #[qproperty(bool, watch_moved, cxx_name = "watchMoved")]
        /// Cameras left out, comma-separated.
        #[qproperty(QString, watch_ignored, cxx_name = "watchIgnored")]
        /// How long a fault lasts before it is told.
        #[qproperty(i32, watch_minutes, cxx_name = "watchMinutes")]
        /// `FrigateClient`'s `connected`, `online` and `needsLogin`.
        #[qproperty(bool, connected)]
        #[qproperty(bool, online)]
        #[qproperty(bool, needs_login, cxx_name = "needsLogin")]
        /// Perch should be connected, and nobody is at its window to see
        /// that it is not.
        #[qproperty(bool, unattended)]
        /// Say when free space for recordings falls below this (GB); 0 for
        /// never.
        #[qproperty(i32, low_storage_gb, cxx_name = "lowStorageGb")]
        /// Notifications are paused: track, but say nothing.
        #[qproperty(bool, paused)]
        /// The latest `/api/stats`, as Frigate sent it.
        #[qproperty(QVariant, stats)]
        /// The overview: system load, detectors, GPUs, disks, cameras
        /// online (see `health::overview`), who is signed in, when Frigate
        /// last answered, enrichments and processes; -1 for figures Frigate
        /// lacks.
        #[qproperty(QVariant, overview)]
        /// Each camera's health (see `health::camera_rows`).
        #[qproperty(QVariant, cameras)]
        /// Recordings by camera, and totals (see `health::storage`).
        #[qproperty(QVariant, storage)]
        /// `/api/recordings/storage` answered (it is for admins only).
        #[qproperty(bool, storage_known, cxx_name = "storageKnown")]
        /// The charts' series: {cpu, mem, detector, gpu: [...], minutes,
        /// ticks}, and `health::Sample::each`'s by name.
        #[qproperty(QVariant, history)]
        /// What is wrong now: a list of {camera, title, text, icon, since,
        /// moved}, the server first.
        #[qproperty(QVariant, problems)]
        /// ... in a line, or "".
        #[qproperty(QString, problem_summary, cxx_name = "problemSummary")]
        /// The latest notice: "server", "cameras" or "storage" ...
        #[qproperty(QString, notice_kind, cxx_name = "noticeKind")]
        /// ... its words and icon, but for "storage" ...
        #[qproperty(QString, notice_title, cxx_name = "noticeTitle")]
        #[qproperty(QString, notice_text, cxx_name = "noticeText")]
        #[qproperty(QString, notice_icon, cxx_name = "noticeIcon")]
        /// ... the camera that may have moved, or "" ...
        #[qproperty(QString, notice_moved, cxx_name = "noticeMoved")]
        /// ... and for "storage", the free space (MiB).
        #[qproperty(f64, notice_free, cxx_name = "noticeFree")]
        type FrigateHealth = super::FrigateHealthRust;

        #[cxx_name = "setConfigJson"]
        fn set_config_json(self: Pin<&mut Self>, value: QString);

        #[cxx_name = "setCameraState"]
        fn set_camera_state(self: Pin<&mut Self>, value: QVariant);

        #[cxx_name = "setPushedStats"]
        fn set_pushed_stats(self: Pin<&mut Self>, value: QVariant);

        /// Read the stats and storage again now.
        #[qinvokable]
        fn refresh(self: Pin<&mut Self>);

        /// The view `camera` has now is right: it has not moved.
        #[qinvokable]
        #[cxx_name = "acceptView"]
        fn accept_view(self: Pin<&mut Self>, camera: &QString);

        /// A line chart of `values` (a series from `history`) for an
        /// `Image`, `width` by `height`, in `color`; from 0 to `max`, or to
        /// the values' own top when 0. Empty until there are two points.
        #[qinvokable]
        fn chart(
            &self,
            values: &QVariant,
            max: f64,
            width: f64,
            height: f64,
            color: &QColor,
        ) -> QUrl;

        /// The server's CPU and memory over `history`, for an `Image`: `cpu`,
        /// `mem` and `grid` are their colours. Empty until there are two
        /// points.
        #[qinvokable]
        #[cxx_name = "loadChart"]
        fn load_chart(
            &self,
            history: &QVariant,
            width: f64,
            height: f64,
            cpu: &QColor,
            mem: &QColor,
            grid: &QColor,
        ) -> QUrl;

        /// Something to tell the user: see `noticeKind`.
        #[qsignal]
        fn notice(self: Pin<&mut Self>);
    }

    impl cxx_qt::Threading for FrigateHealth {}
    impl cxx_qt::Initialize for FrigateHealth {}
}

use crate::health::{self, Cameras, History, Monitor};
use crate::pictures::{Album, Plan};
use crate::variant::{from_variant, to_variant};
use crate::view::{Look, Seen};
use crate::watch::{self, Checks, Watch};
use crate::{frigate, native, session, tray};
use core::pin::Pin;
use cxx_qt::{CxxQtType, Threading};
use cxx_qt_lib::{QColor, QString, QUrl, QVariant};
use serde_json::Value;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

/// How often to read the stats when Frigate does not say when it took
/// them: it refreshes them this often.
const STATS_EVERY: Duration = Duration::from_secs(15);
/// Read recordings by camera every this many stats.
const STORAGE_EVERY: u32 = 20;

#[derive(Default)]
pub struct FrigateHealthRust {
    config_json: QString,
    camera_state: QVariant,
    pushed_stats: QVariant,
    watching: bool,
    watch_server: bool,
    watch_frames: bool,
    watch_covered: bool,
    watch_moved: bool,
    watch_ignored: QString,
    watch_minutes: i32,
    connected: bool,
    online: bool,
    needs_login: bool,
    unattended: bool,
    low_storage_gb: i32,
    paused: bool,
    stats: QVariant,
    overview: QVariant,
    cameras: QVariant,
    storage: QVariant,
    storage_known: bool,
    history: QVariant,
    problems: QVariant,
    problem_summary: QString,
    notice_kind: QString,
    notice_title: QString,
    notice_text: QString,
    notice_icon: QString,
    notice_moved: QString,
    notice_free: f64,
    latest: Value,
    /// When it came (Unix seconds).
    latest_at: f64,
    /// Who is signed in, `/api/profile`: {username, role}.
    profile: Value,
    storage_answer: Value,
    known: Cameras,
    config: Value,
    series: History,
    monitor: Monitor,
    watch: Watch,
    /// The server watched: its address and user.
    server: String,
    shared: Arc<Shared>,
}

/// What the Qt thread asks of the reading thread.
#[derive(Default)]
struct Shared {
    /// Read now.
    wake: AtomicBool,
    /// Say every so often that there is no connection.
    watching: AtomicBool,
    plan: Mutex<Plan>,
}

/// The network changed since the last look (see `network_changed`).
static NETWORK_CHANGED: AtomicBool = AtomicBool::new(false);

/// This computer's network changed: give it a moment before finding fault.
pub fn network_changed() {
    NETWORK_CHANGED.store(true, Ordering::Relaxed);
}

fn now() -> f64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0.0, |d| d.as_secs_f64())
}

/// GET a path on the current session: the status (0 for no answer), and its
/// JSON, if it answered with some.
fn ask(path: &str) -> (i32, Option<Value>) {
    let (status, body) = crate::client_object::http("GET", path, None);
    let json = crate::client_object::success(status)
        .then(|| serde_json::from_str(&body).ok())
        .flatten();
    (status, json)
}

fn fetch(path: &str) -> Option<Value> {
    ask(path).1
}

/// What the reading thread hands the Qt thread.
enum Reading {
    /// A session with this server: if another, forget the last one's
    /// history.
    Session(String),
    /// How Frigate answered, and when it had made its stats.
    Answer(i32, Option<f64>),
    /// There is no session.
    Disconnected,
    /// What the cameras' pictures show.
    Pictures(Vec<(String, Seen)>),
    Profile(Value),
    History(Value),
    Stats(Value),
    Storage(Option<Value>),
}

impl cxx_qt::Initialize for qobject::FrigateHealth {
    fn initialize(mut self: Pin<&mut Self>) {
        self.as_mut().publish();
        self.as_mut().show_problems();
        let shared = self.rust().shared.clone();
        // Until the settings are read, at the first look.
        shared.watching.store(true, Ordering::Relaxed);
        let qt_thread = self.qt_thread();
        let spawned = std::thread::Builder::new()
            .name("frigate-health".into())
            .spawn(move || {
                let mut session_seen: Option<Arc<session::Session>> = None;
                let mut tick: u32 = 0;
                let mut album: Option<(String, Album)> = None;
                let mut idle: u32 = 0;
                loop {
                    let connected = session::current();
                    // Until connected, look again soon.
                    let mut every = if connected.is_some() {
                        STATS_EVERY
                    } else {
                        Duration::from_secs(1)
                    };
                    if let Some(s) = connected {
                        let mut readings = Vec::new();
                        let fresh = !session_seen.as_ref().is_some_and(|o| Arc::ptr_eq(o, &s));
                        if fresh {
                            readings.push(Reading::Session(server_of(&s)));
                            tick = 0;
                            // What Frigate kept (its last 20 minutes), for
                            // the charts. Admins only; fine without.
                            let keys = "service.last_updated,cpu_usages.cpu,cpu_usages.mem,\
                                        detectors.inference_speed,gpu_usages.gpu,npu_usages.npu,\
                                        embeddings,camera_fps";
                            if let Some(h) = fetch(&format!("/api/stats/history?keys={keys}")) {
                                readings.push(Reading::History(h));
                            }
                            if let Some(p) = fetch("/api/profile") {
                                readings.push(Reading::Profile(p));
                            }
                        }
                        let (answer, stats) = ask("/api/stats");
                        let taken = stats.as_ref().and_then(health::taken);
                        readings.push(Reading::Answer(answer, taken));
                        if let Some(stats) = stats {
                            // Next, just after Frigate's next snapshot.
                            every = health::next_read(health::taken(&stats), now());
                            readings.push(Reading::Stats(stats));
                        }
                        if tick.is_multiple_of(STORAGE_EVERY) {
                            readings.push(Reading::Storage(fetch("/api/recordings/storage")));
                        }
                        tick = tick.wrapping_add(1);
                        let seen = look_at_cameras(&shared, &mut album, &s);
                        if !seen.is_empty() {
                            readings.push(Reading::Pictures(seen));
                        }
                        session_seen = Some(s);
                        for r in readings {
                            if qt_thread.queue(move |this| this.take(r)).is_err() {
                                return; // the object is gone
                            }
                        }
                    } else {
                        session_seen = None;
                        album = None;
                        idle += 1;
                        if idle.is_multiple_of(15)
                            && shared.watching.load(Ordering::Relaxed)
                            && qt_thread
                                .queue(|this| this.take(Reading::Disconnected))
                                .is_err()
                        {
                            return;
                        }
                    }
                    // Sleep, waking early when asked to read now.
                    let mut waited = Duration::ZERO;
                    while waited < every && !shared.wake.swap(false, Ordering::Relaxed) {
                        std::thread::sleep(Duration::from_millis(250));
                        waited += Duration::from_millis(250);
                    }
                    if waited < every {
                        tick = 0; // a refresh reads storage too
                    }
                }
            });
        if let Err(e) = spawned {
            log::error!("no server health: could not start its thread: {e}");
        }
    }
}

fn hex(color: &QColor) -> String {
    format!(
        "#{:02x}{:02x}{:02x}",
        color.red().clamp(0, 255),
        color.green().clamp(0, 255),
        color.blue().clamp(0, 255)
    )
}

/// The server a session is with, whichever of its addresses is in use.
fn server_of(s: &session::Session) -> String {
    format!("{}@{}", s.user, s.key)
}

/// Look at the cameras' pictures, as far as a check wants them.
fn look_at_cameras(
    shared: &Shared,
    album: &mut Option<(String, Album)>,
    s: &session::Session,
) -> Vec<(String, Seen)> {
    let plan = {
        let mut plan = crate::sync::lock(&shared.plan);
        let now = plan.clone();
        plan.accepted.clear();
        now
    };
    if !plan.wanted {
        *album = None;
        return Vec::new();
    }
    let server = server_of(s);
    if album.as_ref().is_none_or(|(of, _)| *of != server) {
        *album = Some((server.clone(), Album::open(&server)));
    }
    let Some((_, album)) = album else {
        return Vec::new();
    };
    for camera in &plan.accepted {
        album.accept(camera);
    }
    album.look(&plan, s)
}

impl qobject::FrigateHealth {
    pub fn set_config_json(mut self: Pin<&mut Self>, value: QString) {
        if value == self.rust().config_json {
            return;
        }
        let config = serde_json::from_str(&value.to_string()).unwrap_or(Value::Null);
        self.as_mut().rust_mut().config_json = value;
        self.as_mut().rust_mut().config = config;
        self.as_mut().config_json_changed();
        self.cameras_changed_by_user();
    }

    pub fn set_camera_state(mut self: Pin<&mut Self>, value: QVariant) {
        self.as_mut().rust_mut().camera_state = value;
        self.as_mut().camera_state_changed();
        self.cameras_changed_by_user();
    }

    pub fn set_pushed_stats(mut self: Pin<&mut Self>, value: QVariant) {
        let stats = from_variant(&value);
        self.as_mut().rust_mut().pushed_stats = value;
        self.as_mut().pushed_stats_changed();
        if stats.as_object().is_some_and(|o| !o.is_empty()) {
            self.take(Reading::Stats(stats));
        }
    }

    fn cameras_changed_by_user(mut self: Pin<&mut Self>) {
        let state = from_variant(&self.rust().camera_state);
        let known = Cameras::new(&self.rust().config, &state);
        // The state changes with every motion and object count; only names
        // and cameras turned on or off matter here.
        if known == self.rust().known {
            return;
        }
        self.as_mut().rust_mut().known = known;
        self.publish();
    }

    pub fn refresh(self: Pin<&mut Self>) {
        self.rust().shared.wake.store(true, Ordering::Relaxed);
    }

    pub fn accept_view(mut self: Pin<&mut Self>, camera: &QString) {
        let camera = camera.to_string();
        self.as_mut().rust_mut().watch.accept(&camera);
        crate::sync::lock(&self.rust().shared.plan)
            .accepted
            .push(camera);
        self.show_problems();
    }

    pub fn chart(
        &self,
        values: &QVariant,
        max: f64,
        width: f64,
        height: f64,
        color: &QColor,
    ) -> QUrl {
        let color = hex(color);
        let series = health::series(&from_variant(values));
        QUrl::from(&QString::from(
            health::chart_url(&series, max, width, height, &color).as_str(),
        ))
    }

    pub fn load_chart(
        &self,
        _history: &QVariant,
        width: f64,
        height: f64,
        cpu: &QColor,
        mem: &QColor,
        grid: &QColor,
    ) -> QUrl {
        let colors = [hex(cpu), hex(mem), hex(grid)];
        let colors = [colors[0].as_str(), &colors[1], &colors[2]];
        QUrl::from(&QString::from(
            &self.rust().series.load_chart(width, height, colors),
        ))
    }

    fn take(mut self: Pin<&mut Self>, reading: Reading) {
        match reading {
            Reading::Session(server) => {
                // The same server at its other address: go on as before.
                if self.rust().server == server {
                    return;
                }
                let mut r = self.as_mut().rust_mut();
                r.series.clear();
                r.server = server;
                r.monitor.reset();
                r.watch.reset();
                r.latest = Value::Null;
                r.profile = Value::Null;
                r.storage_answer = Value::Null;
            }
            Reading::Profile(profile) => self.as_mut().rust_mut().profile = profile,
            Reading::History(list) => {
                for s in list.as_array().into_iter().flatten() {
                    if let Some(s) = health::sample(s) {
                        self.as_mut().rust_mut().series.push(s);
                    }
                }
            }
            Reading::Stats(stats) => {
                // The same snapshot again (read, then pushed): nothing new.
                if !health::is_newer(&stats, &self.rust().latest) {
                    return;
                }
                if let Some(s) = health::sample(&stats) {
                    self.as_mut().rust_mut().series.push(s);
                }
                self.as_mut().rust_mut().latest = stats;
                self.as_mut().rust_mut().latest_at = now();
                self.as_mut().check();
            }
            Reading::Answer(status, taken) => {
                self.watch_server_answer(status, taken);
                return;
            }
            Reading::Disconnected => {
                self.watch_disconnected();
                return;
            }
            Reading::Pictures(seen) => {
                let now = now();
                for (camera, seen) in seen {
                    log::debug!("{camera}'s picture: {seen:?}");
                    self.as_mut().rust_mut().watch.picture(now, &camera, seen);
                }
                self.tell();
                return;
            }
            Reading::Storage(answer) => {
                self.as_mut().set_storage_known(answer.is_some());
                self.as_mut().rust_mut().storage_answer = answer.unwrap_or(Value::Null);
            }
        }
        self.publish();
    }

    /// The checks as the settings have them now.
    fn checks(&self) -> Checks {
        let on = *self.watching();
        Checks {
            server: on && *self.watch_server(),
            frames: on && *self.watch_frames(),
            covered: on && *self.watch_covered(),
            moved: on && *self.watch_moved(),
            ignored: frigate::muted(&self.watch_ignored().to_string()),
            lasting: f64::from((*self.watch_minutes()).max(1)) * 60.0,
        }
    }

    /// Before every look: the settings, and what happened to this computer.
    fn begin_look(mut self: Pin<&mut Self>) -> f64 {
        let now = now();
        let checks = self.checks();
        self.rust()
            .shared
            .watching
            .store(checks.server, Ordering::Relaxed);
        let mut r = self.as_mut().rust_mut();
        r.watch.set_checks(checks);
        if NETWORK_CHANGED.swap(false, Ordering::Relaxed) {
            r.watch.settle();
        }
        r.watch.look(now);
        now
    }

    fn watch_server_answer(mut self: Pin<&mut Self>, status: i32, taken: Option<f64>) {
        let now = self.as_mut().begin_look();
        let online = *self.online();
        let offline = native::network_down() && status == 0;
        let mut r = self.as_mut().rust_mut();
        let stuck = r.watch.stuck(now, taken);
        let wrong = watch::judge(status, online, stuck);
        r.watch.server(now, wrong, offline);
        if wrong.is_some() {
            // No pictures of cameras nothing is known of.
            crate::sync::lock(&r.shared.plan).cameras.clear();
        }
        self.tell();
    }

    /// Perch never got through to the server, or was signed out.
    fn watch_disconnected(mut self: Pin<&mut Self>) {
        let now = self.as_mut().begin_look();
        if *self.connected() {
            return;
        }
        if *self.unattended() {
            let wrong = if *self.needs_login() {
                watch::Server::SignIn
            } else {
                watch::Server::Unreachable
            };
            let offline = native::network_down();
            self.as_mut()
                .rust_mut()
                .watch
                .server(now, Some(wrong), offline);
        } else {
            // Whoever is at the window sees it there.
            self.as_mut().rust_mut().watch.reset();
        }
        self.tell();
    }

    /// Problems and low storage, by the latest stats.
    fn check(mut self: Pin<&mut Self>) {
        let now = self.as_mut().begin_look();
        let paused = *self.paused();
        let threshold = f64::from(*self.low_storage_gb()) * 1024.0;
        let mut r = self.as_mut().rust_mut();
        let r = &mut *r;
        r.monitor
            .cameras(now, &health::offline_cameras(&r.latest, &r.known));
        r.watch.stats(now, &r.latest, &r.known);
        // While paused, low storage waits to be said until notifications
        // resume.
        let free = health::recordings_space(&r.latest).map(|s| s.0);
        let low = (!paused)
            .then(|| r.monitor.storage(free, threshold))
            .flatten();
        let checks = self.checks();
        *crate::sync::lock(&self.rust().shared.plan) = self.plan(&checks);
        if let Some(free) = low {
            self.as_mut().set_notice_kind(QString::from("storage"));
            self.as_mut().set_notice_free(free);
            self.as_mut().notice();
        }
        self.tell();
    }

    /// The pictures to look at: of cameras sending frames.
    fn plan(&self, checks: &Checks) -> Plan {
        let r = self.rust();
        let fetch = checks.covered || checks.moved;
        let accepted = crate::sync::lock(&r.shared.plan).accepted.clone();
        let wanted = fetch || checks.frames;
        if !wanted || Watch::starting(&r.latest) {
            return Plan {
                wanted,
                accepted,
                ..Plan::default()
            };
        }
        let turns = |c: &str| {
            r.config["cameras"][c]["onvif"]["host"]
                .as_str()
                .is_some_and(|h| !h.is_empty())
        };
        Plan {
            wanted,
            cameras: Watch::sending(&r.latest, &r.known)
                .into_iter()
                .filter(|c| !checks.ignored.contains(c))
                .map(|c| {
                    let look = Look {
                        covered: checks.covered,
                        moved: checks.moved && !turns(&c),
                    };
                    (c, look)
                })
                .collect(),
            fetch,
            accepted,
        }
    }

    /// Say what there is to say, and show what is wrong.
    fn tell(mut self: Pin<&mut Self>) {
        let paused = *self.paused();
        let notices = {
            let mut r = self.as_mut().rust_mut();
            let r = &mut *r;
            r.watch.notices(now(), paused, &r.known)
        };
        self.as_mut().show_problems();
        for n in notices {
            let kind = if n.server { "server" } else { "cameras" };
            self.as_mut().set_notice_kind(QString::from(kind));
            self.as_mut()
                .set_notice_title(QString::from(n.title.as_str()));
            self.as_mut()
                .set_notice_text(QString::from(n.text.as_str()));
            self.as_mut().set_notice_icon(QString::from(n.icon));
            self.as_mut()
                .set_notice_moved(QString::from(n.moved.as_str()));
            self.as_mut().notice();
        }
    }

    fn show_problems(mut self: Pin<&mut Self>) {
        let problems = self.rust().watch.problems(now(), &self.rust().known);
        let summary = watch::summary(&problems);
        let problems = Value::Array(problems);
        self.as_mut().set_problems(to_variant(&problems));
        self.as_mut()
            .set_problem_summary(QString::from(summary.as_str()));
        tray::set_problems(problems);
    }

    /// Hand QML what it shows.
    fn publish(mut self: Pin<&mut Self>) {
        let r = self.rust();
        let rows = health::camera_rows(&r.latest, &r.known, &r.monitor.offline_since, now());
        let mut overview = health::overview(&r.latest, &rows);
        overview["updated"] = r.latest_at.into();
        overview["user"] = r.profile["username"].as_str().unwrap_or("").into();
        overview["role"] = r.profile["role"].as_str().unwrap_or("").into();
        overview["enrichments"] = health::enrichments(&r.latest, &r.series).into();
        overview["processes"] = health::processes(&r.latest, &r.known).into();
        let storage = health::storage(&r.storage_answer, &r.latest, &r.known);
        let history = r.series.to_value();
        let stats = if r.latest.is_null() {
            serde_json::json!({})
        } else {
            r.latest.clone()
        };
        self.as_mut().set_stats(to_variant(&stats));
        self.as_mut().set_cameras(to_variant(&Value::Array(rows)));
        self.as_mut().set_overview(to_variant(&overview));
        self.as_mut().set_storage(to_variant(&storage));
        self.as_mut().set_history(to_variant(&history));
    }
}
