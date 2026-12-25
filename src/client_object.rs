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
        /// The address in use: of the active server, home or away. Bound
        /// to the old single-server setting, which becomes the first saved
        /// server when there is no list yet.
        #[qproperty(QString, server_url, cxx_name = "serverUrl")]
        #[qproperty(QString, username)]
        /// The saved servers' ids, in order; `serverField` tells the rest.
        #[qproperty(QStringList, server_ids, cxx_name = "serverIds")]
        #[qproperty(i32, server_count, cxx_name = "serverCount")]
        /// The id of the server in use, or to connect to.
        #[qproperty(QString, active_server, cxx_name = "activeServer")]
        /// Its name, or its host.
        #[qproperty(QString, server_name, cxx_name = "serverName")]
        /// It has an away address as well as a home one...
        #[qproperty(bool, two_addresses, cxx_name = "twoAddresses")]
        /// ...and the away one is in use.
        #[qproperty(bool, away)]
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
        /// Camera names in the order Frigate's UI shows them.
        #[qproperty(QStringList, cameras)]
        /// Labels any camera tracks.
        #[qproperty(QStringList, labels)]
        /// Frigate has a GenAI provider for chat (Ask, VLM watches).
        #[qproperty(bool, chat_available, cxx_name = "chatAvailable")]
        /// The provider and model that answer in Ask, or "".
        #[qproperty(QString, chat_model, cxx_name = "chatModel")]
        /// What to ask about first: {label, camera (its shown name)}.
        #[qproperty(QVariant, chat_questions, cxx_name = "chatQuestions")]
        /// ... for object descriptions and review summaries.
        #[qproperty(bool, descriptions_available, cxx_name = "descriptionsAvailable")]
        #[qproperty(bool, semantic_search, cxx_name = "semanticSearch")]
        /// Frigate recognises faces: the People page.
        #[qproperty(bool, face_recognition, cxx_name = "faceRecognition")]
        /// Frigate reads license plates.
        #[qproperty(bool, plate_recognition, cxx_name = "plateRecognition")]
        /// Per camera: {config: {detect, record, ...}, motion, objects,
        /// objectCount}, from the event socket.
        #[qproperty(QVariant, camera_state, cxx_name = "cameraState")]
        /// Unreviewed alerts and detections in the last 24 hours.
        #[qproperty(i32, unreviewed_alerts, cxx_name = "unreviewedAlerts")]
        #[qproperty(i32, unreviewed_detections, cxx_name = "unreviewedDetections")]
        /// Count the unreviewed alerts since this time (Unix seconds) as
        /// `newAlerts`; 0 not to.
        #[qproperty(f64, alerts_since, cxx_name = "alertsSince", READ, WRITE = set_alerts_since, NOTIFY)]
        #[qproperty(i32, new_alerts, cxx_name = "newAlerts")]
        /// Review segments seen on the event socket, newest first.
        #[qproperty(QVariant, recent_reviews, cxx_name = "recentReviews")]
        /// Frigate's latest stats.
        #[qproperty(QVariant, stats)]
        /// The notification settings: which kinds, cameras left out
        /// (comma-separated), and whether they are paused.
        #[qproperty(bool, notify_alerts, cxx_name = "notifyAlerts")]
        #[qproperty(bool, notify_detections, cxx_name = "notifyDetections")]
        #[qproperty(QString, muted_cameras, cxx_name = "mutedCameras")]
        #[qproperty(bool, notifications_paused, cxx_name = "notificationsPaused")]
        /// What to call a review item with no objects ("Motion", translated).
        #[qproperty(QString, motion_text, cxx_name = "motionText")]
        /// The day's review items as the tray applet shows them (see
        /// `frigate::tray_item`), newest first.
        #[qproperty(QVariant, tray_recent, cxx_name = "trayRecent")]
        type FrigateClient = super::FrigateClientRust;

        /// Fetch the day's review items, and their thumbnails, for the tray.
        #[qinvokable]
        #[cxx_name = "refreshTray"]
        fn refresh_tray(self: Pin<&mut Self>);

        /// A review item as the tray applet shows it.
        #[qinvokable]
        #[cxx_name = "trayItem"]
        fn tray_item(&self, review: &QVariant, thumb: &QString) -> QVariant;

        /// The cameras as the tray applet shows them: {name, title, live,
        /// main, aspect}; `main` is the stream for a camera on its own.
        #[qinvokable]
        #[cxx_name = "trayCameras"]
        fn tray_cameras(&self, cameras: &QStringList, quality: &QString) -> QVariant;

        /// Zone names on `camera`, or on every camera when it is "".
        #[qinvokable]
        #[cxx_name = "zonesFor"]
        fn zones_for(&self, camera: &QString) -> QStringList;

        /// The camera's friendly name, or its name made readable.
        #[qinvokable]
        #[cxx_name = "cameraName"]
        fn camera_name(&self, camera: &QString) -> QString;

        #[qinvokable]
        #[cxx_name = "labelName"]
        fn label_name(&self, label: &QString) -> QString;

        /// `cameraName` of each camera.
        #[qinvokable]
        #[cxx_name = "cameraNames"]
        fn camera_names(&self, cameras: &QStringList) -> QStringList;

        /// `labelName` of each label (or zone).
        #[qinvokable]
        #[cxx_name = "labelNames"]
        fn label_names(&self, labels: &QStringList) -> QStringList;

        /// Labels or zones as one line: "Front Yard, Driveway".
        #[qinvokable]
        #[cxx_name = "labelNamesText"]
        fn label_names_text(&self, labels: &QStringList) -> QString;

        #[qinvokable]
        #[cxx_name = "labelIcon"]
        fn label_icon(&self, label: &QString) -> QString;

        /// A review item's objects and sounds, as shown; "" for motion only.
        #[qinvokable]
        #[cxx_name = "labelsText"]
        fn labels_text(&self, item: &QVariant) -> QString;

        /// A file path from the API (thumb_path, ...) as a path on the server.
        #[qinvokable]
        #[cxx_name = "filePath"]
        fn file_path(&self, disk_path: &QString) -> QString;

        /// A query string (`?a=1&b=2`) from an object, without empty values
        /// and "all".
        #[qinvokable]
        fn query(&self, params: &QVariant) -> QString;

        /// An image from Frigate, through the local proxy that adds the
        /// login token; empty for no path.
        #[qinvokable]
        fn image(&self, path: &QString) -> QUrl;

        /// The camera's live video at `quality` ("auto", "main" or "sub"),
        /// shown `large` (on its own) or small (in a grid): the stream to
        /// open, then the camera's other stream to fall back to.
        #[qinvokable]
        #[cxx_name = "cameraLiveUrls"]
        fn camera_live_urls(&self, camera: &QString, quality: &QString, large: bool)
            -> QStringList;

        /// A camera's go2rtc streams, the main one first, one a line.
        #[qinvokable]
        #[cxx_name = "liveStreamNames"]
        fn live_stream_names(&self, camera: &QString) -> QString;

        /// The shape of a camera's picture (width over height), or 0.
        #[qinvokable]
        #[cxx_name = "cameraAspect"]
        fn camera_aspect(&self, camera: &QString) -> f64;

        /// The size Frigate detects at ("1280×720"), or "".
        #[qinvokable]
        #[cxx_name = "detectSize"]
        fn detect_size(&self, camera: &QString) -> QString;

        /// The frames a second Frigate is set to look at, or 0.
        #[qinvokable]
        #[cxx_name = "detectFps"]
        fn detect_fps(&self, camera: &QString) -> i32;

        /// One of a camera's rates in `stats` ("detection_fps"), to one
        /// decimal, or -1 when Frigate doesn't say.
        #[qinvokable]
        #[cxx_name = "cameraRate"]
        fn camera_rate(&self, stats: &QVariant, camera: &QString, rate: &QString) -> f64;

        /// Frigate's word for a camera's connection in `stats` ("excellent",
        /// "fair", "poor" or "unusable"), or "" when it gives none or the
        /// camera is offline or off.
        #[qinvokable]
        #[cxx_name = "cameraConnection"]
        fn camera_connection(&self, stats: &QVariant, camera: &QString) -> QString;

        /// Which video codecs this system's media player decodes; live
        /// streams are asked for only those.
        #[qinvokable]
        #[cxx_name = "setVideoCodecs"]
        fn set_video_codecs(&self, h264: bool, h265: bool);

        /// The live stream at `url` failed because it needs a codec this
        /// system cannot decode.
        #[qinvokable]
        #[cxx_name = "liveUnplayable"]
        fn live_unplayable(&self, url: &QUrl) -> bool;

        /// The last picture of `camera` kept on this computer, to show while
        /// its video connects, or empty. Asking has a newer one fetched, at
        /// most once a minute.
        #[qinvokable]
        #[cxx_name = "lastPicture"]
        fn last_picture(&self, camera: &QString) -> QUrl;

        /// When it was taken (Unix seconds), or 0.
        #[qinvokable]
        #[cxx_name = "lastPictureTime"]
        fn last_picture_time(&self, camera: &QString) -> f64;

        /// Why the live stream at `url` last failed to open; empty if it
        /// has not.
        #[qinvokable]
        #[cxx_name = "liveProblem"]
        fn live_problem(&self, url: &QUrl) -> QString;

        /// Recorded video between two times, best source first.
        #[qinvokable]
        #[cxx_name = "recordingSources"]
        fn recording_sources(&self, camera: &QString, start: f64, end: f64) -> QStringList;

        #[qinvokable]
        #[cxx_name = "hasPtz"]
        fn has_ptz(&self, camera: &QString) -> bool;

        /// A camera feature (detect, recordings, snapshots, ...) is on in
        /// `state` (`cameraState`, passed in so a binding follows it).
        #[qinvokable]
        #[cxx_name = "cameraFeature"]
        fn camera_feature(&self, state: &QVariant, camera: &QString, feature: &QString) -> bool;

        /// Turn a camera feature on or off; `errorRaised` if Frigate refuses.
        #[qinvokable]
        #[cxx_name = "setFeature"]
        fn set_feature(self: Pin<&mut Self>, camera: &QString, feature: &QString, on: bool);

        #[cxx_name = "setAlertsSince"]
        fn set_alerts_since(self: Pin<&mut Self>, value: f64);

        /// Ask Frigate again for the unreviewed counts.
        #[qinvokable]
        #[cxx_name = "refreshSummary"]
        fn refresh_summary(self: Pin<&mut Self>);

        /// Mark review items reviewed, then refresh the counts.
        #[qinvokable]
        #[cxx_name = "markReviewed"]
        fn mark_reviewed(self: Pin<&mut Self>, ids: &QStringList);

        /// Review items as ListModel rows: the item, and what its tile
        /// shows (see `frigate::review_row`).
        #[qinvokable]
        #[cxx_name = "reviewRows"]
        fn review_rows(&self, items: &QVariant) -> QVariant;

        /// A review item is in a list filtered by these ("" for any).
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

        /// The ids of the review items not yet reviewed.
        #[qinvokable]
        #[cxx_name = "unreviewedIds"]
        fn unreviewed_ids(&self, items: &QVariant) -> QStringList;

        /// The objects in `list` whose `key` is `value`.
        #[qinvokable]
        #[cxx_name = "filterBy"]
        fn filter_by(&self, list: &QVariant, key: &QString, value: &QString) -> QVariant;

        /// The start of the next review item after `position` (`direction`
        /// 1) or the one before it (-1), from `reviews`; -1 if none.
        #[qinvokable]
        #[cxx_name = "nextReviewStart"]
        fn next_review_start(&self, reviews: &QVariant, position: f64, direction: i32) -> f64;

        /// The local midnight starting `ts`'s day (seconds since the epoch).
        #[qinvokable]
        #[cxx_name = "localMidnight"]
        fn local_midnight(&self, ts: f64) -> f64;

        /// A tracked object's sub-label, or "".
        #[qinvokable]
        #[cxx_name = "subLabel"]
        fn sub_label(&self, event: &QVariant) -> QString;

        /// A tracked object's recognised license plate, or "".
        #[qinvokable]
        fn plate(&self, event: &QVariant) -> QString;

        /// A tracked object's best score, 0 to 1 (0 if none).
        #[qinvokable]
        #[cxx_name = "eventScore"]
        fn event_score(&self, event: &QVariant) -> f64;

        /// How long a tracked object was followed (seconds); -1 if it is.
        #[qinvokable]
        #[cxx_name = "eventDuration"]
        fn event_duration(&self, event: &QVariant) -> f64;

        /// A list (of strings or objects) as text to show.
        #[qinvokable]
        fn texts(&self, list: &QVariant) -> QStringList;

        /// `list` (an array of objects) sorted by each one's `key`.
        #[qinvokable]
        #[cxx_name = "sortBy"]
        fn sort_by(&self, list: &QVariant, key: &QString, descending: bool) -> QVariant;

        /// Some object in `list` has a true `key`.
        #[qinvokable]
        #[cxx_name = "anyOf"]
        fn any_of(&self, list: &QVariant, key: &QString) -> bool;

        /// `/api/events/explore`'s tracked objects as ListModel rows, one
        /// per label (see `frigate::label_rows`).
        #[qinvokable]
        #[cxx_name = "labelRows"]
        fn label_rows(&self, events: &QVariant) -> QVariant;

        /// Each item of `list` as {`role`: item}, for a ListModel's append.
        #[qinvokable]
        #[cxx_name = "wrapEach"]
        fn wrap_each(&self, list: &QVariant, role: &QString) -> QVariant;

        /// `text` as "yyyy-MM-dd HH:mm:ss" in local time, in seconds since
        /// the epoch; NaN if it isn't one.
        #[qinvokable]
        #[cxx_name = "parseLocalTime"]
        fn parse_local_time(&self, text: &QString) -> f64;

        /// `ts` (seconds since the epoch) as "yyyy-MM-dd HH:mm:ss" in local
        /// time, for typing over.
        #[qinvokable]
        #[cxx_name = "formatLocalTime"]
        fn format_local_time(&self, ts: f64) -> QString;

        /// Calendar days from `ts` (seconds since the epoch) to today, in
        /// local time: 0 today, 1 yesterday.
        #[qinvokable]
        #[cxx_name = "daysAgo"]
        fn days_ago(&self, ts: f64) -> i64;

        /// `camera` is in `muted`, a comma-separated list (the setting,
        /// passed in so a binding follows it).
        #[qinvokable]
        #[cxx_name = "isCameraMuted"]
        fn is_camera_muted(&self, muted: &QString, camera: &QString) -> bool;

        /// `muted` with `camera` muted or not.
        #[qinvokable]
        #[cxx_name = "withCameraMuted"]
        fn with_camera_muted(&self, muted: &QString, camera: &QString, on: bool) -> QString;

        /// Whether this copy can put pictures on the lock screen (see
        /// `lock`).
        #[qinvokable]
        #[cxx_name = "lockScreenAvailable"]
        fn lock_screen_available(&self) -> bool;

        /// Those of `cameras` that `chosen` (the setting) allows on the lock
        /// screen, for the server in use.
        #[qinvokable]
        #[cxx_name = "lockScreenCameras"]
        fn lock_screen_cameras(&self, chosen: &QString, cameras: &QStringList) -> QStringList;

        /// Whether `chosen` allows `camera`, of the server in use.
        #[qinvokable]
        #[cxx_name = "onLockScreen"]
        fn on_lock_screen(&self, chosen: &QString, camera: &QString) -> bool;

        /// `chosen` with `camera`, of the server in use, allowed or not.
        #[qinvokable]
        #[cxx_name = "withOnLockScreen"]
        fn with_on_lock_screen(&self, chosen: &QString, camera: &QString, on: bool) -> QString;

        /// Let the lock screen show these cameras and no others; none turns
        /// it off.
        #[qinvokable]
        #[cxx_name = "allowOnLockScreen"]
        fn allow_on_lock_screen(&self, cameras: &QStringList);

        /// The colour a label's paths are drawn in: the one chosen in
        /// `colours` (the setting, `label=#rrggbb` pairs), else its own.
        #[qinvokable]
        #[cxx_name = "labelColour"]
        fn label_colour(&self, colours: &QString, label: &QString) -> QColor;

        /// A colour has been chosen for `label` in `colours`.
        #[qinvokable]
        #[cxx_name = "labelColourChosen"]
        fn label_colour_chosen(&self, colours: &QString, label: &QString) -> bool;

        /// `colours` with `label`'s colour set, or back to its own when
        /// `colour` is "".
        #[qinvokable]
        #[cxx_name = "withLabelColour"]
        fn with_label_colour(
            &self,
            colours: &QString,
            label: &QString,
            colour: &QString,
        ) -> QString;

        /// Connect to the active server, at whichever of its addresses
        /// answers, logging in with the password saved for its user if
        /// Frigate asks for one.
        #[qinvokable]
        #[cxx_name = "connectToServer"]
        fn connect_to_server(self: Pin<&mut Self>);

        /// A saved server's `field`: name, title (its name or host),
        /// local, remote, user, or headers (`Name: value` lines, from the
        /// secret store). Empty for an unknown id.
        #[qinvokable]
        #[cxx_name = "serverField"]
        fn server_field(&self, id: &QString, field: &QString) -> QString;

        /// The host (and port) of an address.
        #[qinvokable]
        fn host(&self, url: &QString) -> QString;

        /// Save a server (a new one when `id` is empty) and make it the
        /// active one; its headers go to the secret store. The server's id,
        /// or "" with `error` set if something is wrong.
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

        /// Forget a server, its password and its headers.
        #[qinvokable]
        #[cxx_name = "removeServer"]
        fn remove_server(self: Pin<&mut Self>, id: &QString);

        /// Leave the server in use for another and connect to it.
        #[qinvokable]
        #[cxx_name = "switchServer"]
        fn switch_server(self: Pin<&mut Self>, id: &QString);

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

        /// The `PERCH_PAGE` test hook as [kind, argument]: "ask:who?" is
        /// ["ask", "who?"]; empty when unset.
        #[qinvokable]
        #[cxx_name = "testPage"]
        fn test_page(&self) -> QStringList;

        /// The last part of a path or URL: the file's name.
        #[qinvokable]
        #[cxx_name = "fileName"]
        fn file_name(&self, path: &QString) -> QString;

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

        /// Who made Perch, for the About page's authors: the author, then
        /// each contributor, with these tasks (see `about`).
        #[qinvokable]
        #[cxx_name = "aboutPeople"]
        fn about_people(&self, author_task: &QString, contributor_task: &QString) -> QVariant;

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

        /// A review segment started, changed or ended: {type, before, after}.
        #[qsignal]
        #[cxx_name = "reviewUpdate"]
        fn review_update(self: Pin<&mut Self>, update: QVariant);

        /// A VLM watch saw what it was asked to look for: {camera,
        /// condition, message, reasoning, job_id}.
        #[qsignal]
        #[cxx_name = "watchTriggered"]
        fn watch_triggered(self: Pin<&mut Self>, event: QVariant);

        /// A tracked object's generative AI description changed:
        /// {id, description}.
        #[qsignal]
        #[cxx_name = "descriptionUpdated"]
        fn description_updated(self: Pin<&mut Self>, update: QVariant);

        /// A review item to notify about (see `frigate::worth_notifying`),
        /// with the popup's picture and its thumbnail as local file URLs, or "".
        #[qsignal]
        #[cxx_name = "notifyReview"]
        fn notify_review(self: Pin<&mut Self>, item: QVariant, image: QString, thumb: QString);

        /// Fetch a review item's pictures, then notify about it.
        #[qinvokable]
        fn announce(self: &Self, item: &QVariant);

        /// Something the user asked for failed.
        #[qsignal]
        #[cxx_name = "errorRaised"]
        fn error_raised(self: Pin<&mut Self>, message: QString);

        /// Another copy of the app was started: show the window.
        #[qsignal]
        #[cxx_name = "activationRequested"]
        fn activation_requested(self: Pin<&mut Self>, token: QString);

        /// The tray applet asked for its status: it is in the panel, and
        /// `expanded` when its popup is open.
        #[qsignal]
        #[cxx_name = "trayPolled"]
        fn tray_polled(self: Pin<&mut Self>, expanded: bool);

        /// An action from the tray applet: one of instance::COMMANDS.
        #[qsignal]
        #[cxx_name = "trayCommand"]
        fn tray_command(self: Pin<&mut Self>, name: QString, arg: QString);
    }

    impl cxx_qt::Threading for FrigateClient {}
    impl cxx_qt::Initialize for FrigateClient {}
}

use crate::variant::{from_variant, string_list, to_variant};
use crate::{
    events, frigate, health, instance, lock, model, movement, preroll, proxy, servers, session,
    tray,
};
use core::pin::Pin;
use cxx_qt::{CxxQtType, Threading};
use cxx_qt_lib::{QColor, QString, QStringList, QUrl, QVariant};
use serde_json::{json, Value};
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
    server_ids: QStringList,
    server_count: i32,
    active_server: QString,
    server_name: QString,
    two_addresses: bool,
    away: bool,
    list: servers::Servers,
    /// There was a saved list when Perch started (or there is one now):
    /// the old single-server setting is not moved into it again.
    list_saved: bool,
    /// Bumped by each request to check which address answers, so a burst
    /// of them (a network change, a dropped socket) makes one check.
    recheck_due: u64,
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
    /// Bumped by each review that should refresh the counts, so a burst
    /// of them makes one request.
    summary_due: u64,
    notify_alerts: bool,
    notify_detections: bool,
    muted_cameras: QString,
    notifications_paused: bool,
    motion_text: QString,
    tray_recent: QVariant,
    tray_due: u64,
    /// The severity each review item was last notified at.
    notified: std::collections::HashMap<String, String>,
    /// Bumped by each connection attempt, so a slower, older one that
    /// finishes later cannot undo a newer one.
    attempt: u64,
    next_id: i32,
    /// A command waiting for the connection.
    held_command: Option<(String, String)>,
}

/// Send a request on the current session and wait: the status (0 when
/// there was no answer) and the body, or the error.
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

/// `http` with a JSON body.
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

/// A server's custom headers, from the secret store; none asked for when
/// it has none.
fn server_headers(server: &servers::Server) -> Vec<(String, String)> {
    if server.headers.is_empty() {
        return Vec::new();
    }
    servers::parse_headers(&session::saved_headers(&server.id)).unwrap_or_default()
}

/// Which of a server's addresses to use: home, if it answers in a few
/// seconds, else away, if that answers; home when neither does.
fn pick_address(addresses: &[String], headers: &[(String, String)]) -> usize {
    servers::choose(addresses, |i, a| {
        let wait = std::time::Duration::from_secs(if i == 0 { 3 } else { 10 });
        session::answers(a, headers, wait)
    })
}

/// The client, for the network watcher: told when the network changes.
static NETWORK_WATCHER: std::sync::Mutex<Option<cxx_qt::CxxQtThread<qobject::FrigateClient>>> =
    std::sync::Mutex::new(None);

/// The network changed (Qt's `QNetworkInformation`): check which of the
/// server's addresses answers now.
fn network_changed() {
    crate::health_object::network_changed();
    if let Some(qt_thread) = crate::sync::lock(&NETWORK_WATCHER).as_ref() {
        let _ = qt_thread.queue(qobject::FrigateClient::recheck_soon);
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

/// Drop cached files older than a day: notification images, and what was
/// shared or dragged out.
fn prune_cache() {
    prune_dir(&cache_dir());
    prune_shared();
}

/// Remove the files in `dir` older than a day.
fn prune_dir(dir: &std::path::Path) {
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

/// Files handed to other apps, under readable names: shared ones, and in
/// a folder each, dragged ones.
pub fn share_dir() -> PathBuf {
    cache_dir().join("share")
}

/// Clear out what was handed to other apps over a day ago.
pub fn prune_shared() {
    let dir = share_dir();
    prune_dir(&dir);
    for e in std::fs::read_dir(&dir).into_iter().flatten().flatten() {
        if e.file_type().is_ok_and(|t| t.is_dir()) {
            prune_dir(&e.path());
            // Only once it is empty.
            let _ = std::fs::remove_dir(e.path());
        }
    }
}

/// `name` as a file may be called: letters, digits, spaces, `.`, `-` and
/// `_`, not hidden, and never empty.
pub fn safe_file_name(name: &str) -> String {
    let name: String = name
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
    if name.is_empty() { "perch" } else { name }.to_owned()
}

impl cxx_qt::Initialize for qobject::FrigateClient {
    fn initialize(mut self: Pin<&mut Self>) {
        // Empty, not undefined, until Frigate answers: QML reads into them.
        self.as_mut()
            .set_camera_state(to_variant(&serde_json::json!({})));
        self.as_mut().set_stats(to_variant(&serde_json::json!({})));
        self.as_mut()
            .set_recent_reviews(to_variant(&serde_json::json!([])));
        self.as_mut()
            .set_tray_recent(to_variant(&serde_json::json!([])));
        self.as_mut().set_chat_questions(to_variant(&json!([])));
        proxy::start();
        std::thread::spawn(prune_cache);
        let (list, saved) = servers::load();
        self.as_mut().rust_mut().list = list;
        self.as_mut().rust_mut().list_saved = saved;
        self.as_mut().publish_servers();
        *crate::sync::lock(&NETWORK_WATCHER) = Some(self.qt_thread());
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
            // Not a poll by the tray applet: the plain tray icon stays.
            instance::Request::Cameras => Some(tray::cameras()),
            instance::Request::Command(name, arg) => {
                let _ = qt_thread.queue(move |this| this.run_command(name, arg));
                Some(String::new())
            }
        });
        if let Some((name, arg)) = instance::started_for() {
            // Once the interface is there to do it.
            let _ = self
                .qt_thread()
                .queue(move |this| this.run_command(name, arg));
        }
    }
}

impl qobject::FrigateClient {
    /// Do a command from the tray, a launcher or the command line; one that
    /// needs Frigate waits for the connection, and shows the window now if
    /// it is for the window.
    fn run_command(mut self: Pin<&mut Self>, name: String, arg: String) {
        if instance::needs_frigate(&name) && !*self.connected() {
            let shows = !instance::in_background(&name);
            self.as_mut().rust_mut().held_command = Some((name, arg));
            if shows {
                self.tray_command(QString::from("open"), QString::default());
            }
        } else {
            self.tray_command(QString::from(name.as_str()), QString::from(arg.as_str()));
        }
    }

    fn start_connect(mut self: Pin<&mut Self>, password: Option<String>, remember: bool) {
        self.as_mut().migrate_setting();
        let Some(server) = self.rust().list.active().cloned() else {
            self.as_mut()
                .set_error(QString::from("Enter the address of your Frigate server."));
            return;
        };
        let addresses = server.addresses();
        self.as_mut().show_server(&server);
        self.as_mut().rust_mut().attempt += 1;
        let attempt = self.rust().attempt;
        self.as_mut().set_busy(true);
        self.as_mut().set_error(QString::default());
        let qt_thread = self.qt_thread();
        std::thread::spawn(move || {
            let headers = server_headers(&server);
            let chosen = pick_address(&addresses, &headers);
            let base = addresses.get(chosen).cloned().unwrap_or_default();
            let key = server.key();
            let user = server.user.clone();
            let outcome = connect(&base, &user, &key, headers, password.as_deref());
            let mut keyring_error = None;
            if let (Outcome::Connected { .. }, Some(pw), true) = (&outcome, &password, remember) {
                if let Err(e) = session::save_password(&key, &user, pw) {
                    keyring_error = Some(format!("Logged in, but the password was not saved: {e}"));
                }
            }
            let _ = qt_thread.queue(move |mut this| {
                if this.rust().attempt != attempt {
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
                        let held = this.as_mut().rust_mut().held_command.take();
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

    /// The servers' ids and the active one, for QML.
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

    /// The active server's name, user and addresses, before (or without)
    /// connecting; the address in use is settled when it connects.
    fn show_server(mut self: Pin<&mut Self>, server: &servers::Server) {
        self.as_mut()
            .set_server_name(QString::from(server.title().as_str()));
        self.as_mut()
            .set_username(QString::from(server.user.as_str()));
        self.as_mut()
            .set_two_addresses(server.addresses().len() > 1);
        if !*self.connected() {
            self.as_mut()
                .set_server_url(QString::from(server.key().as_str()));
            self.as_mut().set_away(false);
        }
    }

    /// Before Perch kept a list of servers, it had one address and user in
    /// its settings (bound to `serverUrl` and `username`): with no list
    /// saved yet, they become the first server.
    fn migrate_setting(mut self: Pin<&mut Self>) {
        let url = self.server_url().to_string();
        let user = self.username().to_string();
        let saved = self.rust().list_saved;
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
        self.as_mut().rust_mut().list_saved = true;
        if let Err(e) = servers::save(&self.rust().list) {
            log::warn!("the server list was not saved: {e}");
        }
        self.as_mut().publish_servers();
    }

    /// Drop the session and everything learned from the server, as when
    /// switching to another.
    fn disconnect(mut self: Pin<&mut Self>) {
        session::set_current(None);
        self.as_mut().rust_mut().attempt += 1;
        self.as_mut().rust_mut().held_command = None;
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
        self.as_mut()
            .set_camera_state(to_variant(&serde_json::json!({})));
        self.as_mut().set_stats(to_variant(&serde_json::json!({})));
        self.as_mut()
            .set_recent_reviews(to_variant(&serde_json::json!([])));
        self.as_mut()
            .set_tray_recent(to_variant(&serde_json::json!([])));
        self.as_mut().rust_mut().config = frigate::Config::default();
        self.as_mut().rust_mut().state = frigate::CameraState::default();
        self.as_mut().rust_mut().recent.clear();
        self.as_mut().rust_mut().notified.clear();
    }

    pub fn server_field(&self, id: &QString, field: &QString) -> QString {
        let Some(server) = self.rust().list.get(&id.to_string()) else {
            return QString::default();
        };
        let value = match field.to_string().as_str() {
            "name" => server.name.clone(),
            "title" => server.title(),
            "local" => server.local.clone(),
            "remote" => server.remote.clone(),
            "user" => server.user.clone(),
            "headers" if !server.headers.is_empty() => session::saved_headers(&server.id),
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
        self.as_mut().migrate_setting();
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
            local: session::normalize_base(&local),
            remote: if remote.trim().is_empty() {
                String::new()
            } else {
                session::normalize_base(&remote)
            },
            user: user.to_string().trim().to_owned(),
            headers: headers.iter().map(|(n, _)| n.clone()).collect(),
        };
        let old = self.rust().list.get(&id).cloned();
        let had_headers = old.as_ref().is_some_and(|o| !o.headers.is_empty());
        if had_headers || !headers.is_empty() {
            if let Err(e) = session::save_headers(&id, &servers::headers_text(&headers)) {
                let message = format!("The headers were not saved in the secret store: {e}");
                self.as_mut().set_error(QString::from(message.as_str()));
                return QString::default();
            }
        }
        // A password saved for the old address or user goes with them.
        if let Some(old) =
            old.filter(|o| !o.user.is_empty() && (o.key() != server.key() || o.user != server.user))
        {
            if let Some(pw) = session::saved_password(&old.key(), &old.user) {
                if !server.user.is_empty()
                    && session::save_password(&server.key(), &server.user, &pw).is_ok()
                {
                    session::forget_password(&old.key(), &old.user);
                }
            }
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
        session::forget_password(&gone.key(), &gone.user);
        if !gone.headers.is_empty() {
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

    /// Check again, in a moment, which of the server's addresses answers:
    /// the network changed, or the connection dropped.
    fn recheck_soon(mut self: Pin<&mut Self>) {
        if !*self.connected() || !*self.two_addresses() {
            return;
        }
        self.as_mut().rust_mut().recheck_due += 1;
        let due = self.rust().recheck_due;
        let qt_thread = self.qt_thread();
        std::thread::spawn(move || {
            std::thread::sleep(std::time::Duration::from_secs(3));
            let _ = qt_thread.queue(move |this| {
                if this.rust().recheck_due == due {
                    this.recheck_address();
                }
            });
        });
    }

    /// Move the session to the address that answers now, if it is not the
    /// one in use: the login carries over, and so does everything else.
    fn recheck_address(self: Pin<&mut Self>) {
        let (Some(server), Some(current)) =
            (self.rust().list.active().cloned(), session::current())
        else {
            return;
        };
        let attempt = self.rust().attempt;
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
                if this.rust().attempt != attempt || !still {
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
        self.as_mut().rust_mut().attempt += 1;
        self.as_mut().rust_mut().held_command = None;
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

    /// A new request's id, and its parts for its thread.
    fn begin(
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
        let (id, method, path, body) = self.as_mut().begin(method, path, body);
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
        let (id, method, path, body) = self.as_mut().begin(method, path, body);
        let qt_thread = self.qt_thread();
        std::thread::spawn(move || {
            use std::io::BufRead;
            let reply = |status: i32, text: String| {
                crate::sync::lock(&CANCELLED).remove(&id);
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
            let status = i32::from(r.status().as_u16());
            if !r.status().is_success() {
                let text = r.body_mut().read_to_string().unwrap_or_default();
                return reply(status, text);
            }
            let reader =
                std::io::BufReader::new(r.body_mut().with_config().limit(u64::MAX).reader());
            for line in reader.lines() {
                if crate::sync::lock(&CANCELLED).contains(&id) {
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
        QString::from(format!("file://{}", file.display()).as_str())
    }

    pub fn cancel_request(&self, id: i32) {
        crate::sync::lock(&CANCELLED).insert(id);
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

/// The local midnight starting `ts`'s day, in seconds since the epoch.
pub(crate) fn local_midnight(ts: f64) -> f64 {
    let now = cxx_qt_lib::QDateTime::current_date_time();
    let ts = frigate::whole_secs(ts);
    let then = now.add_secs(ts - cxx_qt_lib::QDateTime::current_secs_since_epoch());
    let into_day = i64::from(then.time().msecs_since_start_of_day()) / 1000;
    frigate::secs_f64(ts - into_day)
}

/// What Perch makes of Frigate's config and events (see `frigate`).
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
            .notified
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
            // The pictures are written as the segment starts; give it a moment.
            std::thread::sleep(std::time::Duration::from_millis(1500));
            let thumb = thumbnail(&item).unwrap_or_default();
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
                .map(|r| thumbnail(r).unwrap_or_default())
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
        self.as_mut().rust_mut().tray_due += 1;
        let due = self.rust().tray_due;
        let qt_thread = self.qt_thread();
        std::thread::spawn(move || {
            std::thread::sleep(std::time::Duration::from_secs(2));
            let _ = qt_thread.queue(move |this| {
                if this.rust().tray_due == due {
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

    pub fn tray_cameras(&self, cameras: &QStringList, quality: &QString) -> QVariant {
        let quality = quality.to_string();
        let config = &self.rust().config;
        let cameras = cameras
            .iter()
            .map(|c| {
                let c = c.to_string();
                let live = proxy::live_url(&config.live_stream_for(&c, &quality, false));
                let main = proxy::live_url(&config.live_stream_for(&c, &quality, true));
                serde_json::json!({"name": c, "title": config.camera_name(&c), "live": live, "main": main,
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

    pub fn camera_rate(&self, stats: &QVariant, camera: &QString, rate: &QString) -> f64 {
        from_variant(stats)["cameras"][camera.to_string()][rate.to_string()]
            .as_f64()
            .map_or(-1.0, |r| (r * 10.0).round() / 10.0)
    }

    pub fn camera_connection(&self, stats: &QVariant, camera: &QString) -> QString {
        let live = Value::Object(self.rust().state.0.clone());
        let cameras = health::Cameras::new(&Value::Null, &live);
        let stats = from_variant(stats);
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

    pub fn camera_feature(&self, state: &QVariant, camera: &QString, feature: &QString) -> bool {
        let feature = feature.to_string();
        from_variant(state)[camera.to_string()]["config"][frigate::state_key(&feature)]
            .as_bool()
            .unwrap_or(false)
    }

    pub fn set_feature(mut self: Pin<&mut Self>, camera: &QString, feature: &QString, on: bool) {
        let (camera, feature) = (camera.to_string(), feature.to_string());
        let key = frigate::state_key(&feature).to_owned();
        // Shown at once; put back if Frigate refuses.
        self.as_mut()
            .rust_mut()
            .state
            .set_feature(&camera, &key, on);
        self.as_mut().publish_state();
        let qt_thread = self.qt_thread();
        std::thread::spawn(move || {
            let path = format!("/api/camera/{camera}/set/{feature}");
            let body = serde_json::json!({"value": if on { "ON" } else { "OFF" }});
            let (status, text) = http_json("PUT", &path, &body);
            if success(status) {
                return;
            }
            let _ = qt_thread.queue(move |mut this| {
                this.as_mut()
                    .rust_mut()
                    .state
                    .set_feature(&camera, &key, !on);
                this.as_mut().publish_state();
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
        // It moves on as Perch is looked at: none are new then.
        self.as_mut().set_new_alerts(0);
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

    /// Refresh the counts in a moment: a review starting or ending comes
    /// with others, and Frigate counts it a little later.
    fn refresh_summary_soon(mut self: Pin<&mut Self>) {
        self.as_mut().rust_mut().summary_due += 1;
        let due = self.rust().summary_due;
        let qt_thread = self.qt_thread();
        std::thread::spawn(move || {
            std::thread::sleep(std::time::Duration::from_millis(1500));
            let _ = qt_thread.queue(move |this| {
                if this.rust().summary_due == due {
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
            .unwrap_or(-1.0)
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

    pub fn local_midnight(&self, ts: f64) -> f64 {
        local_midnight(ts)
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

    pub fn format_local_time(&self, ts: f64) -> QString {
        let now = cxx_qt_lib::QDateTime::current_date_time();
        let then = now
            .add_secs(frigate::whole_secs(ts) - cxx_qt_lib::QDateTime::current_secs_since_epoch());
        let iso = then
            .format_enum(cxx_qt_lib::DateFormat::ISODate)
            .to_string();
        // 2026-12-18T10:30:00(+10:30): the date and time, without the offset.
        QString::from(iso.get(..19).unwrap_or(&iso).replacen('T', " ", 1).as_str())
    }

    pub fn days_ago(&self, ts: f64) -> i64 {
        let now = cxx_qt_lib::QDateTime::current_date_time();
        let then = now
            .add_secs(frigate::whole_secs(ts) - cxx_qt_lib::QDateTime::current_secs_since_epoch());
        then.date().days_to(now.date())
    }

    pub fn is_camera_muted(&self, muted: &QString, camera: &QString) -> bool {
        frigate::muted(&muted.to_string()).contains(&camera.to_string())
    }

    pub fn with_camera_muted(&self, muted: &QString, camera: &QString, on: bool) -> QString {
        QString::from(frigate::with_muted(&muted.to_string(), &camera.to_string(), on).as_str())
    }

    pub fn lock_screen_available(&self) -> bool {
        lock::available()
    }

    pub fn lock_screen_cameras(&self, chosen: &QString, cameras: &QStringList) -> QStringList {
        let cameras: Vec<String> = cameras.iter().map(ToString::to_string).collect();
        string_list(lock::chosen(
            &chosen.to_string(),
            &self.rust().active_server.to_string(),
            &cameras,
        ))
    }

    pub fn on_lock_screen(&self, chosen: &QString, camera: &QString) -> bool {
        let server = self.rust().active_server.to_string();
        !lock::chosen(&chosen.to_string(), &server, &[camera.to_string()]).is_empty()
    }

    pub fn with_on_lock_screen(&self, chosen: &QString, camera: &QString, on: bool) -> QString {
        let entry = format!("{}/{camera}", self.rust().active_server);
        QString::from(frigate::with_muted(&chosen.to_string(), &entry, on).as_str())
    }

    pub fn allow_on_lock_screen(&self, cameras: &QStringList) {
        lock::allow(cameras.iter().map(ToString::to_string).collect());
    }

    pub fn label_colour(&self, colours: &QString, label: &QString) -> QColor {
        let hex = movement::colour(&colours.to_string(), &label.to_string());
        QColor::try_from(hex.as_str()).unwrap_or_default()
    }

    pub fn label_colour_chosen(&self, colours: &QString, label: &QString) -> bool {
        movement::chosen_colours(&colours.to_string()).contains_key(&label.to_string())
    }

    pub fn with_label_colour(
        &self,
        colours: &QString,
        label: &QString,
        colour: &QString,
    ) -> QString {
        let s = movement::with_colour(
            &colours.to_string(),
            &label.to_string(),
            &colour.to_string(),
        );
        QString::from(s.as_str())
    }
}

/// A review item's thumbnail, saved in the cache: its file:// URL.
fn thumbnail(review: &Value) -> Option<String> {
    let path = frigate::file_path(review["thumb_path"].as_str().filter(|p| !p.is_empty())?);
    let dest = crate::request_object::cache_file(&path);
    if !dest.exists() {
        session::current()?.download(&path, &dest).ok()?;
    }
    Some(format!("file://{}", dest.display()))
}
