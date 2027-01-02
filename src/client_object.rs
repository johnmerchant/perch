#![allow(
    unsafe_code,
    clippy::multiple_unsafe_ops_per_block,
    reason = "cxx-qt generates unsafe FFI glue and its bridge module takes no attribute"
)]

#[cxx_qt::bridge]
pub mod qobject {
    unsafe extern "C++" {
        include!("cxx-qt-lib/qstring.h");
        type QString = cxx_qt_lib::QString;
        include!("cxx-qt-lib/qurl.h");
        type QUrl = cxx_qt_lib::QUrl;
        include!("cxx-qt-lib/qvariant.h");
        type QVariant = cxx_qt_lib::QVariant;
        include!("cxx-qt-lib/qstringlist.h");
        type QStringList = cxx_qt_lib::QStringList;
        include!("cxx-qt-lib/qcolor.h");
        type QColor = cxx_qt_lib::QColor;
    }

    extern "RustQt" {
        #[qobject]
        #[qml_element]
        #[qproperty(QString, server_url, cxx_name = "serverUrl")]
        #[qproperty(QString, username)]
        #[qproperty(QStringList, server_ids, cxx_name = "serverIds")]
        #[qproperty(i32, server_count, cxx_name = "serverCount")]
        #[qproperty(QString, active_server, cxx_name = "activeServer")]
        #[qproperty(QString, server_name, cxx_name = "serverName")]
        #[qproperty(bool, two_addresses, cxx_name = "twoAddresses")]
        #[qproperty(bool, away)]
        #[qproperty(QString, version)]
        #[qproperty(QString, error)]
        #[qproperty(bool, busy)]
        #[qproperty(bool, connected)]
        #[qproperty(bool, needs_login, cxx_name = "needsLogin")]
        #[qproperty(bool, online)]
        #[qproperty(QString, config_json, cxx_name = "configJson")]
        #[qproperty(QStringList, cameras)]
        #[qproperty(QStringList, labels)]
        #[qproperty(bool, chat_available, cxx_name = "chatAvailable")]
        #[qproperty(QString, chat_model, cxx_name = "chatModel")]
        #[qproperty(QVariant, chat_questions, cxx_name = "chatQuestions")]
        #[qproperty(bool, descriptions_available, cxx_name = "descriptionsAvailable")]
        #[qproperty(bool, semantic_search, cxx_name = "semanticSearch")]
        #[qproperty(bool, face_recognition, cxx_name = "faceRecognition")]
        #[qproperty(bool, plate_recognition, cxx_name = "plateRecognition")]
        #[qproperty(QVariant, camera_state, cxx_name = "cameraState")]
        #[qproperty(i32, unreviewed_alerts, cxx_name = "unreviewedAlerts")]
        #[qproperty(i32, unreviewed_detections, cxx_name = "unreviewedDetections")]
        #[qproperty(f64, alerts_since, cxx_name = "alertsSince", READ, WRITE = set_alerts_since, NOTIFY)]
        #[qproperty(i32, new_alerts, cxx_name = "newAlerts")]
        #[qproperty(QVariant, recent_reviews, cxx_name = "recentReviews")]
        #[qproperty(QVariant, stats)]
        #[qproperty(bool, notify_alerts, cxx_name = "notifyAlerts")]
        #[qproperty(bool, notify_detections, cxx_name = "notifyDetections")]
        #[qproperty(QString, muted_cameras, cxx_name = "mutedCameras")]
        #[qproperty(bool, notifications_paused, cxx_name = "notificationsPaused")]
        #[qproperty(QString, motion_text, cxx_name = "motionText")]
        #[qproperty(QVariant, tray_recent, cxx_name = "trayRecent")]
        type FrigateClient = super::FrigateClientRust;

        #[qinvokable]
        #[cxx_name = "refreshTray"]
        fn refresh_tray(self: Pin<&mut Self>);

        #[qinvokable]
        #[cxx_name = "trayItem"]
        fn tray_item(&self, review: &QVariant, thumb: &QString) -> QVariant;

        #[qinvokable]
        #[cxx_name = "dismissNotifications"]
        fn dismiss_notifications(
            self: Pin<&mut Self>,
            notifications: &QVariant,
            newest_shown_ms: &QString,
        ) -> QVariant;

        #[qinvokable]
        #[cxx_name = "trayCameras"]
        fn tray_cameras(&self, cameras: &QStringList, quality: &QString) -> QVariant;

        #[qinvokable]
        #[cxx_name = "zonesFor"]
        fn zones_for(&self, camera: &QString) -> QStringList;

        #[qinvokable]
        #[cxx_name = "cameraName"]
        fn camera_name(&self, camera: &QString) -> QString;

        #[qinvokable]
        #[cxx_name = "labelName"]
        fn label_name(&self, label: &QString) -> QString;

        #[qinvokable]
        #[cxx_name = "cameraNames"]
        fn camera_names(&self, cameras: &QStringList) -> QStringList;

        #[qinvokable]
        #[cxx_name = "labelNames"]
        fn label_names(&self, labels: &QStringList) -> QStringList;

        #[qinvokable]
        #[cxx_name = "labelNamesText"]
        fn label_names_text(&self, labels: &QStringList) -> QString;

        #[qinvokable]
        #[cxx_name = "labelIcon"]
        fn label_icon(&self, label: &QString) -> QString;

        #[qinvokable]
        #[cxx_name = "labelsText"]
        fn labels_text(&self, item: &QVariant) -> QString;

        #[qinvokable]
        #[cxx_name = "filePath"]
        fn file_path(&self, disk_path: &QString) -> QString;

        #[qinvokable]
        fn query(&self, params: &QVariant) -> QString;

        #[qinvokable]
        fn image(&self, path: &QString) -> QUrl;

        #[qinvokable]
        #[cxx_name = "cameraLiveUrls"]
        fn camera_live_urls(&self, camera: &QString, quality: &QString, large: bool)
            -> QStringList;

        #[qinvokable]
        #[cxx_name = "liveStreamNames"]
        fn live_stream_names(&self, camera: &QString) -> QString;

        #[qinvokable]
        #[cxx_name = "cameraAspect"]
        fn camera_aspect(&self, camera: &QString) -> f64;

        #[qinvokable]
        #[cxx_name = "detectSize"]
        fn detect_size(&self, camera: &QString) -> QString;

        #[qinvokable]
        #[cxx_name = "detectFps"]
        fn detect_fps(&self, camera: &QString) -> i32;

        #[qinvokable]
        #[cxx_name = "cameraRate"]
        fn camera_rate(&self, bound_stats: &QVariant, camera: &QString, rate: &QString) -> f64;

        #[qinvokable]
        #[cxx_name = "cameraConnection"]
        fn camera_connection(&self, bound_stats: &QVariant, camera: &QString) -> QString;

        #[qinvokable]
        #[cxx_name = "setVideoCodecs"]
        fn set_video_codecs(&self, h264: bool, h265: bool);

        #[qinvokable]
        #[cxx_name = "liveUnplayable"]
        fn live_unplayable(&self, url: &QUrl) -> bool;

        #[qinvokable]
        #[cxx_name = "lastPicture"]
        fn last_picture(&self, camera: &QString) -> QUrl;

        #[qinvokable]
        #[cxx_name = "lastPictureTime"]
        fn last_picture_time(&self, camera: &QString) -> f64;

        #[qinvokable]
        #[cxx_name = "liveProblem"]
        fn live_problem(&self, url: &QUrl) -> QString;

        #[qinvokable]
        #[cxx_name = "recordingSources"]
        fn recording_sources(&self, camera: &QString, start: f64, end: f64) -> QStringList;

        #[qinvokable]
        #[cxx_name = "hasPtz"]
        fn has_ptz(&self, camera: &QString) -> bool;

        #[qinvokable]
        #[cxx_name = "cameraFeature"]
        fn camera_feature(
            &self,
            bound_state: &QVariant,
            camera: &QString,
            feature: &QString,
        ) -> bool;

        #[qinvokable]
        #[cxx_name = "setFeature"]
        fn set_feature(self: Pin<&mut Self>, camera: &QString, feature: &QString, on: bool);

        #[cxx_name = "setAlertsSince"]
        fn set_alerts_since(self: Pin<&mut Self>, value: f64);

        #[qinvokable]
        #[cxx_name = "refreshSummary"]
        fn refresh_summary(self: Pin<&mut Self>);

        #[qinvokable]
        #[cxx_name = "markReviewed"]
        fn mark_reviewed(self: Pin<&mut Self>, ids: &QStringList);

        #[qinvokable]
        #[cxx_name = "reviewRows"]
        fn review_rows(&self, items: &QVariant) -> QVariant;

        #[qinvokable]
        #[cxx_name = "reviewMatches"]
        fn review_matches(
            &self,
            item: &QVariant,
            severity: &QString,
            camera: &QString,
            label: &QString,
            zone: &QString,
        ) -> bool;

        #[qinvokable]
        #[cxx_name = "unreviewedIds"]
        fn unreviewed_ids(&self, items: &QVariant) -> QStringList;

        #[qinvokable]
        #[cxx_name = "filterBy"]
        fn filter_by(&self, list: &QVariant, key: &QString, value: &QString) -> QVariant;

        #[qinvokable]
        #[cxx_name = "nextReviewStart"]
        fn next_review_start(&self, reviews: &QVariant, position: f64, direction: i32) -> f64;

        #[qinvokable]
        #[cxx_name = "localMidnight"]
        fn local_midnight(&self, epoch_seconds: f64) -> f64;

        #[qinvokable]
        #[cxx_name = "subLabel"]
        fn sub_label(&self, event: &QVariant) -> QString;

        #[qinvokable]
        fn plate(&self, event: &QVariant) -> QString;

        #[qinvokable]
        #[cxx_name = "eventScore"]
        fn event_score(&self, event: &QVariant) -> f64;

        #[qinvokable]
        #[cxx_name = "eventDuration"]
        fn event_duration(&self, event: &QVariant) -> f64;

        #[qinvokable]
        fn texts(&self, list: &QVariant) -> QStringList;

        #[qinvokable]
        #[cxx_name = "sortBy"]
        fn sort_by(&self, list: &QVariant, key: &QString, descending: bool) -> QVariant;

        #[qinvokable]
        #[cxx_name = "anyOf"]
        fn any_of(&self, list: &QVariant, key: &QString) -> bool;

        #[qinvokable]
        #[cxx_name = "labelRows"]
        fn label_rows(&self, events: &QVariant) -> QVariant;

        #[qinvokable]
        #[cxx_name = "wrapEach"]
        fn wrap_each(&self, list: &QVariant, role: &QString) -> QVariant;

        #[qinvokable]
        #[cxx_name = "parseLocalTime"]
        fn parse_local_time(&self, text: &QString) -> f64;

        #[qinvokable]
        #[cxx_name = "formatLocalTime"]
        fn format_local_time(&self, epoch_seconds: f64) -> QString;

        #[qinvokable]
        #[cxx_name = "daysAgo"]
        fn days_ago(&self, epoch_seconds: f64) -> i64;

        #[qinvokable]
        #[cxx_name = "isCameraMuted"]
        fn is_camera_muted(&self, muted_setting: &QString, camera: &QString) -> bool;

        #[qinvokable]
        #[cxx_name = "withCameraMuted"]
        fn with_camera_muted(&self, muted_setting: &QString, camera: &QString, on: bool)
            -> QString;

        #[qinvokable]
        #[cxx_name = "lockScreenAvailable"]
        fn lock_screen_available(&self) -> bool;

        #[qinvokable]
        #[cxx_name = "passwordStoreAvailable"]
        fn password_store_available(&self) -> bool;

        #[qinvokable]
        #[cxx_name = "desktopKeepsPopupsOnTop"]
        fn desktop_keeps_popups_on_top(&self) -> bool;

        #[qinvokable]
        #[cxx_name = "krunnerAvailable"]
        fn krunner_available(&self) -> bool;

        #[qinvokable]
        #[cxx_name = "systemSettingsAvailable"]
        fn system_settings_available(&self) -> bool;

        #[qinvokable]
        #[cxx_name = "plasmaPartsOverridingTheInstalled"]
        fn plasma_parts_overriding_the_installed(&self) -> QStringList;

        #[qinvokable]
        #[cxx_name = "folderHolding"]
        fn folder_holding(&self, path: &QString) -> QUrl;

        #[qinvokable]
        #[cxx_name = "lockScreenCameras"]
        fn lock_screen_cameras(
            &self,
            chosen_setting: &QString,
            cameras: &QStringList,
        ) -> QStringList;

        #[qinvokable]
        #[cxx_name = "onLockScreen"]
        fn on_lock_screen(&self, chosen_setting: &QString, camera: &QString) -> bool;

        #[qinvokable]
        #[cxx_name = "withOnLockScreen"]
        fn with_on_lock_screen(
            &self,
            chosen_setting: &QString,
            camera: &QString,
            on: bool,
        ) -> QString;

        #[qinvokable]
        #[cxx_name = "allowOnLockScreen"]
        fn allow_on_lock_screen(&self, cameras: &QStringList);

        #[qinvokable]
        #[cxx_name = "labelColour"]
        fn label_colour(&self, colours_setting: &QString, label: &QString) -> QColor;

        #[qinvokable]
        #[cxx_name = "labelColourChosen"]
        fn label_colour_chosen(&self, colours_setting: &QString, label: &QString) -> bool;

        #[qinvokable]
        #[cxx_name = "withLabelColour"]
        fn with_label_colour(
            &self,
            colours_setting: &QString,
            label: &QString,
            colour: &QString,
        ) -> QString;

        #[qinvokable]
        #[cxx_name = "connectToServer"]
        fn connect_to_server(self: Pin<&mut Self>);

        #[qinvokable]
        #[cxx_name = "serverField"]
        fn server_field(&self, id: &QString, field: &QString) -> QString;

        #[qinvokable]
        fn host(&self, url: &QString) -> QString;

        #[qinvokable]
        #[cxx_name = "saveServer"]
        fn save_server(
            self: Pin<&mut Self>,
            id: &QString,
            name: &QString,
            local: &QString,
            remote: &QString,
            user: &QString,
            headers: &QString,
        ) -> QString;

        #[qinvokable]
        #[cxx_name = "removeServer"]
        fn remove_server(self: Pin<&mut Self>, id: &QString);

        #[qinvokable]
        #[cxx_name = "switchServer"]
        fn switch_server(self: Pin<&mut Self>, id: &QString);

        #[qinvokable]
        fn login(self: Pin<&mut Self>, password: &QString, remember: bool);

        #[qinvokable]
        fn logout(self: Pin<&mut Self>, forget: bool);

        #[qinvokable]
        fn request(self: Pin<&mut Self>, method: &QString, path: &QString, body: &QString) -> i32;

        #[qinvokable]
        #[cxx_name = "streamRequest"]
        fn stream_request(
            self: Pin<&mut Self>,
            method: &QString,
            path: &QString,
            body: &QString,
        ) -> i32;

        #[qinvokable]
        #[cxx_name = "sharePath"]
        fn share_path(&self, name: &QString) -> QString;

        #[qinvokable]
        #[cxx_name = "cancelRequest"]
        fn cancel_request(&self, id: i32);

        #[qinvokable]
        fn download(self: Pin<&mut Self>, path: &QString, dest: &QString) -> i32;

        #[qinvokable]
        fn publish(self: Pin<&mut Self>, topic: &QString, payload: &QString);

        #[qinvokable]
        #[cxx_name = "apiUrl"]
        fn api_url(&self, path: &QString) -> QUrl;

        #[qinvokable]
        #[cxx_name = "mediaUrl"]
        fn media_url(&self, path: &QString) -> QUrl;

        #[qinvokable]
        #[cxx_name = "liveUrl"]
        fn live_url(&self, stream: &QString) -> QUrl;

        #[qinvokable]
        fn env(&self, name: &QString) -> QString;

        #[qinvokable]
        #[cxx_name = "testPage"]
        fn test_page(&self) -> QStringList;

        #[qinvokable]
        #[cxx_name = "fileName"]
        fn file_name(&self, path: &QString) -> QString;

        #[qinvokable]
        #[cxx_name = "startedInBackground"]
        fn started_in_background(&self) -> bool;

        #[qinvokable]
        fn autostart(&self) -> bool;

        #[qinvokable]
        #[cxx_name = "setAutostart"]
        fn set_autostart(&self, enabled: bool) -> bool;

        #[qinvokable]
        #[cxx_name = "setActivationToken"]
        fn set_activation_token(&self, wayland_token: &QString);

        #[qinvokable]
        #[cxx_name = "licenseText"]
        fn license_text(&self) -> QString;

        #[qinvokable]
        #[cxx_name = "aboutPeople"]
        fn about_people(&self, author_task: &QString, contributor_task: &QString) -> QVariant;

        #[qinvokable]
        #[cxx_name = "setTrayState"]
        fn set_tray_state(&self, json: &QString);

        #[qsignal]
        fn replied(self: Pin<&mut Self>, id: i32, status: i32, body: QString);

        #[qsignal]
        fn streamed(self: Pin<&mut Self>, id: i32, line: QString);

        #[qsignal]
        fn downloaded(self: Pin<&mut Self>, id: i32, ok: bool, result: QString);

        #[qsignal]
        #[cxx_name = "reviewUpdate"]
        fn review_update(self: Pin<&mut Self>, update: QVariant);

        #[qsignal]
        #[cxx_name = "watchTriggered"]
        fn watch_triggered(self: Pin<&mut Self>, event: QVariant);

        #[qsignal]
        #[cxx_name = "descriptionUpdated"]
        fn description_updated(self: Pin<&mut Self>, update: QVariant);

        #[qsignal]
        #[cxx_name = "notifyReview"]
        fn notify_review(self: Pin<&mut Self>, item: QVariant, image: QString, thumb: QString);

        #[qinvokable]
        fn announce(self: &Self, item: &QVariant);

        #[qsignal]
        #[cxx_name = "errorRaised"]
        fn error_raised(self: Pin<&mut Self>, message: QString);

        #[qsignal]
        #[cxx_name = "activationRequested"]
        fn activation_requested(self: Pin<&mut Self>, token: QString);

        #[qsignal]
        #[cxx_name = "trayPolled"]
        fn tray_polled(self: Pin<&mut Self>, expanded: bool);

        #[qsignal]
        #[cxx_name = "trayCommand"]
        fn tray_command(self: Pin<&mut Self>, name: QString, arg: QString);
    }

    impl cxx_qt::Threading for FrigateClient {}
    impl cxx_qt::Initialize for FrigateClient {}
}

use crate::variant::{from_variant, string_list, to_variant};
use crate::{
    desktop, events, frigate, health, instance, lock, model, movement, preroll, proxy, servers,
    session, tray,
};
use core::pin::Pin;
use cxx_qt::{CxxQtType, Threading};
use cxx_qt_lib::{QColor, QString, QStringList, QUrl, QVariant};
use serde_json::{json, Value};
use session::Session;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

static STREAMS_TO_STOP: std::sync::Mutex<std::collections::BTreeSet<i32>> =
    std::sync::Mutex::new(std::collections::BTreeSet::new());

#[derive(Default)]
pub struct FrigateClientRust {
    server_url: QString,
    username: QString,
    server_ids: QStringList,
    server_count: i32,
    active_server: QString,
    server_name: QString,
    two_addresses: bool,
    away: bool,
    list: servers::Servers,
    list_ever_saved: bool,
    latest_recheck: u64,
    version: QString,
    error: QString,
    busy: bool,
    connected: bool,
    needs_login: bool,
    online: bool,
    config_json: QString,
    cameras: QStringList,
    labels: QStringList,
    chat_available: bool,
    chat_model: QString,
    chat_questions: QVariant,
    descriptions_available: bool,
    semantic_search: bool,
    face_recognition: bool,
    plate_recognition: bool,
    camera_state: QVariant,
    unreviewed_alerts: i32,
    unreviewed_detections: i32,
    alerts_since: f64,
    new_alerts: i32,
    recent_reviews: QVariant,
    stats: QVariant,
    config: frigate::Config,
    state: frigate::CameraState,
    recent: Vec<Value>,
    latest_summary_refresh: u64,
    notify_alerts: bool,
    notify_detections: bool,
    muted_cameras: QString,
    notifications_paused: bool,
    motion_text: QString,
    tray_recent: QVariant,
    latest_tray_refresh: u64,
    severity_last_notified: std::collections::HashMap<String, String>,
    latest_attempt: u64,
    next_id: i32,
    command_awaiting_connection: Option<(String, String)>,
}

pub fn http(method: &str, path: &str, body: Option<&[u8]>) -> (i32, String) {
    let Some(s) = session::current() else {
        return (0, "Not connected.".to_owned());
    };
    match s.send(method, path, body, &[]) {
        Ok(mut r) => {
            let status = i32::from(r.status().as_u16());
            let text = r
                .body_mut()
                .with_config()
                .limit(64 * 1024 * 1024)
                .read_to_string()
                .unwrap_or_default();
            (status, text)
        }
        Err(e) => (0, e.to_string()),
    }
}

pub fn http_json(method: &str, path: &str, body: &Value) -> (i32, String) {
    let body = (!body.is_null()).then(|| body.to_string());
    http(method, path, body.as_deref().map(str::as_bytes))
}

pub fn success(status: i32) -> bool {
    (200..300).contains(&status)
}

enum Outcome {
    Connected {
        session: Arc<Session>,
        version: String,
        config: String,
    },
    NeedsLogin(Option<String>),
    Failed(String),
}

fn connect(
    base: &str,
    user: &str,
    key: &str,
    headers: Vec<(String, String)>,
    password: Option<&str>,
) -> Outcome {
    let s = Session::new(base, user, key, headers);
    if let Some(pw) = password {
        match s.login(pw) {
            Ok(()) => {}
            Err(e) if e.is::<session::Unauthorized>() => {
                return Outcome::NeedsLogin(Some("Wrong username or password.".into()))
            }
            Err(e) => return Outcome::Failed(format!("Could not log in: {e}")),
        }
    }
    let get_with_saved_login_if_asked = |path: &str| -> Result<(u16, String), session::BoxError> {
        let mut r = s.send("GET", path, None, &[])?;
        Ok((r.status().as_u16(), r.body_mut().read_to_string()?))
    };
    match get_with_saved_login_if_asked("/api/config") {
        Ok((200, config)) => {
            let version = match get_with_saved_login_if_asked("/api/version") {
                Ok((200, v)) => v.trim().to_owned(),
                _ => String::new(),
            };
            Outcome::Connected {
                session: s,
                version,
                config,
            }
        }
        Ok((401, _)) => {
            Outcome::NeedsLogin(password.map(|_| "Frigate refused the login.".to_owned()))
        }
        Ok((status, _)) => Outcome::Failed(format!("Frigate answered HTTP {status}.")),
        Err(e) => Outcome::Failed(format!("Could not reach Frigate: {e}")),
    }
}

fn server_headers(server: &servers::Server) -> Vec<(String, String)> {
    if server.header_names.is_empty() {
        return Vec::new();
    }
    servers::parse_headers(&session::saved_headers(&server.id)).unwrap_or_default()
}

const HOME_ADDRESS_WAIT: Duration = Duration::from_secs(3);
const AWAY_ADDRESS_WAIT: Duration = Duration::from_secs(10);
const NETWORK_SETTLES_WITHIN: Duration = Duration::from_secs(3);
const FRIGATE_WRITES_PICTURES_WITHIN: Duration = Duration::from_millis(1500);
const FRIGATE_COUNTS_REVIEWS_WITHIN: Duration = Duration::from_millis(1500);

fn pick_address(addresses: &[String], headers: &[(String, String)]) -> usize {
    servers::choose(addresses, |i, a| {
        let wait = if i == 0 {
            HOME_ADDRESS_WAIT
        } else {
            AWAY_ADDRESS_WAIT
        };
        session::answers(a, headers, wait)
    })
}

const ONLY_WAY_TO_GIVE_QT_A_WAYLAND_TOKEN: &str = "XDG_ACTIVATION_TOKEN";

static CLIENT_TOLD_OF_NETWORK_CHANGES: std::sync::Mutex<
    Option<cxx_qt::CxxQtThread<qobject::FrigateClient>>,
> = std::sync::Mutex::new(None);

fn network_changed() {
    crate::health_object::network_changed();
    if let Some(qt_thread) = crate::sync::lock(&CLIENT_TOLD_OF_NETWORK_CHANGES).as_ref() {
        let _ = qt_thread.queue(qobject::FrigateClient::recheck_soon);
    }
}

fn carry_password_over(old: &servers::Server, new: &servers::Server) {
    let filed_the_same = old.password_key() == new.password_key() && old.user == new.user;
    if old.user.is_empty() || filed_the_same {
        return;
    }
    if let Some(pw) = session::saved_password(&old.password_key(), &old.user) {
        if !new.user.is_empty()
            && session::save_password(&new.password_key(), &new.user, &pw).is_ok()
        {
            session::forget_password(&old.password_key(), &old.user);
        }
    }
}

fn autostart_dir() -> Option<PathBuf> {
    use etcetera::BaseStrategy as _;
    Some(
        etcetera::choose_base_strategy()
            .ok()?
            .config_dir()
            .join("autostart"),
    )
}

fn autostart_file() -> Option<PathBuf> {
    Some(autostart_dir()?.join("dev.johnmerchant.Perch.desktop"))
}

const AUTOSTART_ENTRY: &str = "[Desktop Entry]\nType=Application\nName=Perch\n\
    Exec=perch --background\nIcon=dev.johnmerchant.Perch\nX-GNOME-Autostart-enabled=true\n\
    NoDisplay=true\n";

const AUTOSTART_FILE_OF_PERCH_0_1_0: &str = "org.perch.Perch.desktop";

pub fn migrate_autostart() {
    let (Some(dir), Some(file)) = (autostart_dir(), autostart_file()) else {
        return;
    };
    let old = dir.join(AUTOSTART_FILE_OF_PERCH_0_1_0);
    if old.exists() && std::fs::write(&file, AUTOSTART_ENTRY).is_ok() {
        let _ = std::fs::remove_file(old);
    }
}

pub fn cache_dir() -> PathBuf {
    use etcetera::BaseStrategy as _;
    etcetera::choose_base_strategy()
        .map_or_else(|_| std::env::temp_dir(), |strategy| strategy.cache_dir())
        .join("perch")
}

fn prune_cache() {
    remove_files_older_than_a_day(&cache_dir());
    prune_shared();
}

fn remove_files_older_than_a_day(dir: &std::path::Path) {
    let day = std::time::Duration::from_hours(24);
    for e in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        let old = e
            .metadata()
            .and_then(|m| m.modified())
            .is_ok_and(|t| t.elapsed().is_ok_and(|age| age > day));
        if old {
            let _ = std::fs::remove_file(e.path());
        }
    }
}

fn remove_dir_if_empty(dir: &std::path::Path) {
    let _ = std::fs::remove_dir(dir);
}

pub fn share_dir() -> PathBuf {
    cache_dir().join("share")
}

pub fn prune_shared() {
    let dir = share_dir();
    remove_files_older_than_a_day(&dir);
    for e in std::fs::read_dir(&dir).into_iter().flatten().flatten() {
        if e.file_type().is_ok_and(|t| t.is_dir()) {
            remove_files_older_than_a_day(&e.path());
            remove_dir_if_empty(&e.path());
        }
    }
}

pub fn safe_file_name(name: &str) -> String {
    let name = crate::files::sanitized_name(name);
    let name = name.trim_start_matches('.');
    if name.is_empty() { "perch" } else { name }.to_owned()
}

fn empty_object_not_undefined() -> QVariant {
    to_variant(&json!({}))
}

fn empty_list_not_undefined() -> QVariant {
    to_variant(&json!([]))
}

impl cxx_qt::Initialize for qobject::FrigateClient {
    fn initialize(mut self: Pin<&mut Self>) {
        self.as_mut().set_camera_state(empty_object_not_undefined());
        self.as_mut().set_stats(empty_object_not_undefined());
        self.as_mut().set_recent_reviews(empty_list_not_undefined());
        self.as_mut().set_tray_recent(empty_list_not_undefined());
        self.as_mut().set_chat_questions(empty_list_not_undefined());
        proxy::start();
        std::thread::spawn(prune_cache);
        let (list, saved) = servers::load();
        self.as_mut().rust_mut().list = list;
        self.as_mut().rust_mut().list_ever_saved = saved;
        self.as_mut().publish_servers();
        *crate::sync::lock(&CLIENT_TOLD_OF_NETWORK_CHANGES) = Some(self.qt_thread());
        crate::native::watch_network(network_changed);
        let qt_thread = self.qt_thread();
        instance::listen(move |request| match request {
            instance::Request::Activate(token) => qt_thread
                .queue(move |this| this.activation_requested(QString::from(token.as_str())))
                .is_ok()
                .then(|| instance::ACTIVATED.to_owned()),
            instance::Request::Status { expanded } => {
                let _ = qt_thread.queue(move |this| this.tray_polled(expanded));
                Some(tray::status(expanded))
            }
            instance::Request::Cameras => Some(tray::cameras()),
            instance::Request::Command(name, arg) => {
                let _ = qt_thread.queue(move |this| this.run_command(name, arg));
                Some(String::new())
            }
        });
        if let Some((name, arg)) = instance::started_for() {
            self.run_command_once_interface_is_up(name, arg);
        }
    }
}

impl qobject::FrigateClient {
    fn run_command_once_interface_is_up(&self, name: String, arg: String) {
        let _ = self
            .qt_thread()
            .queue(move |this| this.run_command(name, arg));
    }

    fn run_command(mut self: Pin<&mut Self>, name: String, arg: String) {
        if instance::needs_frigate(&name) && !*self.connected() {
            let needs_the_window = !instance::in_background(&name);
            self.as_mut().rust_mut().command_awaiting_connection = Some((name, arg));
            if needs_the_window {
                self.tray_command(QString::from("open"), QString::default());
            }
        } else {
            self.tray_command(QString::from(name.as_str()), QString::from(arg.as_str()));
        }
    }

    fn start_connect(mut self: Pin<&mut Self>, password: Option<String>, remember: bool) {
        self.as_mut().migrate_single_server_setting();
        let Some(server) = self.rust().list.active().cloned() else {
            self.as_mut()
                .set_error(QString::from("Enter the address of your Frigate server."));
            return;
        };
        let addresses = server.addresses();
        self.as_mut().show_server(&server);
        self.as_mut().rust_mut().latest_attempt += 1;
        let attempt = self.rust().latest_attempt;
        self.as_mut().set_busy(true);
        self.as_mut().set_error(QString::default());
        let qt_thread = self.qt_thread();
        std::thread::spawn(move || {
            let headers = server_headers(&server);
            let chosen = pick_address(&addresses, &headers);
            let base = addresses.get(chosen).cloned().unwrap_or_default();
            let key = server.password_key();
            let user = server.user.clone();
            session::carry_over_password_of_an_older_perch(&server.home_address, &user);
            let outcome = connect(&base, &user, &key, headers, password.as_deref());
            let mut keyring_error = None;
            if let (Outcome::Connected { .. }, Some(pw), true) = (&outcome, &password, remember) {
                if let Err(e) = session::save_password(&key, &user, pw) {
                    keyring_error = Some(format!("Logged in, but the password was not saved: {e}"));
                }
            }
            let _ = qt_thread.queue(move |mut this| {
                if this.rust().latest_attempt != attempt {
                    return;
                }
                this.as_mut().set_busy(false);
                this.as_mut().set_server_url(QString::from(base.as_str()));
                this.as_mut().set_away(chosen > 0);
                match outcome {
                    Outcome::Connected {
                        session,
                        version,
                        config,
                    } => {
                        session::set_current(Some(session.clone()));
                        this.as_mut().start_events(session);
                        this.as_mut().set_version(QString::from(version.as_str()));
                        this.as_mut().apply_config(&config);
                        this.as_mut()
                            .set_config_json(QString::from(config.as_str()));
                        this.as_mut().set_needs_login(false);
                        if let Some(e) = keyring_error {
                            this.as_mut().set_error(QString::from(e.as_str()));
                        }
                        this.as_mut().set_connected(true);
                        let held = this.as_mut().rust_mut().command_awaiting_connection.take();
                        if let Some((name, arg)) = held {
                            this.as_mut().run_command(name, arg);
                        }
                        this.as_mut().refresh_summary();
                        this.as_mut().refresh_tray();
                    }
                    Outcome::NeedsLogin(message) => {
                        this.as_mut().set_connected(false);
                        this.as_mut().set_needs_login(true);
                        this.as_mut()
                            .set_error(QString::from(message.unwrap_or_default().as_str()));
                    }
                    Outcome::Failed(message) => {
                        this.as_mut().set_connected(false);
                        this.as_mut().set_error(QString::from(message.as_str()));
                    }
                }
            });
        });
    }

    fn publish_servers(mut self: Pin<&mut Self>) {
        let ids: Vec<String> = self
            .rust()
            .list
            .servers
            .iter()
            .map(|s| s.id.clone())
            .collect();
        let count = i32::try_from(ids.len()).unwrap_or(i32::MAX);
        let active = self.rust().list.active.clone();
        self.as_mut().set_server_ids(string_list(ids));
        self.as_mut().set_server_count(count);
        self.as_mut()
            .set_active_server(QString::from(active.as_str()));
        if let Some(server) = self.rust().list.active().cloned() {
            self.as_mut().show_server(&server);
        }
    }

    fn show_server(mut self: Pin<&mut Self>, server: &servers::Server) {
        self.as_mut()
            .set_server_name(QString::from(server.title().as_str()));
        self.as_mut()
            .set_username(QString::from(server.user.as_str()));
        self.as_mut()
            .set_two_addresses(server.addresses().len() > 1);
        if !*self.connected() {
            self.as_mut()
                .set_server_url(QString::from(server.password_key().as_str()));
            self.as_mut().set_away(false);
        }
    }

    fn migrate_single_server_setting(mut self: Pin<&mut Self>) {
        let url = self.server_url().to_string();
        let user = self.username().to_string();
        let saved = self.rust().list_ever_saved;
        if self
            .as_mut()
            .rust_mut()
            .list
            .migrate(saved, &url, &user, servers::new_id())
        {
            self.as_mut().save_list();
        }
    }

    fn save_list(mut self: Pin<&mut Self>) {
        self.as_mut().rust_mut().list_ever_saved = true;
        if let Err(e) = servers::save(&self.rust().list) {
            log::warn!("the server list was not saved: {e}");
        }
        self.as_mut().publish_servers();
    }

    fn disconnect(mut self: Pin<&mut Self>) {
        session::set_current(None);
        self.as_mut().rust_mut().latest_attempt += 1;
        self.as_mut().rust_mut().command_awaiting_connection = None;
        events::close();
        self.as_mut().set_busy(false);
        self.as_mut().set_online(false);
        self.as_mut().set_connected(false);
        self.as_mut().set_needs_login(false);
        self.as_mut().set_error(QString::default());
        self.as_mut().set_away(false);
        self.as_mut().set_version(QString::default());
        self.as_mut().set_config_json(QString::default());
        self.as_mut().set_cameras(QStringList::default());
        self.as_mut().set_labels(QStringList::default());
        self.as_mut().set_chat_available(false);
        self.as_mut().set_descriptions_available(false);
        self.as_mut().set_semantic_search(false);
        self.as_mut().set_unreviewed_alerts(0);
        self.as_mut().set_unreviewed_detections(0);
        self.as_mut().set_new_alerts(0);
        self.as_mut().set_camera_state(empty_object_not_undefined());
        self.as_mut().set_stats(empty_object_not_undefined());
        self.as_mut().set_recent_reviews(empty_list_not_undefined());
        self.as_mut().set_tray_recent(empty_list_not_undefined());
        self.as_mut().rust_mut().config = frigate::Config::default();
        self.as_mut().rust_mut().state = frigate::CameraState::default();
        self.as_mut().rust_mut().recent.clear();
        self.as_mut().rust_mut().severity_last_notified.clear();
    }

    pub fn server_field(&self, id: &QString, field: &QString) -> QString {
        let Some(server) = self.rust().list.get(&id.to_string()) else {
            return QString::default();
        };
        let value = match field.to_string().as_str() {
            "name" => server.name.clone(),
            "title" => server.title(),
            "local" => server.home_address.clone(),
            "remote" => server.away_address.clone(),
            "user" => server.user.clone(),
            "headers" if !server.header_names.is_empty() => session::saved_headers(&server.id),
            _ => String::new(),
        };
        QString::from(value.as_str())
    }

    pub fn host(&self, url: &QString) -> QString {
        QString::from(servers::host(&url.to_string()).as_str())
    }

    pub fn save_server(
        mut self: Pin<&mut Self>,
        id: &QString,
        name: &QString,
        local: &QString,
        remote: &QString,
        user: &QString,
        headers: &QString,
    ) -> QString {
        self.as_mut().migrate_single_server_setting();
        let local = local.to_string();
        if local.trim().is_empty() {
            self.as_mut()
                .set_error(QString::from("Enter the address of your Frigate server."));
            return QString::default();
        }
        let headers = match servers::parse_headers(&headers.to_string()) {
            Ok(h) => h,
            Err(e) => {
                self.as_mut().set_error(QString::from(e.as_str()));
                return QString::default();
            }
        };
        let id = match id.to_string() {
            id if id.is_empty() => servers::new_id(),
            id => id,
        };
        let remote = remote.to_string();
        let server = servers::Server {
            id: id.clone(),
            name: name.to_string().trim().to_owned(),
            home_address: session::normalize_base(&local),
            away_address: if remote.trim().is_empty() {
                String::new()
            } else {
                session::normalize_base(&remote)
            },
            user: user.to_string().trim().to_owned(),
            header_names: headers.iter().map(|(n, _)| n.clone()).collect(),
        };
        let old = self.rust().list.get(&id).cloned();
        let had_headers = old.as_ref().is_some_and(|o| !o.header_names.is_empty());
        if had_headers || !headers.is_empty() {
            if let Err(e) = session::save_headers(&id, &servers::headers_text(&headers)) {
                let message = format!("The headers were not saved in the secret store: {e}");
                self.as_mut().set_error(QString::from(message.as_str()));
                return QString::default();
            }
        }
        if let Some(old) = old {
            carry_password_over(&old, &server);
        }
        let switching = self.rust().list.active != id;
        self.as_mut().rust_mut().list.put(server);
        if switching {
            self.as_mut().disconnect();
            self.as_mut().rust_mut().list.active.clone_from(&id);
        }
        self.as_mut().save_list();
        QString::from(id.as_str())
    }

    pub fn remove_server(mut self: Pin<&mut Self>, id: &QString) {
        let id = id.to_string();
        let was_active = self.rust().list.active == id;
        let Some(gone) = self.as_mut().rust_mut().list.remove(&id) else {
            return;
        };
        session::forget_password(&gone.password_key(), &gone.user);
        if !gone.header_names.is_empty() {
            let _ = session::save_headers(&gone.id, "");
        }
        if was_active {
            self.as_mut().disconnect();
            self.as_mut().set_server_url(QString::default());
            self.as_mut().set_username(QString::default());
            self.as_mut().set_server_name(QString::default());
            self.as_mut().set_two_addresses(false);
        }
        self.as_mut().save_list();
    }

    pub fn switch_server(mut self: Pin<&mut Self>, id: &QString) {
        let id = id.to_string();
        if self.rust().list.get(&id).is_none()
            || (self.rust().list.active == id && (*self.connected() || *self.busy()))
        {
            return;
        }
        self.as_mut().disconnect();
        self.as_mut().rust_mut().list.active = id;
        self.as_mut().save_list();
        self.connect_to_server();
    }

    fn recheck_soon(mut self: Pin<&mut Self>) {
        if !*self.connected() || !*self.two_addresses() {
            return;
        }
        self.as_mut().rust_mut().latest_recheck += 1;
        let due = self.rust().latest_recheck;
        let qt_thread = self.qt_thread();
        std::thread::spawn(move || {
            std::thread::sleep(NETWORK_SETTLES_WITHIN);
            let _ = qt_thread.queue(move |this| {
                if this.rust().latest_recheck == due {
                    this.move_to_address_that_answers();
                }
            });
        });
    }

    fn move_to_address_that_answers(self: Pin<&mut Self>) {
        let (Some(server), Some(current)) =
            (self.rust().list.active().cloned(), session::current())
        else {
            return;
        };
        let attempt = self.rust().latest_attempt;
        let qt_thread = self.qt_thread();
        std::thread::spawn(move || {
            let addresses = server.addresses();
            let chosen = pick_address(&addresses, &server_headers(&server));
            let Some(base) = addresses.get(chosen).cloned() else {
                return;
            };
            if base == current.base {
                return;
            }
            let _ = qt_thread.queue(move |mut this| {
                let still = session::current().is_some_and(|c| Arc::ptr_eq(&c, &current));
                if this.rust().latest_attempt != attempt || !still {
                    return;
                }
                log::info!(
                    "switching to the server's {} address",
                    if chosen > 0 { "away" } else { "home" }
                );
                let moved = current.moved(&base);
                session::set_current(Some(moved.clone()));
                this.as_mut().start_events(moved);
                this.as_mut().set_server_url(QString::from(base.as_str()));
                this.as_mut().set_away(chosen > 0);
            });
        });
    }

    fn start_events(self: Pin<&mut Self>, session: Arc<Session>) {
        let qt_thread = self.qt_thread();
        events::spawn(session, move |event| {
            let _ = qt_thread.queue(move |mut this| match event {
                events::Event::Connected(up) => {
                    this.as_mut().set_online(up);
                    if up {
                        crate::feed::publish(&crate::feed::News::Connected);
                    } else {
                        this.as_mut().recheck_soon();
                    }
                }
                events::Event::Message { topic, payload } => {
                    this.as_mut().handle_event(&topic, &payload);
                }
            });
        });
    }

    pub fn connect_to_server(self: Pin<&mut Self>) {
        self.start_connect(None, false);
    }

    pub fn login(self: Pin<&mut Self>, password: &QString, remember: bool) {
        self.start_connect(Some(password.to_string()), remember);
    }

    pub fn logout(mut self: Pin<&mut Self>, forget: bool) {
        if let Some(s) = session::current() {
            if forget {
                session::forget_password(&s.key, &s.user);
            }
            std::thread::spawn(move || {
                let _ = s.send("GET", "/api/logout", None, &[]);
            });
        }
        session::set_current(None);
        self.as_mut().rust_mut().latest_attempt += 1;
        self.as_mut().rust_mut().command_awaiting_connection = None;
        events::close();
        self.as_mut().set_online(false);
        self.as_mut().set_connected(false);
        self.as_mut().set_needs_login(true);
    }

    fn next_id(mut self: Pin<&mut Self>) -> i32 {
        let id = self.rust().next_id.wrapping_add(1).max(1);
        self.as_mut().rust_mut().next_id = id;
        id
    }

    fn id_and_parts(
        self: Pin<&mut Self>,
        method: &QString,
        path: &QString,
        body: &QString,
    ) -> (i32, String, String, String) {
        let method = method.to_string().to_uppercase();
        (self.next_id(), method, path.to_string(), body.to_string())
    }

    pub fn request(
        mut self: Pin<&mut Self>,
        method: &QString,
        path: &QString,
        body: &QString,
    ) -> i32 {
        let (id, method, path, body) = self.as_mut().id_and_parts(method, path, body);
        let qt_thread = self.qt_thread();
        std::thread::spawn(move || {
            let (status, text) = http(
                &method,
                &path,
                (!body.is_empty()).then_some(body.as_bytes()),
            );
            let _ =
                qt_thread.queue(move |this| this.replied(id, status, QString::from(text.as_str())));
        });
        id
    }

    pub fn stream_request(
        mut self: Pin<&mut Self>,
        method: &QString,
        path: &QString,
        body: &QString,
    ) -> i32 {
        let (id, method, path, body) = self.as_mut().id_and_parts(method, path, body);
        let qt_thread = self.qt_thread();
        std::thread::spawn(move || {
            use std::io::BufRead;
            let reply = |status: i32, text: String| {
                crate::sync::lock(&STREAMS_TO_STOP).remove(&id);
                let _ = qt_thread
                    .queue(move |this| this.replied(id, status, QString::from(text.as_str())));
            };
            let Some(s) = session::current() else {
                return reply(0, "Not connected.".to_owned());
            };
            let body = (!body.is_empty()).then_some(body.as_bytes());
            let wait = Some(session::GENERATIVE_AI_WAIT);
            let mut r = match s.send_waiting(&method, &path, body, &[], wait) {
                Ok(r) => r,
                Err(e) => return reply(0, e.to_string()),
            };
            let status = i32::from(r.status().as_u16());
            if !r.status().is_success() {
                let text = r.body_mut().read_to_string().unwrap_or_default();
                return reply(status, text);
            }
            let reader =
                std::io::BufReader::new(r.body_mut().with_config().limit(u64::MAX).reader());
            for line in reader.lines() {
                if crate::sync::lock(&STREAMS_TO_STOP).contains(&id) {
                    return reply(0, "Stopped.".to_owned());
                }
                let Ok(line) = line else {
                    return reply(0, "The answer was cut off.".to_owned());
                };
                if line.trim().is_empty() {
                    continue;
                }
                let qt = qt_thread.clone();
                let _ = qt.queue(move |this| this.streamed(id, QString::from(line.as_str())));
            }
            reply(status, String::new());
        });
        id
    }

    pub fn share_path(&self, name: &QString) -> QString {
        let dir = share_dir();
        let _ = std::fs::create_dir_all(&dir);
        prune_shared();
        let file = dir.join(safe_file_name(&name.to_string()));
        QString::from(crate::urls::file_url(&file).as_str())
    }

    pub fn cancel_request(&self, id: i32) {
        crate::sync::lock(&STREAMS_TO_STOP).insert(id);
    }

    pub fn download(mut self: Pin<&mut Self>, path: &QString, dest: &QString) -> i32 {
        let id = self.as_mut().next_id();
        let path = path.to_string();
        let dest = dest.to_string();
        let qt_thread = self.qt_thread();
        std::thread::spawn(move || {
            let (ok, text) =
                crate::request_object::download(&path, &dest, |s, dest| s.download(&path, dest));
            let _ =
                qt_thread.queue(move |this| this.downloaded(id, ok, QString::from(text.as_str())));
        });
        id
    }

    pub fn publish(self: Pin<&mut Self>, topic: &QString, payload: &QString) {
        events::publish(&topic.to_string(), &payload.to_string());
    }

    pub fn api_url(&self, path: &QString) -> QUrl {
        let base = session::current().map_or_else(
            || session::normalize_base(&self.server_url().to_string()),
            |s| s.base.clone(),
        );
        QUrl::from(format!("{base}{path}").as_str())
    }

    pub fn media_url(&self, path: &QString) -> QUrl {
        QUrl::from(proxy::media_url(&path.to_string()).as_str())
    }

    pub fn live_url(&self, stream: &QString) -> QUrl {
        QUrl::from(proxy::live_url(&stream.to_string()).as_str())
    }

    pub fn env(&self, name: &QString) -> QString {
        QString::from(std::env::var(name.to_string()).unwrap_or_default().as_str())
    }

    pub fn test_page(&self) -> QStringList {
        let page = std::env::var("PERCH_PAGE").unwrap_or_default();
        if page.is_empty() {
            return QStringList::default();
        }
        let (kind, arg) = page.split_once(':').unwrap_or((&page, ""));
        string_list([kind, arg])
    }

    pub fn file_name(&self, path: &QString) -> QString {
        let path = path.to_string();
        QString::from(path.rsplit('/').next().unwrap_or(&path))
    }

    pub fn started_in_background(&self) -> bool {
        std::env::args().any(|a| a == "--background")
            || instance::started_for().is_some_and(|(name, _)| instance::in_background(&name))
    }

    pub fn autostart(&self) -> bool {
        autostart_file().is_some_and(|f| f.exists())
    }

    pub fn set_autostart(&self, enabled: bool) -> bool {
        let Some(file) = autostart_file() else {
            return false;
        };
        let result = if enabled {
            file.parent()
                .map_or(Ok(()), std::fs::create_dir_all)
                .and_then(|()| std::fs::write(&file, AUTOSTART_ENTRY))
        } else {
            match std::fs::remove_file(&file) {
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
                r => r,
            }
        };
        result.is_ok()
    }

    pub fn license_text(&self) -> QString {
        QString::from(include_str!("../LICENSE"))
    }

    pub fn about_people(&self, author_task: &QString, contributor_task: &QString) -> QVariant {
        to_variant(&crate::about::people(
            &author_task.to_string(),
            &contributor_task.to_string(),
        ))
    }

    pub fn set_tray_state(&self, json: &QString) {
        tray::set_state(json.to_string());
    }

    pub fn set_activation_token(&self, wayland_token: &QString) {
        let token = wayland_token.to_string();
        if !token.is_empty() {
            // SAFETY: not fully: a getenv on another thread can race this, but glibc never frees the old environment.
            unsafe { std::env::set_var(ONLY_WAY_TO_GIVE_QT_A_WAYLAND_TOKEN, token) };
        }
    }
}

pub(crate) fn local_midnight(epoch_seconds: f64) -> f64 {
    let now = cxx_qt_lib::QDateTime::current_date_time();
    let ts = frigate::whole_secs(epoch_seconds);
    let then = now.add_secs(ts - cxx_qt_lib::QDateTime::current_secs_since_epoch());
    let into_day = i64::from(then.time().msecs_since_start_of_day()) / 1000;
    frigate::secs_f64(ts - into_day)
}

const RATE_NOT_KNOWN: f64 = -1.0;
const NO_SUCH_REVIEW: f64 = -1.0;
const DATE_AND_TIME_WITHOUT_OFFSET: usize = "2026-12-18T10:30:00".len();

impl qobject::FrigateClient {
    fn apply_config(mut self: Pin<&mut Self>, text: &str) {
        let config = frigate::Config::parse(text);
        let roles = config.genai_roles();
        self.as_mut().set_cameras(string_list(config.cameras()));
        self.as_mut().set_labels(string_list(config.labels()));
        self.as_mut().set_chat_available(roles.contains("chat"));
        self.as_mut()
            .set_chat_model(QString::from(config.chat_model().as_str()));
        let questions = config.chat_questions();
        let questions = questions
            .iter()
            .map(|(label, camera)| json!({"label": label, "camera": config.camera_name(camera)}))
            .collect();
        self.as_mut()
            .set_chat_questions(to_variant(&Value::Array(questions)));
        self.as_mut()
            .set_descriptions_available(roles.contains("descriptions"));
        self.as_mut().set_semantic_search(config.semantic_search());
        self.as_mut()
            .set_face_recognition(config.face_recognition());
        self.as_mut()
            .set_plate_recognition(config.plate_recognition());
        self.as_mut().rust_mut().config = config;
    }

    fn publish_state(mut self: Pin<&mut Self>) {
        let state = to_variant(&Value::Object(self.rust().state.0.clone()));
        self.as_mut().set_camera_state(state);
    }

    fn handle_event(mut self: Pin<&mut Self>, topic: &str, payload: &str) {
        if topic == "events" {
            crate::live_popup_object::heard(payload);
            return;
        }
        let event = frigate::event(&self.rust().config, topic, payload);
        if self.as_mut().rust_mut().state.apply(&event) {
            self.as_mut().publish_state();
            return;
        }
        match event {
            frigate::Event::Review(update) => {
                frigate::track_review(&mut self.as_mut().rust_mut().recent, &update);
                let recent = to_variant(&Value::Array(self.rust().recent.clone()));
                self.as_mut().set_recent_reviews(recent);
                if update["type"] == "new" || update["type"] == "end" {
                    self.as_mut().refresh_summary_soon();
                }
                if update["type"] != "update" {
                    self.as_mut().refresh_tray_soon();
                }
                preroll::review(&update);
                if update["type"] != "genai" {
                    self.as_mut().maybe_notify(&update);
                }
                crate::feed::publish(&crate::feed::News::Review(&update));
                self.as_mut().review_update(to_variant(&update));
            }
            frigate::Event::Stats(stats) => self.as_mut().set_stats(to_variant(&stats)),
            frigate::Event::Watch(watch) => self.as_mut().watch_triggered(to_variant(&watch)),
            frigate::Event::Description(update) => {
                self.as_mut().description_updated(to_variant(&update));
            }
            _ => {}
        }
    }

    fn maybe_notify(mut self: Pin<&mut Self>, update: &Value) {
        let muted = frigate::muted(&self.muted_cameras().to_string());
        if *self.notifications_paused()
            || !frigate::worth_notifying(
                &model::from_value(update),
                *self.notify_alerts(),
                *self.notify_detections(),
                &muted,
            )
        {
            return;
        }
        let item = update["after"].clone();
        let (Some(id), Some(severity)) = (item["id"].as_str(), item["severity"].as_str()) else {
            return;
        };
        let previous = self
            .as_mut()
            .rust_mut()
            .severity_last_notified
            .insert(id.to_owned(), severity.to_owned());
        if previous.as_deref() == Some(severity) {
            return;
        }
        self.announce_item(item);
    }

    pub fn announce(&self, item: &QVariant) {
        self.announce_item(from_variant(item));
    }

    fn announce_item(&self, item: Value) {
        let qt_thread = self.qt_thread();
        std::thread::spawn(move || {
            std::thread::sleep(FRIGATE_WRITES_PICTURES_WITHIN);
            let thumb = cached_thumbnail_url(&item).unwrap_or_default();
            let image = crate::popup::picture(&item).unwrap_or_else(|| thumb.clone());
            let _ = qt_thread.queue(move |this| {
                this.notify_review(
                    to_variant(&item),
                    QString::from(image.as_str()),
                    QString::from(thumb.as_str()),
                );
            });
        });
    }

    pub fn refresh_tray(self: Pin<&mut Self>) {
        let qt_thread = self.qt_thread();
        std::thread::spawn(move || {
            let after = cxx_qt_lib::QDateTime::current_secs_since_epoch() - 86400;
            let (status, text) = http("GET", &format!("/api/review?limit=40&after={after}"), None);
            let Ok(Value::Array(items)) = serde_json::from_str::<Value>(&text) else {
                return;
            };
            if !success(status) {
                return;
            }
            let thumbs: Vec<String> = items
                .iter()
                .map(|r| cached_thumbnail_url(r).unwrap_or_default())
                .collect();
            let _ = qt_thread.queue(move |mut this| {
                let tray: Vec<Value> = items
                    .iter()
                    .zip(&thumbs)
                    .map(|(r, thumb)| this.tray_value(r, thumb))
                    .collect();
                this.as_mut()
                    .set_tray_recent(to_variant(&Value::Array(tray)));
            });
        });
    }

    fn refresh_tray_soon(mut self: Pin<&mut Self>) {
        self.as_mut().rust_mut().latest_tray_refresh += 1;
        let due = self.rust().latest_tray_refresh;
        let qt_thread = self.qt_thread();
        std::thread::spawn(move || {
            std::thread::sleep(std::time::Duration::from_secs(2));
            let _ = qt_thread.queue(move |this| {
                if this.rust().latest_tray_refresh == due {
                    this.refresh_tray();
                }
            });
        });
    }

    fn tray_value(&self, review: &Value, thumb: &str) -> Value {
        let review: model::Review = model::from_value(review);
        let review = &review;
        let camera = review.camera.as_str();
        let now = frigate::secs_f64(cxx_qt_lib::QDateTime::current_secs_since_epoch());
        let clip = proxy::media_url(&frigate::review_clip_path(review, now));
        frigate::tray_item(
            review,
            &self.rust().config.camera_name(camera),
            &self.motion_text().to_string(),
            thumb,
            &clip,
        )
    }

    pub fn tray_item(&self, review: &QVariant, thumb: &QString) -> QVariant {
        to_variant(&self.tray_value(&from_variant(review), &thumb.to_string()))
    }

    pub fn dismiss_notifications(
        self: Pin<&mut Self>,
        notifications: &QVariant,
        newest_shown_ms: &QString,
    ) -> QVariant {
        let dismissal = tray::dismiss(
            frigate::items(&from_variant(notifications)),
            &newest_shown_ms.to_string(),
        );
        self.mark_reviewed(&string_list(dismissal.to_review));
        to_variant(&Value::Array(dismissal.kept))
    }

    pub fn tray_cameras(&self, cameras: &QStringList, quality: &QString) -> QVariant {
        let quality = quality.to_string();
        let config = &self.rust().config;
        let cameras = cameras
            .iter()
            .map(|c| {
                let c = c.to_string();
                let in_a_grid = proxy::live_url(&config.live_stream_for(&c, &quality, false));
                let on_its_own = proxy::live_url(&config.live_stream_for(&c, &quality, true));
                serde_json::json!({"name": c, "title": config.camera_name(&c), "live": in_a_grid, "main": on_its_own,
                    "aspect": config.aspect(&c)})
            })
            .collect();
        to_variant(&Value::Array(cameras))
    }

    pub fn zones_for(&self, camera: &QString) -> QStringList {
        string_list(self.rust().config.zones(&camera.to_string()))
    }

    pub fn camera_name(&self, camera: &QString) -> QString {
        QString::from(self.rust().config.camera_name(&camera.to_string()).as_str())
    }

    pub fn label_name(&self, label: &QString) -> QString {
        QString::from(frigate::label_name(&label.to_string()).as_str())
    }

    pub fn camera_names(&self, cameras: &QStringList) -> QStringList {
        string_list(
            cameras
                .iter()
                .map(|c| self.rust().config.camera_name(&c.to_string())),
        )
    }

    pub fn label_names(&self, labels: &QStringList) -> QStringList {
        string_list(labels.iter().map(|l| frigate::label_name(&l.to_string())))
    }

    pub fn label_names_text(&self, labels: &QStringList) -> QString {
        let names: Vec<String> = labels
            .iter()
            .map(|l| frigate::label_name(&l.to_string()))
            .collect();
        QString::from(names.join(", ").as_str())
    }

    pub fn label_icon(&self, label: &QString) -> QString {
        QString::from(frigate::label_icon(&label.to_string()))
    }

    pub fn labels_text(&self, item: &QVariant) -> QString {
        QString::from(frigate::labels_text(&model::from_value(&from_variant(item))).as_str())
    }

    pub fn file_path(&self, disk_path: &QString) -> QString {
        QString::from(frigate::file_path(&disk_path.to_string()).as_str())
    }

    pub fn query(&self, params: &QVariant) -> QString {
        QString::from(frigate::query(&from_variant(params)).as_str())
    }

    pub fn image(&self, path: &QString) -> QUrl {
        if path.is_empty() {
            QUrl::default()
        } else {
            self.media_url(path)
        }
    }

    pub fn camera_aspect(&self, camera: &QString) -> f64 {
        self.rust().config.aspect(&camera.to_string())
    }

    pub fn detect_size(&self, camera: &QString) -> QString {
        QString::from(&self.rust().config.detect_size(&camera.to_string()))
    }

    pub fn detect_fps(&self, camera: &QString) -> i32 {
        i32::try_from(self.rust().config.detect_fps(&camera.to_string())).unwrap_or(0)
    }

    pub fn camera_rate(&self, bound_stats: &QVariant, camera: &QString, rate: &QString) -> f64 {
        from_variant(bound_stats)["cameras"][camera.to_string()][rate.to_string()]
            .as_f64()
            .map_or(RATE_NOT_KNOWN, |r| (r * 10.0).round() / 10.0)
    }

    pub fn camera_connection(&self, bound_stats: &QVariant, camera: &QString) -> QString {
        let live = Value::Object(self.rust().state.0.clone());
        let cameras = health::Cameras::new(&Value::Null, &live);
        let stats = from_variant(bound_stats);
        QString::from(health::connection(&cameras, &camera.to_string(), &stats))
    }

    pub fn camera_live_urls(
        &self,
        camera: &QString,
        quality: &QString,
        large: bool,
    ) -> QStringList {
        let mut urls = QStringList::default();
        for stream in
            self.rust()
                .config
                .live_streams_for(&camera.to_string(), &quality.to_string(), large)
        {
            urls.append(QString::from(proxy::live_url(&stream).as_str()));
        }
        urls
    }

    pub fn live_stream_names(&self, camera: &QString) -> QString {
        let streams = self
            .rust()
            .config
            .live_streams_for(&camera.to_string(), "main", true);
        QString::from(streams.join("\n").as_str())
    }

    pub fn set_video_codecs(&self, h264: bool, h265: bool) {
        proxy::set_video_codecs(h264, h265);
        crate::decoding::use_few_threads_per_video();
    }

    pub fn live_unplayable(&self, url: &QUrl) -> bool {
        proxy::unplayable(&url.to_string())
    }

    pub fn last_picture(&self, camera: &QString) -> QUrl {
        tray::last_picture(&camera.to_string())
            .map_or_else(QUrl::default, |(url, _)| QUrl::from(url.as_str()))
    }

    pub fn last_picture_time(&self, camera: &QString) -> f64 {
        #[allow(clippy::cast_precision_loss)]
        tray::last_picture(&camera.to_string()).map_or(0.0, |(_, time)| time as f64)
    }

    pub fn live_problem(&self, url: &QUrl) -> QString {
        QString::from(proxy::problem(&url.to_string()).as_str())
    }

    pub fn recording_sources(&self, camera: &QString, start: f64, end: f64) -> QStringList {
        string_list(
            frigate::recording_paths(&camera.to_string(), start, end).map(|p| proxy::media_url(&p)),
        )
    }

    pub fn has_ptz(&self, camera: &QString) -> bool {
        self.rust().config.has_ptz(&camera.to_string())
    }

    pub fn camera_feature(
        &self,
        bound_state: &QVariant,
        camera: &QString,
        feature: &QString,
    ) -> bool {
        let feature = feature.to_string();
        from_variant(bound_state)[camera.to_string()]["config"][frigate::state_key(&feature)]
            .as_bool()
            .unwrap_or(false)
    }

    fn show_feature(mut self: Pin<&mut Self>, camera: &str, key: &str, on: bool) {
        self.as_mut().rust_mut().state.set_feature(camera, key, on);
        self.publish_state();
    }

    pub fn set_feature(mut self: Pin<&mut Self>, camera: &QString, feature: &QString, on: bool) {
        let (camera, feature) = (camera.to_string(), feature.to_string());
        let key = frigate::state_key(&feature).to_owned();
        self.as_mut().show_feature(&camera, &key, on);
        let qt_thread = self.qt_thread();
        std::thread::spawn(move || {
            let path = format!("/api/camera/{camera}/set/{feature}");
            let body = serde_json::json!({"value": if on { "ON" } else { "OFF" }});
            let (status, text) = http_json("PUT", &path, &body);
            if success(status) {
                return;
            }
            let _ = qt_thread.queue(move |mut this| {
                let as_it_was = !on;
                this.as_mut().show_feature(&camera, &key, as_it_was);
                let message = format!(
                    "Could not change {feature}: {}",
                    frigate::error_message(&text)
                );
                this.as_mut().error_raised(QString::from(message.as_str()));
            });
        });
    }

    pub fn set_alerts_since(mut self: Pin<&mut Self>, value: f64) {
        let before = self.rust().alerts_since;
        if before.total_cmp(&value).is_eq() {
            return;
        }
        self.as_mut().rust_mut().alerts_since = value;
        self.as_mut().alerts_since_changed();
        let none_new_once_looked_at = 0;
        self.as_mut().set_new_alerts(none_new_once_looked_at);
        if before <= 0.0 && self.connected {
            self.refresh_summary();
        }
    }

    pub fn refresh_summary(self: Pin<&mut Self>) {
        let qt_thread = self.qt_thread();
        let since = self.rust().alerts_since;
        std::thread::spawn(move || {
            if since > 0.0 {
                let path = format!("/api/review?severity=alert&reviewed=0&limit=100&after={since}");
                let (status, text) = http("GET", &path, None);
                if let (true, Ok(items)) = (success(status), serde_json::from_str::<Value>(&text)) {
                    let count = frigate::alerts_since(&model::reviews(&items), since);
                    let _ = qt_thread.queue(move |mut this| {
                        if this.rust().alerts_since.total_cmp(&since).is_eq() {
                            this.as_mut()
                                .set_new_alerts(i32::try_from(count).unwrap_or(i32::MAX));
                        }
                    });
                }
            }
            let (status, text) = http("GET", "/api/review/summary", None);
            let counts = serde_json::from_str::<Value>(&text)
                .ok()
                .filter(|_| success(status))
                .and_then(|v| frigate::unreviewed(&v));
            if let Some((alerts, detections)) = counts {
                let _ = qt_thread.queue(move |mut this| {
                    this.as_mut()
                        .set_unreviewed_alerts(i32::try_from(alerts).unwrap_or(i32::MAX));
                    this.as_mut()
                        .set_unreviewed_detections(i32::try_from(detections).unwrap_or(i32::MAX));
                });
            }
        });
    }

    fn refresh_summary_soon(mut self: Pin<&mut Self>) {
        self.as_mut().rust_mut().latest_summary_refresh += 1;
        let due = self.rust().latest_summary_refresh;
        let qt_thread = self.qt_thread();
        std::thread::spawn(move || {
            std::thread::sleep(FRIGATE_COUNTS_REVIEWS_WITHIN);
            let _ = qt_thread.queue(move |this| {
                if this.rust().latest_summary_refresh == due {
                    this.refresh_summary();
                }
            });
        });
    }

    pub fn mark_reviewed(self: Pin<&mut Self>, ids: &QStringList) {
        let ids: Vec<String> = ids.iter().map(std::string::ToString::to_string).collect();
        if ids.is_empty() {
            return;
        }
        let qt_thread = self.qt_thread();
        std::thread::spawn(move || {
            let body = serde_json::json!({"ids": ids, "reviewed": true});
            http_json("POST", "/api/reviews/viewed", &body);
            let _ = qt_thread.queue(|mut this| {
                this.as_mut().refresh_summary();
                this.refresh_tray();
            });
        });
    }

    pub fn review_rows(&self, items: &QVariant) -> QVariant {
        let config = &self.rust().config;
        let motion = self.motion_text().to_string();
        let rows = frigate::items(&from_variant(items))
            .iter()
            .map(|item| frigate::review_row(config, item, &motion))
            .collect();
        to_variant(&Value::Array(rows))
    }

    pub fn label_rows(&self, events: &QVariant) -> QVariant {
        let rows = frigate::label_rows(&self.rust().config, &from_variant(events));
        to_variant(&Value::Array(rows))
    }

    pub fn review_matches(
        &self,
        item: &QVariant,
        severity: &QString,
        camera: &QString,
        label: &QString,
        zone: &QString,
    ) -> bool {
        frigate::review_matches(
            &model::from_value(&from_variant(item)),
            model::from_value(&Value::String(severity.to_string())),
            &camera.to_string(),
            &label.to_string(),
            &zone.to_string(),
        )
    }

    pub fn unreviewed_ids(&self, items: &QVariant) -> QStringList {
        string_list(frigate::unreviewed_ids(&model::reviews(&from_variant(
            items,
        ))))
    }

    pub fn filter_by(&self, list: &QVariant, key: &QString, value: &QString) -> QVariant {
        let (key, value) = (key.to_string(), value.to_string());
        let items = frigate::items(&from_variant(list))
            .into_iter()
            .filter(|i| i[key.as_str()] == value.as_str())
            .collect();
        to_variant(&Value::Array(items))
    }

    pub fn next_review_start(&self, reviews: &QVariant, position: f64, direction: i32) -> f64 {
        frigate::next_review_start(&model::reviews(&from_variant(reviews)), position, direction)
            .unwrap_or(NO_SUCH_REVIEW)
    }

    pub fn sub_label(&self, event: &QVariant) -> QString {
        QString::from(frigate::sub_label(&from_variant(event)).as_str())
    }

    pub fn plate(&self, event: &QVariant) -> QString {
        QString::from(frigate::plate(&from_variant(event)).as_str())
    }

    pub fn event_score(&self, event: &QVariant) -> f64 {
        frigate::event_score(&from_variant(event))
    }

    pub fn event_duration(&self, event: &QVariant) -> f64 {
        frigate::event_duration(&from_variant(event))
    }

    pub fn texts(&self, list: &QVariant) -> QStringList {
        string_list(frigate::texts(&from_variant(list)))
    }

    pub fn local_midnight(&self, epoch_seconds: f64) -> f64 {
        local_midnight(epoch_seconds)
    }

    pub fn sort_by(&self, list: &QVariant, key: &QString, descending: bool) -> QVariant {
        let mut items = frigate::items(&from_variant(list));
        frigate::sort_by(&mut items, &key.to_string(), descending);
        to_variant(&Value::Array(items))
    }

    pub fn any_of(&self, list: &QVariant, key: &QString) -> bool {
        let key = key.to_string();
        frigate::items(&from_variant(list))
            .iter()
            .any(|i| frigate::truthy(&i[key.as_str()]))
    }

    pub fn wrap_each(&self, list: &QVariant, role: &QString) -> QVariant {
        let role = role.to_string();
        let items = frigate::items(&from_variant(list))
            .into_iter()
            .map(|i| serde_json::json!({ role.as_str(): i }))
            .collect();
        to_variant(&Value::Array(items))
    }

    pub fn parse_local_time(&self, text: &QString) -> f64 {
        let iso = text.to_string().trim().replacen(' ', "T", 1);
        cxx_qt_lib::QDateTime::from_string(
            &QString::from(iso.as_str()),
            cxx_qt_lib::DateFormat::ISODate,
        )
        .filter(cxx_qt_lib::QDateTime::is_valid)
        .map_or(f64::NAN, |d| frigate::secs_f64(d.to_secs_since_epoch()))
    }

    pub fn format_local_time(&self, epoch_seconds: f64) -> QString {
        let now = cxx_qt_lib::QDateTime::current_date_time();
        let then = now.add_secs(
            frigate::whole_secs(epoch_seconds) - cxx_qt_lib::QDateTime::current_secs_since_epoch(),
        );
        let iso = then
            .format_enum(cxx_qt_lib::DateFormat::ISODate)
            .to_string();
        QString::from(
            iso.get(..DATE_AND_TIME_WITHOUT_OFFSET)
                .unwrap_or(&iso)
                .replacen('T', " ", 1)
                .as_str(),
        )
    }

    pub fn days_ago(&self, epoch_seconds: f64) -> i64 {
        let now = cxx_qt_lib::QDateTime::current_date_time();
        let then = now.add_secs(
            frigate::whole_secs(epoch_seconds) - cxx_qt_lib::QDateTime::current_secs_since_epoch(),
        );
        then.date().days_to(now.date())
    }

    pub fn is_camera_muted(&self, muted_setting: &QString, camera: &QString) -> bool {
        frigate::muted(&muted_setting.to_string()).contains(&camera.to_string())
    }

    pub fn with_camera_muted(
        &self,
        muted_setting: &QString,
        camera: &QString,
        on: bool,
    ) -> QString {
        QString::from(
            frigate::with_muted(&muted_setting.to_string(), &camera.to_string(), on).as_str(),
        )
    }

    pub fn password_store_available(&self) -> bool {
        desktop::password_store()
    }

    pub fn desktop_keeps_popups_on_top(&self) -> bool {
        desktop::keeps_popups_on_top()
    }

    pub fn krunner_available(&self) -> bool {
        desktop::krunner()
    }

    pub fn system_settings_available(&self) -> bool {
        desktop::system_settings()
    }

    pub fn plasma_parts_overriding_the_installed(&self) -> QStringList {
        string_list(
            desktop::plasma_parts_overriding_the_installed()
                .iter()
                .map(|part| part.display().to_string()),
        )
    }

    pub fn folder_holding(&self, path: &QString) -> QUrl {
        let path = PathBuf::from(path.to_string());
        let folder = path.parent().unwrap_or(&path);
        QUrl::from(&QString::from(&crate::urls::file_url(folder)))
    }

    pub fn lock_screen_available(&self) -> bool {
        lock::available()
    }

    pub fn lock_screen_cameras(
        &self,
        chosen_setting: &QString,
        cameras: &QStringList,
    ) -> QStringList {
        let cameras: Vec<String> = cameras.iter().map(ToString::to_string).collect();
        string_list(lock::chosen(
            &chosen_setting.to_string(),
            &self.rust().active_server.to_string(),
            &cameras,
        ))
    }

    pub fn on_lock_screen(&self, chosen_setting: &QString, camera: &QString) -> bool {
        let server = self.rust().active_server.to_string();
        !lock::chosen(&chosen_setting.to_string(), &server, &[camera.to_string()]).is_empty()
    }

    pub fn with_on_lock_screen(
        &self,
        chosen_setting: &QString,
        camera: &QString,
        on: bool,
    ) -> QString {
        let entry = format!("{}/{camera}", self.rust().active_server);
        QString::from(frigate::with_muted(&chosen_setting.to_string(), &entry, on).as_str())
    }

    pub fn allow_on_lock_screen(&self, cameras: &QStringList) {
        lock::allow(cameras.iter().map(ToString::to_string).collect());
    }

    pub fn label_colour(&self, colours_setting: &QString, label: &QString) -> QColor {
        let hex = movement::colour(&colours_setting.to_string(), &label.to_string());
        QColor::try_from(hex.as_str()).unwrap_or_default()
    }

    pub fn label_colour_chosen(&self, colours_setting: &QString, label: &QString) -> bool {
        movement::chosen_colours(&colours_setting.to_string()).contains_key(&label.to_string())
    }

    pub fn with_label_colour(
        &self,
        colours_setting: &QString,
        label: &QString,
        colour: &QString,
    ) -> QString {
        let s = movement::with_colour(
            &colours_setting.to_string(),
            &label.to_string(),
            &colour.to_string(),
        );
        QString::from(s.as_str())
    }
}

fn cached_thumbnail_url(review: &Value) -> Option<String> {
    let path = frigate::file_path(review["thumb_path"].as_str().filter(|p| !p.is_empty())?);
    let dest = crate::request_object::cache_file(&path);
    if !dest.exists() {
        session::current()?.download(&path, &dest).ok()?;
    }
    Some(crate::urls::file_url(&dest))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn safe_file_names_are_never_hidden_nor_empty() {
        assert_eq!(safe_file_name("Front door 1.2.mp4"), "Front door 1.2.mp4");
        assert_eq!(safe_file_name("a/b:c"), "a_b_c");
        assert_eq!(safe_file_name("..hidden"), "hidden");
        assert_eq!(safe_file_name(".."), "perch");
        assert_eq!(safe_file_name(""), "perch");
    }
}
