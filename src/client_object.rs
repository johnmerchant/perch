//! The `FrigateClient` QML element: connection, login, camera list, events
//! and clips. Network calls run on a background thread; results are queued
//! back to the Qt thread.

#[cxx_qt::bridge]
pub mod qobject {
    unsafe extern "C++" {
        include!("cxx-qt-lib/qstring.h");
        type QString = cxx_qt_lib::QString;
        include!("cxx-qt-lib/qstringlist.h");
        type QStringList = cxx_qt_lib::QStringList;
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
        #[qproperty(QStringList, cameras)]
        #[qproperty(QString, events_json, cxx_name = "eventsJson")]
        /// A downloaded clip, ready to play; set by `fetchClip`.
        #[qproperty(QUrl, clip_file, cxx_name = "clipFile")]
        #[qproperty(bool, clip_busy, cxx_name = "clipBusy")]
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

        /// Fetch recent events into `eventsJson`; an empty camera means all.
        #[qinvokable]
        #[cxx_name = "refreshEvents"]
        fn refresh_events(self: Pin<&mut Self>, camera: &QString);

        /// Download an event's clip; `clipFile` changes when it is ready.
        #[qinvokable]
        #[cxx_name = "fetchClip"]
        fn fetch_clip(self: Pin<&mut Self>, id: &QString);

        #[qinvokable]
        #[cxx_name = "snapshotUrl"]
        fn snapshot_url(&self, camera: &QString, height: i32) -> QUrl;

        #[qinvokable]
        #[cxx_name = "eventThumbnailUrl"]
        fn event_thumbnail_url(&self, id: &QString) -> QUrl;
    }

    impl cxx_qt::Threading for FrigateClient {}
}

use crate::{frigate, qml_auth};
use core::pin::Pin;
use cxx_qt::{CxxQtType, Threading};
use cxx_qt_lib::{QString, QStringList, QUrl};
use std::path::PathBuf;

const KEYRING_SERVICE: &str = "perch";

#[derive(Default)]
pub struct FrigateClientRust {
    server_url: QString,
    username: QString,
    version: QString,
    error: QString,
    busy: bool,
    connected: bool,
    needs_login: bool,
    cameras: QStringList,
    events_json: QString,
    clip_file: QUrl,
    clip_busy: bool,
    /// The session token from the last login, if any.
    token: Option<String>,
    /// Bumped by each connection attempt, so a slower, older one that
    /// finishes later cannot undo a newer one (a login racing the startup
    /// reconnect).
    attempt: u64,
}

/// What a connection attempt came to.
enum Outcome {
    Connected {
        version: String,
        cameras: Vec<String>,
        token: Option<String>,
    },
    NeedsLogin(Option<String>),
    Failed(String),
}

fn keyring_entry(base: &str, user: &str) -> Option<keyring::Entry> {
    keyring::Entry::new(
        KEYRING_SERVICE,
        &format!("{user}@{}", frigate::origin(base)),
    )
    .ok()
}

/// Connect with `token`; on a 401, log in with `password` (or the saved one).
fn connect(base: &str, token: Option<String>, user: &str, password: Option<String>) -> Outcome {
    let mut client = frigate::Client::new(base).with_token(token);
    let mut tried_login = false;
    if let Some(pw) = &password {
        if let Err(e) = client.login(user, pw) {
            return login_failed(&e);
        }
        tried_login = true;
    }
    loop {
        let result: Result<_, frigate::BoxError> = (|| Ok((client.version()?, client.config()?)))();
        match result {
            Ok((version, config)) => {
                let cameras = config
                    .cameras
                    .into_iter()
                    .filter(|(_, c)| c.enabled)
                    .map(|(name, _)| name)
                    .collect();
                return Outcome::Connected {
                    version,
                    cameras,
                    token: client.token().map(str::to_owned),
                };
            }
            Err(e) if frigate::is_unauthorized(&e) && !tried_login => {
                tried_login = true;
                let saved = (!user.is_empty())
                    .then(|| keyring_entry(base, user)?.get_password().ok())
                    .flatten();
                let Some(pw) = saved else {
                    return Outcome::NeedsLogin(None);
                };
                if let Err(e) = client.login(user, &pw) {
                    return login_failed(&e);
                }
            }
            Err(e) if frigate::is_unauthorized(&e) => {
                return Outcome::NeedsLogin(Some("Frigate refused the login.".into()))
            }
            Err(e) => return Outcome::Failed(format!("Could not reach Frigate: {e}")),
        }
    }
}

fn login_failed(e: &frigate::BoxError) -> Outcome {
    if frigate::is_unauthorized(e) {
        Outcome::NeedsLogin(Some("Wrong username or password.".into()))
    } else {
        Outcome::Failed(format!("Could not log in: {e}"))
    }
}

fn clip_dir() -> PathBuf {
    std::env::var_os("XDG_RUNTIME_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(std::env::temp_dir)
        .join("perch-clips")
}

impl qobject::FrigateClient {
    fn base(&self) -> String {
        self.server_url().to_string()
    }

    fn start_connect(mut self: Pin<&mut Self>, password: Option<String>, remember: bool) {
        let base = self.base();
        if base.trim().is_empty() {
            self.as_mut()
                .set_error(QString::from("Enter the address of your Frigate server."));
            return;
        }
        let user = self.username().to_string();
        let token = self.rust().token.clone();
        self.as_mut().rust_mut().attempt += 1;
        let attempt = self.rust().attempt;
        self.as_mut().set_busy(true);
        self.as_mut().set_error(QString::default());
        let qt_thread = self.qt_thread();
        std::thread::spawn(move || {
            let outcome = connect(&base, token, &user, password.clone());
            let mut keyring_error = None;
            if let (Outcome::Connected { .. }, Some(pw), true) = (&outcome, &password, remember) {
                if let Err(e) = keyring_entry(&base, &user)
                    .ok_or(keyring::Error::NoEntry)
                    .and_then(|entry| entry.set_password(pw))
                {
                    keyring_error = Some(format!("Logged in, but the password was not saved: {e}"));
                }
            }
            qt_thread
                .queue(move |mut this| {
                    if this.rust().attempt != attempt {
                        return;
                    }
                    this.as_mut().set_busy(false);
                    match outcome {
                        Outcome::Connected {
                            version,
                            cameras,
                            token,
                        } => {
                            qml_auth::set_qml_auth(
                                &frigate::origin(&base),
                                token.as_deref().unwrap_or(""),
                            );
                            this.as_mut().rust_mut().token = token;
                            let mut list = QStringList::default();
                            for name in &cameras {
                                list.append(QString::from(name.as_str()));
                            }
                            this.as_mut().set_version(QString::from(version.as_str()));
                            this.as_mut().set_cameras(list);
                            this.as_mut().set_needs_login(false);
                            if let Some(e) = keyring_error {
                                this.as_mut().set_error(QString::from(e.as_str()));
                            }
                            this.as_mut().set_connected(true);
                        }
                        Outcome::NeedsLogin(message) => {
                            this.as_mut().rust_mut().token = None;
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
                })
                .ok();
        });
    }

    pub fn connect_to_server(self: Pin<&mut Self>) {
        self.start_connect(None, false);
    }

    pub fn login(self: Pin<&mut Self>, password: &QString, remember: bool) {
        self.start_connect(Some(password.to_string()), remember);
    }

    pub fn refresh_events(self: Pin<&mut Self>, camera: &QString) {
        let base = self.base();
        let token = self.rust().token.clone();
        let camera = camera.to_string();
        let qt_thread = self.qt_thread();
        std::thread::spawn(move || {
            let client = frigate::Client::new(&base).with_token(token);
            let cam = (!camera.is_empty()).then_some(camera.as_str());
            let result = client.events(cam, 50);
            qt_thread
                .queue(move |mut this| match result {
                    Ok(events) => {
                        let json = serde_json::to_string(&events).unwrap_or_else(|_| "[]".into());
                        this.as_mut().set_events_json(QString::from(json.as_str()));
                    }
                    Err(e) => this.as_mut().set_error(QString::from(
                        format!("Could not load events: {e}").as_str(),
                    )),
                })
                .ok();
        });
    }

    pub fn fetch_clip(mut self: Pin<&mut Self>, id: &QString) {
        let id = id.to_string();
        // Event ids are like `1765843200.123-abc123`; refuse anything that
        // could escape the clip directory.
        if id.is_empty()
            || !id
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '.' || c == '-')
        {
            return;
        }
        let base = self.base();
        let token = self.rust().token.clone();
        self.as_mut().set_clip_busy(true);
        let qt_thread = self.qt_thread();
        std::thread::spawn(move || {
            let dir = clip_dir();
            let dest = dir.join(format!("{id}.mp4"));
            let result = if dest.exists() {
                Ok(())
            } else {
                std::fs::create_dir_all(&dir)
                    .map_err(Into::into)
                    .and_then(|_| {
                        frigate::Client::new(&base)
                            .with_token(token)
                            .download_clip(&id, &dest)
                    })
            };
            qt_thread
                .queue(move |mut this| {
                    this.as_mut().set_clip_busy(false);
                    match result {
                        Ok(()) => {
                            let url = format!("file://{}", dest.display());
                            this.as_mut().set_clip_file(QUrl::from(url.as_str()));
                        }
                        Err(e) => this.as_mut().set_error(QString::from(
                            format!("Could not load the clip: {e}").as_str(),
                        )),
                    }
                })
                .ok();
        });
    }

    pub fn snapshot_url(&self, camera: &QString, height: i32) -> QUrl {
        let url = frigate::snapshot_url(&self.base(), &camera.to_string(), height.max(1) as u32);
        QUrl::from(url.as_str())
    }

    pub fn event_thumbnail_url(&self, id: &QString) -> QUrl {
        QUrl::from(frigate::event_thumbnail_url(&self.base(), &id.to_string()).as_str())
    }
}
