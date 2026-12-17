//! `FrigateClient`, the one QML element that talks to Frigate: connecting
//! and logging in, a generic authenticated `request`, downloads, URLs the
//! media player can open, and the event socket's messages as a signal.
//! Network calls run on background threads; results are queued back to the
//! Qt thread.

// cxx-qt's bridge needs `unsafe extern "C++"` and generates unsafe FFI glue,
// and it takes no attribute on the bridge module, so the crate's
// `unsafe_code = "deny"` is lifted for this file only.
#![allow(unsafe_code, clippy::multiple_unsafe_ops_per_block)]

#[cxx_qt::bridge]
pub mod qobject {
    unsafe extern "C++" {
        include!("cxx-qt-lib/qstring.h");
        type QString = cxx_qt_lib::QString;
        include!("cxx-qt-lib/qurl.h");
        type QUrl = cxx_qt_lib::QUrl;
    }

    extern "RustQt" {
        #[qobject]
        #[qml_element]
        #[qproperty(QString, server_url, cxx_name = "serverUrl")]
        #[qproperty(QString, username)]
        #[qproperty(QString, version)]
        #[qproperty(QString, error)]
        #[qproperty(bool, busy)]
        #[qproperty(bool, connected)]
        /// Frigate asked for a login and no saved password worked.
        #[qproperty(bool, needs_login, cxx_name = "needsLogin")]
        /// The event socket is open.
        #[qproperty(bool, online)]
        /// Frigate's `/api/config`, as JSON.
        #[qproperty(QString, config_json, cxx_name = "configJson")]
        type FrigateClient = super::FrigateClientRust;

        /// Connect to `serverUrl`, logging in with the password saved for
        /// `username` if Frigate asks for one.
        #[qinvokable]
        #[cxx_name = "connectToServer"]
        fn connect_to_server(self: Pin<&mut Self>);

        /// Log in as `username` and connect; `remember` saves the password
        /// in the desktop's secret store (KWallet).
        #[qinvokable]
        fn login(self: Pin<&mut Self>, password: &QString, remember: bool);

        /// Disconnect; `forget` also deletes the saved password.
        #[qinvokable]
        fn logout(self: Pin<&mut Self>, forget: bool);

        /// Send `method` to `path` (with its query) on Frigate, with an
        /// optional JSON body. Answers with `replied(id, status, body)`;
        /// status 0 means the request never got an answer.
        #[qinvokable]
        fn request(self: Pin<&mut Self>, method: &QString, path: &QString, body: &QString) -> i32;

        /// Like `request`, for a response that comes a line at a time
        /// (Frigate's chat streams newline-delimited JSON), or that may take
        /// minutes to start (generative AI): each line is a
        /// `streamed(id, line)` as it arrives, then `replied(id, status, "")`
        /// at the end. A refused request replies with its body, as `request`
        /// does, and no lines.
        #[qinvokable]
        #[cxx_name = "streamRequest"]
        fn stream_request(
            self: Pin<&mut Self>,
            method: &QString,
            path: &QString,
            body: &QString,
        ) -> i32;

        /// A local file for something to share, named `name` (made safe),
        /// in the cache's share folder, as a file:// URL for `download`.
        /// Files shared over a day ago are cleared out.
        #[qinvokable]
        #[cxx_name = "sharePath"]
        fn share_path(&self, name: &QString) -> QString;

        /// Stop a `streamRequest` at its next line; it replies with status 0.
        #[qinvokable]
        #[cxx_name = "cancelRequest"]
        fn cancel_request(&self, id: i32);

        /// Save `path` to the local file `dest`, or to the cache when it is
        /// empty. Answers with `downloaded(id, ok, fileUrl or error)`.
        #[qinvokable]
        fn download(self: Pin<&mut Self>, path: &QString, dest: &QString) -> i32;

        /// Publish to Frigate's event socket (e.g. `onConnect`).
        #[qinvokable]
        fn publish(self: Pin<&mut Self>, topic: &QString, payload: &QString);

        /// A URL for QML images: straight to Frigate (the QML network access
        /// manager adds the token).
        #[qinvokable]
        #[cxx_name = "apiUrl"]
        fn api_url(&self, path: &QString) -> QUrl;

        /// A URL the media player can open for a Frigate path, through the
        /// loopback proxy.
        #[qinvokable]
        #[cxx_name = "mediaUrl"]
        fn media_url(&self, path: &QString) -> QUrl;

        /// A go2rtc stream's live video, as an endless MP4 through the proxy.
        #[qinvokable]
        #[cxx_name = "liveUrl"]
        fn live_url(&self, stream: &QString) -> QUrl;

        /// An environment variable, for test hooks.
        #[qinvokable]
        fn env(&self, name: &QString) -> QString;

        /// Started by the session at login (`--background`): stay in the tray.
        #[qinvokable]
        #[cxx_name = "startedInBackground"]
        fn started_in_background(&self) -> bool;

        /// Whether perch starts when the user logs in.
        #[qinvokable]
        fn autostart(&self) -> bool;

        #[qinvokable]
        #[cxx_name = "setAutostart"]
        fn set_autostart(&self, enabled: bool) -> bool;

        /// Hand a Wayland activation token (from a notification or another
        /// launch) to Qt, so the next window activation is allowed.
        #[qinvokable]
        #[cxx_name = "setActivationToken"]
        fn set_activation_token(&self, token: &QString);

        /// The GPL's full text, for the About page.
        #[qinvokable]
        #[cxx_name = "licenseText"]
        fn license_text(&self) -> QString;

        /// What the Plasma tray applet shows (see `perch --tray-status`), as
        /// JSON: connection, cameras, unreviewed alerts, recent reviews.
        #[qinvokable]
        #[cxx_name = "setTrayState"]
        fn set_tray_state(&self, json: &QString);

        #[qsignal]
        fn replied(self: Pin<&mut Self>, id: i32, status: i32, body: QString);

        #[qsignal]
        fn streamed(self: Pin<&mut Self>, id: i32, line: QString);

        #[qsignal]
        fn downloaded(self: Pin<&mut Self>, id: i32, ok: bool, result: QString);

        /// A message from Frigate's event socket.
        #[qsignal]
        #[cxx_name = "eventReceived"]
        fn event_received(self: Pin<&mut Self>, topic: QString, payload: QString);

        /// Another copy of the app was started: show the window.
        #[qsignal]
        #[cxx_name = "activationRequested"]
        fn activation_requested(self: Pin<&mut Self>, token: QString);

        /// The tray applet asked for its status: it is in the panel.
        #[qsignal]
        #[cxx_name = "trayPolled"]
        fn tray_polled(self: Pin<&mut Self>);

        /// An action from the tray applet: one of instance::COMMANDS.
        #[qsignal]
        #[cxx_name = "trayCommand"]
        fn tray_command(self: Pin<&mut Self>, name: QString, arg: QString);
    }

    impl cxx_qt::Threading for FrigateClient {}
    impl cxx_qt::Initialize for FrigateClient {}
}

use crate::{events, instance, proxy, session, tray};
use core::pin::Pin;
use cxx_qt::{CxxQtType, Threading};
use cxx_qt_lib::{QString, QUrl};
use session::Session;
use std::path::PathBuf;
use std::sync::Arc;

/// Streamed requests asked to stop (`cancelRequest`).
static CANCELLED: std::sync::Mutex<std::collections::BTreeSet<i32>> =
    std::sync::Mutex::new(std::collections::BTreeSet::new());

#[derive(Default)]
pub struct FrigateClientRust {
    server_url: QString,
    username: QString,
    version: QString,
    error: QString,
    busy: bool,
    connected: bool,
    needs_login: bool,
    online: bool,
    config_json: QString,
    /// Bumped by each connection attempt, so a slower, older one that
    /// finishes later cannot undo a newer one.
    attempt: u64,
    next_id: i32,
    outbox: Option<events::Outbox>,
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

fn connect(base: &str, user: &str, password: Option<&str>) -> Outcome {
    let s = Session::new(base, user);
    if let Some(pw) = password {
        match s.login(pw) {
            Ok(()) => {}
            Err(e) if e.is::<session::Unauthorized>() => {
                return Outcome::NeedsLogin(Some("Wrong username or password.".into()))
            }
            Err(e) => return Outcome::Failed(format!("Could not log in: {e}")),
        }
    }
    // Without a token this works on Frigate's unauthenticated port; on the
    // authenticated one, `send` logs in with a saved password if there is one.
    let get = |path: &str| -> Result<(u16, String), session::BoxError> {
        let mut r = s.send("GET", path, None, &[])?;
        Ok((r.status().as_u16(), r.body_mut().read_to_string()?))
    };
    match get("/api/config") {
        Ok((200, config)) => {
            let version = match get("/api/version") {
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

fn autostart_dir() -> Option<PathBuf> {
    let config = std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".config")))?;
    Some(config.join("autostart"))
}

fn autostart_file() -> Option<PathBuf> {
    Some(autostart_dir()?.join("dev.johnmerchant.Perch.desktop"))
}

const AUTOSTART_ENTRY: &str = "[Desktop Entry]\nType=Application\nName=Perch\n\
    Exec=perch --background\nIcon=dev.johnmerchant.Perch\nX-GNOME-Autostart-enabled=true\n\
    NoDisplay=true\n";

/// Perch 0.1.0 was org.perch.Perch: an autostart entry it made is replaced
/// by one under the current name, so starting at login keeps working.
pub fn migrate_autostart() {
    let (Some(dir), Some(file)) = (autostart_dir(), autostart_file()) else {
        return;
    };
    let old = dir.join("org.perch.Perch.desktop");
    if old.exists() && std::fs::write(&file, AUTOSTART_ENTRY).is_ok() {
        let _ = std::fs::remove_file(old);
    }
}

pub fn cache_dir() -> PathBuf {
    std::env::var_os("XDG_CACHE_HOME")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".cache")))
        .unwrap_or_else(std::env::temp_dir)
        .join("perch")
}

/// Drop cached files (notification images) older than a day.
fn prune_cache() {
    let Ok(entries) = std::fs::read_dir(cache_dir()) else {
        return;
    };
    let day = std::time::Duration::from_secs(24 * 3600);
    for e in entries.flatten() {
        let old = e
            .metadata()
            .and_then(|m| m.modified())
            .ok()
            .and_then(|t| t.elapsed().ok())
            .is_some_and(|age| age > day);
        if old {
            let _ = std::fs::remove_file(e.path());
        }
    }
}

impl cxx_qt::Initialize for qobject::FrigateClient {
    fn initialize(self: Pin<&mut Self>) {
        proxy::start();
        std::thread::spawn(prune_cache);
        let qt_thread = self.qt_thread();
        instance::listen(move |request| match request {
            instance::Request::Activate(token) => {
                let _ = qt_thread
                    .queue(move |this| this.activation_requested(QString::from(token.as_str())));
                None
            }
            instance::Request::Status { expanded } => {
                let _ = qt_thread.queue(|this| this.tray_polled());
                Some(tray::status(expanded))
            }
            instance::Request::Command(name, arg) => {
                let _ = qt_thread.queue(move |this| {
                    this.tray_command(QString::from(name.as_str()), QString::from(arg.as_str()))
                });
                Some(String::new())
            }
        });
    }
}

impl qobject::FrigateClient {
    fn start_connect(mut self: Pin<&mut Self>, password: Option<String>, remember: bool) {
        let base = self.server_url().to_string();
        if base.trim().is_empty() {
            self.as_mut()
                .set_error(QString::from("Enter the address of your Frigate server."));
            return;
        }
        let user = self.username().to_string();
        self.as_mut().rust_mut().attempt += 1;
        let attempt = self.rust().attempt;
        self.as_mut().set_busy(true);
        self.as_mut().set_error(QString::default());
        let qt_thread = self.qt_thread();
        std::thread::spawn(move || {
            let outcome = connect(&base, &user, password.as_deref());
            let mut keyring_error = None;
            if let (Outcome::Connected { .. }, Some(pw), true) = (&outcome, &password, remember) {
                if let Err(e) = session::save_password(&base, &user, pw) {
                    keyring_error = Some(format!("Logged in, but the password was not saved: {e}"));
                }
            }
            let _ = qt_thread.queue(move |mut this| {
                if this.rust().attempt != attempt {
                    return;
                }
                this.as_mut().set_busy(false);
                match outcome {
                    Outcome::Connected {
                        session,
                        version,
                        config,
                    } => {
                        session::set_current(Some(session.clone()));
                        this.as_mut().start_events(session);
                        this.as_mut().set_version(QString::from(version.as_str()));
                        this.as_mut()
                            .set_config_json(QString::from(config.as_str()));
                        this.as_mut().set_needs_login(false);
                        if let Some(e) = keyring_error {
                            this.as_mut().set_error(QString::from(e.as_str()));
                        }
                        this.as_mut().set_connected(true);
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

    fn start_events(mut self: Pin<&mut Self>, session: Arc<Session>) {
        let qt_thread = self.qt_thread();
        let outbox = events::spawn(session, move |event| {
            let _ = qt_thread.queue(move |mut this| match event {
                events::Event::Connected(up) => this.as_mut().set_online(up),
                events::Event::Message { topic, payload } => this.as_mut().event_received(
                    QString::from(topic.as_str()),
                    QString::from(payload.as_str()),
                ),
            });
        });
        self.as_mut().rust_mut().outbox = Some(outbox);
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
                session::forget_password(&s.base, &s.user);
            }
            std::thread::spawn(move || {
                let _ = s.send("GET", "/api/logout", None, &[]);
            });
        }
        session::set_current(None);
        self.as_mut().rust_mut().attempt += 1;
        self.as_mut().rust_mut().outbox = None;
        self.as_mut().set_online(false);
        self.as_mut().set_connected(false);
        self.as_mut().set_needs_login(true);
    }

    fn next_id(mut self: Pin<&mut Self>) -> i32 {
        let id = self.rust().next_id.wrapping_add(1).max(1);
        self.as_mut().rust_mut().next_id = id;
        id
    }

    pub fn request(
        mut self: Pin<&mut Self>,
        method: &QString,
        path: &QString,
        body: &QString,
    ) -> i32 {
        let id = self.as_mut().next_id();
        let method = method.to_string().to_uppercase();
        let path = path.to_string();
        let body = body.to_string();
        let qt_thread = self.qt_thread();
        std::thread::spawn(move || {
            let (status, text) = match session::current() {
                None => (0, "Not connected.".to_owned()),
                Some(s) => {
                    let body = (!body.is_empty()).then_some(body.as_bytes());
                    match s.send(&method, &path, body, &[]) {
                        Ok(mut r) => {
                            let status = r.status().as_u16() as i32;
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
            };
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
        let id = self.as_mut().next_id();
        let method = method.to_string().to_uppercase();
        let path = path.to_string();
        let body = body.to_string();
        let qt_thread = self.qt_thread();
        std::thread::spawn(move || {
            use std::io::BufRead;
            let reply = |status: i32, text: String| {
                CANCELLED.lock().unwrap().remove(&id);
                let _ = qt_thread
                    .queue(move |this| this.replied(id, status, QString::from(text.as_str())));
            };
            let Some(s) = session::current() else {
                return reply(0, "Not connected.".to_owned());
            };
            let body = (!body.is_empty()).then_some(body.as_bytes());
            let wait = Some(std::time::Duration::from_secs(300));
            let mut r = match s.send_waiting(&method, &path, body, &[], wait) {
                Ok(r) => r,
                Err(e) => return reply(0, e.to_string()),
            };
            let status = r.status().as_u16() as i32;
            if !r.status().is_success() {
                let text = r.body_mut().read_to_string().unwrap_or_default();
                return reply(status, text);
            }
            let reader =
                std::io::BufReader::new(r.body_mut().with_config().limit(u64::MAX).reader());
            for line in reader.lines() {
                if CANCELLED.lock().unwrap().contains(&id) {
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
        let dir = cache_dir().join("share");
        let _ = std::fs::create_dir_all(&dir);
        let day = std::time::Duration::from_secs(86400);
        for entry in std::fs::read_dir(&dir).into_iter().flatten().flatten() {
            let old = entry
                .metadata()
                .and_then(|m| m.modified())
                .is_ok_and(|t| t.elapsed().is_ok_and(|e| e > day));
            if old {
                let _ = std::fs::remove_file(entry.path());
            }
        }
        let name: String = name
            .to_string()
            .chars()
            .map(|c| {
                if c.is_alphanumeric() || matches!(c, '.' | '-' | '_' | ' ') {
                    c
                } else {
                    '_'
                }
            })
            .collect();
        let name = name.trim_start_matches('.');
        let name = if name.is_empty() { "perch" } else { name };
        QString::from(format!("file://{}", dir.join(name).display()).as_str())
    }

    pub fn cancel_request(&self, id: i32) {
        CANCELLED.lock().unwrap().insert(id);
    }

    pub fn download(mut self: Pin<&mut Self>, path: &QString, dest: &QString) -> i32 {
        let id = self.as_mut().next_id();
        let path = path.to_string();
        let dest = dest.to_string();
        let dest = if dest.is_empty() {
            // Name cache files after the path, so a repeat is free.
            let name: String = path
                .chars()
                .map(|c| {
                    if c.is_ascii_alphanumeric() || c == '.' || c == '-' {
                        c
                    } else {
                        '_'
                    }
                })
                .collect();
            cache_dir().join(name)
        } else {
            PathBuf::from(dest.strip_prefix("file://").unwrap_or(&dest))
        };
        let qt_thread = self.qt_thread();
        std::thread::spawn(move || {
            let result = match session::current() {
                None => Err("Not connected.".into()),
                Some(_) if dest.starts_with(cache_dir()) && dest.exists() => Ok(()),
                Some(s) => s.download(&path, &dest),
            };
            let (ok, text) = match result {
                Ok(()) => (true, format!("file://{}", dest.display())),
                Err(e) => (false, e.to_string()),
            };
            let _ =
                qt_thread.queue(move |this| this.downloaded(id, ok, QString::from(text.as_str())));
        });
        id
    }

    pub fn publish(self: Pin<&mut Self>, topic: &QString, payload: &QString) {
        if let Some(outbox) = &self.rust().outbox {
            let _ = outbox.send((topic.to_string(), payload.to_string()));
        }
    }

    pub fn api_url(&self, path: &QString) -> QUrl {
        let base = session::current()
            .map(|s| s.base.clone())
            .unwrap_or_else(|| session::normalize_base(&self.server_url().to_string()));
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

    pub fn started_in_background(&self) -> bool {
        std::env::args().any(|a| a == "--background")
    }

    pub fn autostart(&self) -> bool {
        autostart_file().is_some_and(|f| f.exists())
    }

    pub fn set_autostart(&self, enabled: bool) -> bool {
        let Some(file) = autostart_file() else {
            return false;
        };
        let result = if enabled {
            std::fs::create_dir_all(file.parent().unwrap())
                .and_then(|_| std::fs::write(&file, AUTOSTART_ENTRY))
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

    pub fn set_tray_state(&self, json: &QString) {
        tray::set_state(json.to_string());
    }

    pub fn set_activation_token(&self, token: &QString) {
        let token = token.to_string();
        if !token.is_empty() {
            // Qt's Wayland plugin takes the activation token only from this
            // variable, read (and cleared) on requestActivate().
            // SAFETY: not fully: set_var races any other thread's getenv,
            // and Perch's network threads can call one (glibc's resolver
            // reads RES_OPTIONS). It runs only when another launch asks for
            // the window, on the Qt thread, and glibc does not free the old
            // environment array on setenv, so a concurrent reader sees the
            // old or the new value. Qt gives no other way in.
            unsafe { std::env::set_var("XDG_ACTIVATION_TOKEN", token) };
        }
    }
}
