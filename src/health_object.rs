#![allow(
    unsafe_code,
    clippy::multiple_unsafe_ops_per_block,
    clippy::unnecessary_box_returns,
    clippy::float_cmp,
    reason = "cxx-qt generates unsafe FFI glue that boxes and compares, and takes no attribute on the bridge"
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
        #[qproperty(QString, config_json, READ, WRITE = set_config_json, NOTIFY, cxx_name = "configJson")]
        #[qproperty(QVariant, camera_state, READ, WRITE = set_camera_state, NOTIFY, cxx_name = "cameraState")]
        #[qproperty(QVariant, pushed_stats, READ, WRITE = set_pushed_stats, NOTIFY, cxx_name = "pushedStats")]
        #[qproperty(bool, watching)]
        #[qproperty(bool, watch_server, cxx_name = "watchServer")]
        #[qproperty(bool, watch_frames, cxx_name = "watchFrames")]
        #[qproperty(bool, watch_covered, cxx_name = "watchCovered")]
        #[qproperty(bool, watch_moved, cxx_name = "watchMoved")]
        #[qproperty(QString, watch_ignored, cxx_name = "watchIgnored")]
        #[qproperty(i32, watch_minutes, cxx_name = "watchMinutes")]
        #[qproperty(bool, connected)]
        #[qproperty(bool, online)]
        #[qproperty(bool, needs_login, cxx_name = "needsLogin")]
        #[qproperty(bool, unattended)]
        #[qproperty(i32, low_storage_gb, cxx_name = "lowStorageGb")]
        #[qproperty(bool, paused)]
        #[qproperty(QVariant, stats)]
        #[qproperty(QVariant, overview)]
        #[qproperty(QVariant, cameras)]
        #[qproperty(QVariant, storage)]
        #[qproperty(bool, storage_known, cxx_name = "storageKnown")]
        #[qproperty(QVariant, history)]
        #[qproperty(QVariant, problems)]
        #[qproperty(QString, problem_summary, cxx_name = "problemSummary")]
        #[qproperty(QString, notice_kind, cxx_name = "noticeKind")]
        #[qproperty(QString, notice_title, cxx_name = "noticeTitle")]
        #[qproperty(QString, notice_text, cxx_name = "noticeText")]
        #[qproperty(QString, notice_icon, cxx_name = "noticeIcon")]
        #[qproperty(QString, notice_moved, cxx_name = "noticeMoved")]
        #[qproperty(f64, notice_free, cxx_name = "noticeFree")]
        type FrigateHealth = super::FrigateHealthRust;

        #[cxx_name = "setConfigJson"]
        fn set_config_json(self: Pin<&mut Self>, value: QString);

        #[cxx_name = "setCameraState"]
        fn set_camera_state(self: Pin<&mut Self>, value: QVariant);

        #[cxx_name = "setPushedStats"]
        fn set_pushed_stats(self: Pin<&mut Self>, value: QVariant);

        #[qinvokable]
        fn refresh(self: Pin<&mut Self>);

        #[qinvokable]
        #[cxx_name = "acceptView"]
        fn accept_view(self: Pin<&mut Self>, camera: &QString);

        #[qinvokable]
        fn chart(
            &self,
            values: &QVariant,
            max: f64,
            width: f64,
            height: f64,
            color: &QColor,
        ) -> QUrl;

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

        #[qsignal]
        fn notice(self: Pin<&mut Self>);
    }

    impl cxx_qt::Threading for FrigateHealth {}
    impl cxx_qt::Initialize for FrigateHealth {}
}

use crate::health::{self, Cameras, History, Monitor};
use crate::pictures::{accept_what_was_asked, Album, Plan};
use crate::variant::{from_variant, to_variant};
use crate::view::{Look, Seen};
use crate::watch::{self, Checks, Watch};
use crate::{frigate, native, session, tray};
use core::pin::Pin;
use cxx_qt::{CxxQtType, Threading};
use cxx_qt_lib::{QColor, QString, QUrl, QVariant};
use serde_json::Value;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::thread::Thread;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

const STATS_INTERVAL_WHEN_UNTIMED: Duration = Duration::from_secs(15);
const STATS_READS_PER_STORAGE_READ: u32 = 20;
const CONNECTION_LOOK_INTERVAL: Duration = Duration::from_secs(1);
const LOOKS_PER_DISCONNECTED_REPORT: u32 = 15;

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
    latest_came_at: f64,
    profile: Value,
    storage_answer: Value,
    known: Cameras,
    config: Value,
    series: History,
    monitor: Monitor,
    watch: Watch,
    server_and_user: String,
    shared: Arc<Shared>,
}

#[derive(Default)]
struct Shared {
    read_now: AtomicBool,
    report_disconnection: AtomicBool,
    plan: Mutex<Plan>,
    thread: OnceLock<Thread>,
}

impl Shared {
    fn wake(&self) {
        if let Some(thread) = self.thread.get() {
            thread.unpark();
        }
    }
}

static NETWORK_CHANGED_SINCE_LAST_LOOK: AtomicBool = AtomicBool::new(false);

pub fn network_changed() {
    NETWORK_CHANGED_SINCE_LAST_LOOK.store(true, Ordering::Relaxed);
}

fn now() -> f64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0.0, |d| d.as_secs_f64())
}

fn status_and_json(path: &str) -> (i32, Option<Value>) {
    let (status, body) = crate::client_object::http("GET", path, None);
    let json = crate::client_object::success(status)
        .then(|| serde_json::from_str(&body).ok())
        .flatten();
    (status, json)
}

fn fetch(path: &str) -> Option<Value> {
    status_and_json(path).1
}

enum Reading {
    SessionWith(String),
    Answer {
        status: i32,
        stats_taken_at: Option<f64>,
    },
    Disconnected,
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
        let until_settings_are_read = true;
        shared
            .report_disconnection
            .store(until_settings_are_read, Ordering::Relaxed);
        let qt_thread = self.qt_thread();
        let spawned = std::thread::Builder::new()
            .name("frigate-health".into())
            .spawn(move || {
                let _ = shared.thread.set(std::thread::current());
                let mut session_seen: Option<Arc<session::Session>> = None;
                let mut stats_reads: u32 = 0;
                let mut album: Option<(String, Album)> = None;
                let mut idle: u32 = 0;
                loop {
                    let connected = session::current();
                    let mut every = if connected.is_some() {
                        STATS_INTERVAL_WHEN_UNTIMED
                    } else {
                        CONNECTION_LOOK_INTERVAL
                    };
                    if let Some(s) = connected {
                        let mut readings = Vec::new();
                        let fresh = !session_seen.as_ref().is_some_and(|o| Arc::ptr_eq(o, &s));
                        if fresh {
                            readings.push(Reading::SessionWith(server_and_user_of(&s)));
                            stats_reads = 0;
                            let keys = "service.last_updated,cpu_usages.cpu,cpu_usages.mem,\
                                        detectors.inference_speed,gpu_usages.gpu,npu_usages.npu,\
                                        embeddings,camera_fps";
                            let recent_if_admin = fetch(&format!("/api/stats/history?keys={keys}"));
                            if let Some(recent) = recent_if_admin {
                                readings.push(Reading::History(recent));
                            }
                            if let Some(p) = fetch("/api/profile") {
                                readings.push(Reading::Profile(p));
                            }
                        }
                        let (answer, stats) = status_and_json("/api/stats");
                        let stats_taken_at = stats.as_ref().and_then(health::snapshot_time);
                        readings.push(Reading::Answer {
                            status: answer,
                            stats_taken_at,
                        });
                        if let Some(stats) = stats {
                            every = health::next_read(stats_taken_at, now());
                            readings.push(Reading::Stats(stats));
                        }
                        if stats_reads.is_multiple_of(STATS_READS_PER_STORAGE_READ) {
                            readings.push(Reading::Storage(fetch("/api/recordings/storage")));
                        }
                        stats_reads = stats_reads.wrapping_add(1);
                        let seen = look_at_cameras(&shared, &mut album, &s);
                        if !seen.is_empty() {
                            readings.push(Reading::Pictures(seen));
                        }
                        session_seen = Some(s);
                        for r in readings {
                            let object_is_gone = qt_thread.queue(move |this| this.take(r)).is_err();
                            if object_is_gone {
                                return;
                            }
                        }
                    } else {
                        session_seen = None;
                        album = None;
                        idle += 1;
                        if idle.is_multiple_of(LOOKS_PER_DISCONNECTED_REPORT)
                            && shared.report_disconnection.load(Ordering::Relaxed)
                            && qt_thread
                                .queue(|this| this.take(Reading::Disconnected))
                                .is_err()
                        {
                            return;
                        }
                    }
                    let until = Instant::now() + every;
                    let refresh_storage_too = loop {
                        accept_what_was_asked(&shared.plan, album.as_mut().map(|(_, a)| a));
                        if shared.read_now.swap(false, Ordering::Relaxed) {
                            break true;
                        }
                        let left = until.saturating_duration_since(Instant::now());
                        if left.is_zero() {
                            break false;
                        }
                        std::thread::park_timeout(left);
                    };
                    if refresh_storage_too {
                        stats_reads = 0;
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

fn server_and_user_of(s: &session::Session) -> String {
    format!("{}@{}", s.user, s.key)
}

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
        if let Some((_, album)) = album {
            album.accept(&plan.accepted);
        }
        *album = None;
        return Vec::new();
    }
    let server = server_and_user_of(s);
    if album.as_ref().is_none_or(|(of, _)| *of != server) {
        *album = Some((server.clone(), Album::open(&server)));
    }
    let Some((_, album)) = album else {
        return Vec::new();
    };
    album.accept(&plan.accepted);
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
        let names_and_which_are_off = Cameras::new(&self.rust().config, &state);
        if names_and_which_are_off == self.rust().known {
            return;
        }
        self.as_mut().rust_mut().known = names_and_which_are_off;
        self.publish();
    }

    pub fn refresh(self: Pin<&mut Self>) {
        self.rust().shared.read_now.store(true, Ordering::Relaxed);
        self.rust().shared.wake();
    }

    pub fn accept_view(mut self: Pin<&mut Self>, camera: &QString) {
        let camera = camera.to_string();
        self.as_mut().rust_mut().watch.accept(&camera);
        crate::sync::lock(&self.rust().shared.plan)
            .accepted
            .push(camera);
        self.rust().shared.wake();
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
            Reading::SessionWith(server_and_user) => {
                let same_server_maybe_at_its_other_address =
                    self.rust().server_and_user == server_and_user;
                if same_server_maybe_at_its_other_address {
                    return;
                }
                let mut r = self.as_mut().rust_mut();
                r.series.clear();
                r.server_and_user = server_and_user;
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
                let read_then_pushed = !health::is_newer(&stats, &self.rust().latest);
                if read_then_pushed {
                    return;
                }
                if let Some(s) = health::sample(&stats) {
                    self.as_mut().rust_mut().series.push(s);
                }
                self.as_mut().rust_mut().latest = stats;
                self.as_mut().rust_mut().latest_came_at = now();
                self.as_mut().check();
            }
            Reading::Answer {
                status,
                stats_taken_at,
            } => {
                self.watch_server_answer(status, stats_taken_at);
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

    fn begin_look(mut self: Pin<&mut Self>) -> f64 {
        let now = now();
        let checks = self.checks();
        self.rust()
            .shared
            .report_disconnection
            .store(checks.server, Ordering::Relaxed);
        let mut r = self.as_mut().rust_mut();
        r.watch.set_checks(checks);
        if NETWORK_CHANGED_SINCE_LAST_LOOK.swap(false, Ordering::Relaxed) {
            r.watch.settle();
        }
        r.watch.look(now);
        now
    }

    fn watch_server_answer(mut self: Pin<&mut Self>, status: i32, stats_taken_at: Option<f64>) {
        let now = self.as_mut().begin_look();
        let online = *self.online();
        let offline = native::network_down() && status == 0;
        let mut r = self.as_mut().rust_mut();
        let stuck = r.watch.stuck(now, stats_taken_at);
        let wrong = watch::judge(status, online, stuck);
        r.watch.server(now, wrong, offline);
        let cameras_are_unknown = wrong.is_some();
        if cameras_are_unknown {
            crate::sync::lock(&r.shared.plan).cameras.clear();
        }
        self.tell();
    }

    fn watch_disconnected(mut self: Pin<&mut Self>) {
        let now = self.as_mut().begin_look();
        if *self.connected() {
            return;
        }
        let nobody_sees_it_at_the_window = *self.unattended();
        if nobody_sees_it_at_the_window {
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
            self.as_mut().rust_mut().watch.reset();
        }
        self.tell();
    }

    fn check(mut self: Pin<&mut Self>) {
        let now = self.as_mut().begin_look();
        let paused = *self.paused();
        let threshold_mib = f64::from(*self.low_storage_gb()) * 1024.0;
        let mut r = self.as_mut().rust_mut();
        let r = &mut *r;
        r.monitor
            .cameras(now, &health::offline_cameras(&r.latest, &r.known));
        r.watch.stats(now, &r.latest, &r.known);
        let free_mib = health::recordings_space(&r.latest).map(|s| s.0);
        let low_unless_it_waits_for_resume = (!paused)
            .then(|| r.monitor.storage(free_mib, threshold_mib))
            .flatten();
        let checks = self.checks();
        let next = self.plan(&checks);
        {
            let mut plan = crate::sync::lock(&self.rust().shared.plan);
            let accepted = std::mem::take(&mut plan.accepted);
            *plan = Plan { accepted, ..next };
        }
        if let Some(free_mib) = low_unless_it_waits_for_resume {
            self.as_mut().set_notice_kind(QString::from("storage"));
            self.as_mut().set_notice_free(free_mib);
            self.as_mut().notice();
        }
        self.tell();
    }

    fn plan(&self, checks: &Checks) -> Plan {
        let r = self.rust();
        let fetch = checks.covered || checks.moved;
        let wanted = fetch || checks.frames;
        if !wanted || Watch::starting(&r.latest) {
            return Plan {
                wanted,
                ..Plan::default()
            };
        }
        let turns_by_onvif = |c: &str| {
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
                        moved: checks.moved && !turns_by_onvif(&c),
                    };
                    (c, look)
                })
                .collect(),
            fetch,
            ..Plan::default()
        }
    }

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

    fn publish(mut self: Pin<&mut Self>) {
        let r = self.rust();
        let rows = health::camera_rows(&r.latest, &r.known, &r.monitor.offline_since, now());
        let mut overview = health::overview(&r.latest, &rows);
        overview["updated"] = r.latest_came_at.into();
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
