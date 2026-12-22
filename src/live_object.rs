//! QML elements for the Live grid and the camera view (rules in `live`):
//!
//! - `LiveWall` (`App.live`): Frigate's camera groups and the one shown,
//!   the user's arrangement of each (order, wide tiles, columns) and where
//!   each tile goes, a drag in progress, each camera's latest activity and
//!   status, and its picture adjustments.
//! - `ZoomPan`: one view's digital zoom and pan.

// cxx-qt's bridge needs `unsafe extern "C++"` and generates unsafe FFI glue,
// and it takes no attribute on the bridge module, so the crate's
// `unsafe_code = "deny"` is lifted for this file only. The generated code
// also boxes the Rust struct and compares f64 properties for changes.
#![allow(
    unsafe_code,
    clippy::multiple_unsafe_ops_per_block,
    clippy::unnecessary_box_returns,
    clippy::float_cmp,
    clippy::too_many_arguments
)]

#[cxx_qt::bridge]
pub mod qobject {
    unsafe extern "C++" {
        include!("cxx-qt-lib/qstring.h");
        type QString = cxx_qt_lib::QString;
        include!("cxx-qt-lib/qstringlist.h");
        type QStringList = cxx_qt_lib::QStringList;
        include!("cxx-qt-lib/qvariant.h");
        type QVariant = cxx_qt_lib::QVariant;
        include!("cxx-qt-lib/qrectf.h");
        type QRectF = cxx_qt_lib::QRectF;
        include!(<QtGui/QWindow>);
        type QWindow = crate::native::ffi::QWindow;
    }

    unsafe extern "RustQt" {
        /// Whether `window` is on screen. QML can see a window hidden but
        /// not one minimized (Wayland tells an application only that it is
        /// suspended, which Qt reports as not exposed): tiles ask this.
        ///
        /// # Safety
        /// `window` is null or a live window, as QML passes it.
        #[qinvokable]
        #[cxx_name = "windowExposed"]
        unsafe fn window_exposed(self: &LiveWall, window: *mut QWindow) -> bool;
    }

    extern "RustQt" {
        #[qobject]
        #[qml_element]
        /// Frigate's config (`FrigateClient.configJson`).
        #[qproperty(QString, config_json, cxx_name = "configJson", READ, WRITE = set_config_json, NOTIFY)]
        /// Connected to Frigate: the latest activity is fetched then.
        #[qproperty(bool, connected, READ, WRITE = set_connected, NOTIFY)]
        /// Frigate's stats (`FrigateClient.stats`), for each camera's status.
        #[qproperty(QVariant, stats, READ, WRITE = set_stats, NOTIFY)]
        /// Every camera's live state (`FrigateClient.cameraState`).
        #[qproperty(QVariant, camera_state, cxx_name = "cameraState", READ, WRITE = set_camera_state, NOTIFY)]
        /// Review items from the event socket (`FrigateClient.recentReviews`).
        #[qproperty(QVariant, recent_reviews, cxx_name = "recentReviews", READ, WRITE = set_recent_reviews, NOTIFY)]
        /// What a review item with no objects is called.
        #[qproperty(QString, motion_text, cxx_name = "motionText")]
        /// The arrangement, as JSON to keep in the settings; changes as the
        /// user arranges.
        #[qproperty(QString, layout, READ, WRITE = set_layout, NOTIFY)]
        /// The camera group shown; "" (or one Frigate no longer has) for
        /// every camera.
        #[qproperty(QString, group, READ, WRITE = set_group, NOTIFY)]
        /// Columns chosen: 0 for as many as fit, or 1 to 4.
        #[qproperty(i32, columns)]
        /// Camera group names, in Frigate's order.
        #[qproperty(QStringList, groups)]
        /// The group's cameras, in Frigate's order: one tile each. Where
        /// each goes is `placement`, so arranging moves tiles without
        /// making them again.
        #[qproperty(QStringList, members)]
        /// Bumped when anything the invokables answer changes, and every
        /// half minute for the times: pass it to them so bindings follow.
        #[qproperty(i32, revision)]
        type LiveWall = super::LiveWallRust;

        #[cxx_name = "setConfigJson"]
        fn set_config_json(self: Pin<&mut Self>, value: QString);
        #[cxx_name = "setConnected"]
        fn set_connected(self: Pin<&mut Self>, value: bool);
        #[cxx_name = "setStats"]
        fn set_stats(self: Pin<&mut Self>, value: QVariant);
        #[cxx_name = "setCameraState"]
        fn set_camera_state(self: Pin<&mut Self>, value: QVariant);
        #[cxx_name = "setRecentReviews"]
        fn set_recent_reviews(self: Pin<&mut Self>, value: QVariant);
        #[cxx_name = "setLayout"]
        fn set_layout(self: Pin<&mut Self>, value: QString);
        #[cxx_name = "setGroup"]
        fn set_group(self: Pin<&mut Self>, value: QString);

        /// A group's name as shown.
        #[qinvokable]
        #[cxx_name = "groupTitle"]
        fn group_title(&self, group: &QString) -> QString;

        /// Where `camera`'s tile goes, in pixels, in a grid `width` wide of
        /// which `height` shows at once: tiles have their cameras' shapes,
        /// with `margin` around the picture. `columns` is the choice, passed
        /// in so that a binding follows it (read inside, the grid kept its
        /// old layout); a picture is about `min_width` wide or more. A tile
        /// being dragged keeps its place (QML moves it).
        #[qinvokable]
        fn placement(
            &self,
            camera: &QString,
            columns: i32,
            width: f64,
            height: f64,
            margin: f64,
            min_width: f64,
            revision: i32,
        ) -> QRectF;

        /// How tall that grid is.
        #[qinvokable]
        #[cxx_name = "wallHeight"]
        fn wall_height(
            &self,
            columns: i32,
            width: f64,
            height: f64,
            margin: f64,
            min_width: f64,
            revision: i32,
        ) -> f64;

        /// `camera`'s tile has more room: it counts as two in its row.
        #[qinvokable]
        #[cxx_name = "isWide"]
        fn is_wide(&self, camera: &QString, revision: i32) -> bool;

        #[qinvokable]
        #[cxx_name = "setWide"]
        fn set_wide(self: Pin<&mut Self>, camera: &QString, on: bool);

        /// Start dragging `camera`'s tile.
        #[qinvokable]
        #[cxx_name = "beginDrag"]
        fn begin_drag(self: Pin<&mut Self>, camera: &QString);

        /// The dragged tile is `dx`, `dy` pixels from its place in the grid
        /// (as for `placement`): the others make room where it would land.
        #[qinvokable]
        #[cxx_name = "dragTo"]
        fn drag_to(
            self: Pin<&mut Self>,
            dx: f64,
            dy: f64,
            columns: i32,
            width: f64,
            height: f64,
            margin: f64,
            min_width: f64,
        );

        /// Drop it there, and keep the group's new order.
        #[qinvokable]
        #[cxx_name = "endDrag"]
        fn end_drag(self: Pin<&mut Self>);

        /// Back to Frigate's order for this group.
        #[qinvokable]
        #[cxx_name = "resetOrder"]
        fn reset_order(self: Pin<&mut Self>);

        /// The camera's latest activity, "Person · 2 min ago", or "".
        #[qinvokable]
        fn activity(&self, camera: &QString, revision: i32) -> QString;

        /// What goes on at the camera now, "Person", or "".
        #[qinvokable]
        fn happening(&self, camera: &QString, revision: i32) -> QString;

        /// The next (1) or previous (-1) camera, as the grid has them,
        /// without those turned off.
        #[qinvokable]
        fn neighbour(&self, camera: &QString, by: i32) -> QString;

        /// 0 not known, 1 online, 2 offline (no frames), 3 turned off.
        #[qinvokable]
        fn status(&self, camera: &QString, revision: i32) -> i32;

        /// Give the memory freed by unloaded players back to the system:
        /// glibc keeps it in each decoder thread's arena otherwise.
        #[qinvokable]
        #[cxx_name = "releaseMemory"]
        fn release_memory(&self);

        /// A picture adjustment ("brightness", "contrast", "saturation"),
        /// -1 to 1, 0 for none.
        #[qinvokable]
        fn adjustment(&self, camera: &QString, kind: &QString, revision: i32) -> f64;

        #[qinvokable]
        #[cxx_name = "setAdjustment"]
        fn set_adjustment(self: Pin<&mut Self>, camera: &QString, kind: &QString, value: f64);

        /// The camera has any adjustment.
        #[qinvokable]
        fn adjusted(&self, camera: &QString, revision: i32) -> bool;

        #[qinvokable]
        #[cxx_name = "resetAdjustments"]
        fn reset_adjustments(self: Pin<&mut Self>, camera: &QString);
    }

    extern "RustQt" {
        #[qobject]
        #[qml_element]
        /// The view's size, in pixels.
        #[qproperty(f64, width, READ, WRITE = set_width, NOTIFY)]
        #[qproperty(f64, height, READ, WRITE = set_height, NOTIFY)]
        /// 1 to 8.
        #[qproperty(f64, zoom)]
        /// Where the picture's top left goes, in pixels: shown as
        /// `point * zoom + pan`.
        #[qproperty(f64, pan_x, cxx_name = "panX")]
        #[qproperty(f64, pan_y, cxx_name = "panY")]
        /// Zoomed in at all.
        #[qproperty(bool, zoomed)]
        type ZoomPan = super::ZoomPanRust;

        #[cxx_name = "setWidth"]
        fn set_width(self: Pin<&mut Self>, value: f64);
        #[cxx_name = "setHeight"]
        fn set_height(self: Pin<&mut Self>, value: f64);

        /// Zoom by `steps` (each 1.25×; negative out) about the centre.
        #[qinvokable]
        #[cxx_name = "zoomBy"]
        fn zoom_by(self: Pin<&mut Self>, steps: f64);

        /// A wheel's total rotation is now `degrees` (WheelHandler's
        /// `rotation`), the pointer at `x`, `y`: zoom by the change there.
        #[qinvokable]
        #[cxx_name = "wheelTo"]
        fn wheel_to(self: Pin<&mut Self>, degrees: f64, x: f64, y: f64);

        /// A pinch starts.
        #[qinvokable]
        #[cxx_name = "pinchBegin"]
        fn pinch_begin(self: Pin<&mut Self>);

        /// The pinch is at `scale` of its start, centred at `x`, `y`.
        #[qinvokable]
        #[cxx_name = "pinchTo"]
        fn pinch_to(self: Pin<&mut Self>, scale: f64, x: f64, y: f64);

        /// A drag starts.
        #[qinvokable]
        #[cxx_name = "dragBegin"]
        fn drag_begin(self: Pin<&mut Self>);

        /// The drag has moved `dx`, `dy` pixels from its start.
        #[qinvokable]
        #[cxx_name = "dragTo"]
        fn drag_to(self: Pin<&mut Self>, dx: f64, dy: f64);

        /// The whole picture again.
        #[qinvokable]
        fn reset(self: Pin<&mut Self>);
    }

    impl cxx_qt::Threading for LiveWall {}
    impl cxx_qt::Initialize for LiveWall {}
}

use crate::client_object::{http, success};
use crate::frigate;
use crate::live::{self, Activity, Arrangement, Group, View};
use crate::variant::{from_variant, string_list};
use core::pin::Pin;
use cxx_qt::{CxxQtType, Threading};
use cxx_qt_lib::{QRectF, QString, QStringList, QVariant};
use serde_json::Value;

#[derive(Default)]
pub struct LiveWallRust {
    config_json: QString,
    connected: bool,
    stats: QVariant,
    camera_state: QVariant,
    recent_reviews: QVariant,
    motion_text: QString,
    layout: QString,
    group: QString,
    columns: i32,
    groups: QStringList,
    members: QStringList,
    revision: i32,
    /// Every camera on the dashboard, in Frigate's order.
    cameras: Vec<String>,
    group_list: Vec<Group>,
    /// Each camera's picture shape, where Frigate says.
    aspects: std::collections::BTreeMap<String, f64>,
    arrangement: Arrangement,
    /// The shown group's cameras as arranged; while dragging, as they
    /// would be if dropped now.
    order: Vec<String>,
    /// The camera being dragged and the order before the drag.
    drag: Option<(String, Vec<String>)>,
    activity: Activity,
    stats_value: Value,
    state_value: Value,
    /// Bumped by each fetch of the latest activity: only the newest lands.
    fetch: u64,
}

fn now() -> f64 {
    frigate::secs_f64(cxx_qt_lib::QDateTime::current_secs_since_epoch())
}

impl cxx_qt::Initialize for qobject::LiveWall {
    fn initialize(self: Pin<&mut Self>) {
        // The relative times move on: a new revision every half minute,
        // until the object is gone.
        let qt_thread = self.qt_thread();
        std::thread::spawn(move || loop {
            std::thread::sleep(std::time::Duration::from_secs(30));
            if qt_thread.queue(qobject::LiveWall::bump).is_err() {
                return;
            }
        });
    }
}

impl qobject::LiveWall {
    fn bump(mut self: Pin<&mut Self>) {
        let r = self.revision().wrapping_add(1);
        self.as_mut().set_revision(r);
    }

    /// Work out the shown group's cameras and order again.
    fn rearrange(mut self: Pin<&mut Self>) {
        // An unknown group shows all, arranged as all.
        let key = self.group_key();
        let members = live::members(&self.rust().cameras, &self.rust().group_list, &key);
        let order = self.rust().arrangement.arranged(&key, &members);
        {
            let mut r = self.as_mut().rust_mut();
            r.order = order;
            r.drag = None;
        }
        let members = string_list(members);
        if self.members() != &members {
            self.as_mut().set_members(members);
        }
        self.bump();
    }

    fn group_key(&self) -> String {
        let group = self.rust().group.to_string();
        if self.rust().group_list.iter().any(|g| g.name == group) {
            group
        } else {
            String::new()
        }
    }

    /// Keep the arrangement in `layout`, for the settings.
    fn save(mut self: Pin<&mut Self>) {
        let json = QString::from(self.rust().arrangement.to_json().as_str());
        if self.layout() != &json {
            self.as_mut().rust_mut().layout = json;
            self.as_mut().layout_changed();
        }
        self.bump();
    }

    pub fn set_config_json(mut self: Pin<&mut Self>, value: QString) {
        if self.rust().config_json == value {
            return;
        }
        let text = value.to_string();
        let parsed: Value = serde_json::from_str(&text).unwrap_or(Value::Null);
        let groups = live::groups(&parsed);
        let cameras = frigate::Config::parse(&text).cameras();
        let aspects = live::aspects(&parsed);
        {
            let mut r = self.as_mut().rust_mut();
            r.config_json = value;
            r.cameras = cameras;
            r.aspects = aspects;
            r.group_list = groups;
        }
        let names = string_list(self.rust().group_list.iter().map(|g| g.name.clone()));
        self.as_mut().set_groups(names);
        self.as_mut().config_json_changed();
        self.as_mut().rearrange();
        self.fetch_activity();
    }

    pub fn set_connected(mut self: Pin<&mut Self>, value: bool) {
        if self.rust().connected == value {
            return;
        }
        self.as_mut().rust_mut().connected = value;
        self.as_mut().connected_changed();
        self.fetch_activity();
    }

    pub fn set_stats(mut self: Pin<&mut Self>, value: QVariant) {
        let v = from_variant(&value);
        {
            let mut r = self.as_mut().rust_mut();
            r.stats = value;
            // An empty object (before any stats come) keeps what was fetched.
            if v.get("cameras").is_some() {
                r.stats_value = v;
            }
        }
        self.as_mut().stats_changed();
        self.bump();
    }

    pub fn set_camera_state(mut self: Pin<&mut Self>, value: QVariant) {
        let v = from_variant(&value);
        {
            let mut r = self.as_mut().rust_mut();
            r.camera_state = value;
            r.state_value = v;
        }
        self.as_mut().camera_state_changed();
        self.bump();
    }

    pub fn set_recent_reviews(mut self: Pin<&mut Self>, value: QVariant) {
        let items = from_variant(&value);
        let mut changed = false;
        {
            let mut r = self.as_mut().rust_mut();
            r.recent_reviews = value;
            for item in items.as_array().into_iter().flatten() {
                changed |= r.activity.see(item);
            }
        }
        self.as_mut().recent_reviews_changed();
        if changed {
            self.bump();
        }
    }

    pub fn set_layout(mut self: Pin<&mut Self>, value: QString) {
        if self.rust().layout == value {
            return;
        }
        let arrangement = Arrangement::parse(&value.to_string());
        {
            let mut r = self.as_mut().rust_mut();
            r.layout = value;
            r.arrangement = arrangement;
        }
        self.as_mut().layout_changed();
        self.rearrange();
    }

    pub fn set_group(mut self: Pin<&mut Self>, value: QString) {
        if self.rust().group == value {
            return;
        }
        self.as_mut().rust_mut().group = value;
        self.as_mut().group_changed();
        self.rearrange();
    }

    /// Each camera's latest review item, and the stats, from Frigate.
    fn fetch_activity(mut self: Pin<&mut Self>) {
        if !self.rust().connected || self.rust().cameras.is_empty() {
            return;
        }
        self.as_mut().rust_mut().fetch += 1;
        let fetch = self.rust().fetch;
        let cameras = self.rust().cameras.clone();
        let qt_thread = self.qt_thread();
        std::thread::spawn(move || {
            let get = |path: &str| -> Option<Value> {
                let (status, text) = http("GET", path, None);
                success(status)
                    .then(|| serde_json::from_str(&text).ok())
                    .flatten()
            };
            let items: Vec<Value> = cameras
                .iter()
                .filter_map(|c| {
                    let path = format!("/api/review?cameras={}&limit=1", frigate::encode(c));
                    get(&path)?.as_array()?.first().cloned()
                })
                .collect();
            let stats = get("/api/stats");
            let _ = qt_thread.queue(move |mut this| {
                if this.rust().fetch != fetch {
                    return;
                }
                {
                    let mut r = this.as_mut().rust_mut();
                    for item in &items {
                        r.activity.see(item);
                    }
                    if let Some(s) = stats.filter(|s| s.get("cameras").is_some()) {
                        // The socket's stats, when they come, are newer.
                        if r.stats_value.get("cameras").is_none() {
                            r.stats_value = s;
                        }
                    }
                }
                this.bump();
            });
        });
    }

    pub fn group_title(&self, group: &QString) -> QString {
        QString::from(frigate::title_words(&group.to_string()).as_str())
    }

    fn cells(&self, order: &[String], columns: i32, room: live::Room) -> Vec<live::Cell> {
        let r = self.rust();
        let tiles: Vec<live::Tile> = order
            .iter()
            .map(|c| {
                let aspect = r.aspects.get(c).copied().unwrap_or(0.0);
                live::Tile::new(aspect, r.arrangement.wide.contains(c))
            })
            .collect();
        live::layout(&tiles, columns, room)
    }

    pub fn placement(
        &self,
        camera: &QString,
        columns: i32,
        width: f64,
        height: f64,
        margin: f64,
        min_width: f64,
        _revision: i32,
    ) -> QRectF {
        let camera = camera.to_string();
        // The dragged tile keeps the place it had; the rest make room.
        let order = match &self.rust().drag {
            Some((dragged, before)) if *dragged == camera => before,
            _ => &self.rust().order,
        };
        let room = live::Room {
            width,
            height,
            margin,
            min_width,
        };
        let cells = self.cells(order, columns, room);
        order
            .iter()
            .position(|c| *c == camera)
            .and_then(|i| cells.get(i))
            .map_or_else(
                || QRectF::new(0.0, 0.0, 0.0, 0.0),
                |c| QRectF::new(c.x, c.y, c.width, c.height),
            )
    }

    pub fn wall_height(
        &self,
        columns: i32,
        width: f64,
        height: f64,
        margin: f64,
        min_width: f64,
        _revision: i32,
    ) -> f64 {
        let room = live::Room {
            width,
            height,
            margin,
            min_width,
        };
        live::height(&self.cells(&self.rust().order, columns, room))
    }

    pub fn is_wide(&self, camera: &QString, _revision: i32) -> bool {
        self.rust().arrangement.wide.contains(&camera.to_string())
    }

    pub fn set_wide(mut self: Pin<&mut Self>, camera: &QString, on: bool) {
        let camera = camera.to_string();
        let wide = &mut self.as_mut().rust_mut().arrangement.wide;
        let changed = if on {
            wide.insert(camera)
        } else {
            wide.remove(&camera)
        };
        if changed {
            self.save();
        }
    }

    pub fn begin_drag(mut self: Pin<&mut Self>, camera: &QString) {
        let camera = camera.to_string();
        let before = self.rust().order.clone();
        if before.contains(&camera) {
            self.as_mut().rust_mut().drag = Some((camera, before));
            self.bump();
        }
    }

    pub fn drag_to(
        mut self: Pin<&mut Self>,
        dx: f64,
        dy: f64,
        columns: i32,
        width: f64,
        height: f64,
        margin: f64,
        min_width: f64,
    ) {
        let Some((camera, before)) = self.rust().drag.clone() else {
            return;
        };
        let room = live::Room {
            width,
            height,
            margin,
            min_width,
        };
        let cells = self.cells(&before, columns, room);
        let Some(from) = before.iter().position(|c| *c == camera) else {
            return;
        };
        let Some(to) = live::drop_index(&cells, from, dx, dy) else {
            return;
        };
        let order = live::moved(&before, from, to);
        if order != self.rust().order {
            self.as_mut().rust_mut().order = order;
            self.bump();
        }
    }

    pub fn end_drag(mut self: Pin<&mut Self>) {
        let Some((_, before)) = self.as_mut().rust_mut().drag.take() else {
            return;
        };
        let key = self.group_key();
        let order = self.rust().order.clone();
        if order == before {
            self.bump();
            return;
        }
        self.as_mut()
            .rust_mut()
            .arrangement
            .order
            .insert(key, order);
        self.save();
    }

    pub fn reset_order(mut self: Pin<&mut Self>) {
        let key = self.group_key();
        if self
            .as_mut()
            .rust_mut()
            .arrangement
            .order
            .remove(&key)
            .is_some()
        {
            self.as_mut().save();
            self.rearrange();
        }
    }

    pub fn activity(&self, camera: &QString, _revision: i32) -> QString {
        let text =
            self.rust()
                .activity
                .text(&camera.to_string(), now(), &self.motion_text().to_string());
        QString::from(text.as_str())
    }

    pub fn happening(&self, camera: &QString, _revision: i32) -> QString {
        let motion = self.motion_text().to_string();
        let text = self.rust().activity.happening(&camera.to_string(), &motion);
        QString::from(text.as_str())
    }

    pub fn neighbour(&self, camera: &QString, by: i32) -> QString {
        let r = self.rust();
        let here = camera.to_string();
        let all = if r.order.contains(&here) {
            &r.order
        } else {
            &r.cameras
        };
        let on: Vec<&str> = all
            .iter()
            .map(String::as_str)
            .filter(|c| {
                *c == here || live::status(&r.stats_value, &r.state_value, c) != live::Status::Off
            })
            .collect();
        QString::from(live::neighbour(&on, &here, by).unwrap_or(&here))
    }

    pub fn release_memory(&self) {
        crate::memory::give_back();
    }

    /// # Safety
    /// `window` is null or points to a live `QWindow`.
    pub unsafe fn window_exposed(&self, window: *mut qobject::QWindow) -> bool {
        // SAFETY: QML passes its own window, alive while it asks.
        unsafe { window.as_ref() }.is_none_or(crate::native::ffi::QWindow::is_exposed)
    }

    pub fn status(&self, camera: &QString, _revision: i32) -> i32 {
        live::status(
            &self.rust().stats_value,
            &self.rust().state_value,
            &camera.to_string(),
        ) as i32
    }

    pub fn adjustment(&self, camera: &QString, kind: &QString, _revision: i32) -> f64 {
        self.rust()
            .arrangement
            .adjustment(&camera.to_string(), &kind.to_string())
    }

    pub fn set_adjustment(mut self: Pin<&mut Self>, camera: &QString, kind: &QString, value: f64) {
        let changed = self.as_mut().rust_mut().arrangement.set_adjustment(
            &camera.to_string(),
            &kind.to_string(),
            value,
        );
        if changed {
            self.save();
        }
    }

    pub fn adjusted(&self, camera: &QString, _revision: i32) -> bool {
        self.rust()
            .arrangement
            .picture
            .contains_key(&camera.to_string())
    }

    pub fn reset_adjustments(mut self: Pin<&mut Self>, camera: &QString) {
        if self
            .as_mut()
            .rust_mut()
            .arrangement
            .picture
            .remove(&camera.to_string())
            .is_some()
        {
            self.save();
        }
    }
}

// ---- ZoomPan ----------------------------------------------------------------

pub struct ZoomPanRust {
    width: f64,
    height: f64,
    zoom: f64,
    pan_x: f64,
    pan_y: f64,
    zoomed: bool,
    view: View,
    /// The view when a pinch or drag started.
    start: View,
    /// The wheel's rotation last seen.
    wheel: f64,
}

impl Default for ZoomPanRust {
    fn default() -> ZoomPanRust {
        ZoomPanRust {
            width: 0.0,
            height: 0.0,
            zoom: 1.0,
            pan_x: 0.0,
            pan_y: 0.0,
            zoomed: false,
            view: View::default(),
            start: View::default(),
            wheel: 0.0,
        }
    }
}

impl qobject::ZoomPan {
    fn show(mut self: Pin<&mut Self>, view: View) {
        self.as_mut().rust_mut().view = view;
        let (w, h) = (*self.width(), *self.height());
        let (x, y) = view.pan(w, h);
        self.as_mut().set_zoom(view.zoom);
        self.as_mut().set_pan_x(x);
        self.as_mut().set_pan_y(y);
        self.as_mut().set_zoomed(view.zoom > 1.0 + 1e-6);
    }

    pub fn set_width(mut self: Pin<&mut Self>, value: f64) {
        if self.rust().width == value {
            return;
        }
        self.as_mut().rust_mut().width = value;
        self.as_mut().width_changed();
        let view = self.rust().view;
        self.show(view);
    }

    pub fn set_height(mut self: Pin<&mut Self>, value: f64) {
        if self.rust().height == value {
            return;
        }
        self.as_mut().rust_mut().height = value;
        self.as_mut().height_changed();
        let view = self.rust().view;
        self.show(view);
    }

    fn zoom_at(self: Pin<&mut Self>, from: View, factor: f64, x: f64, y: f64) {
        let view = from.zoom_at(factor, x, y, *self.width(), *self.height());
        self.show(view);
    }

    pub fn zoom_by(self: Pin<&mut Self>, steps: f64) {
        let (x, y) = (*self.width() / 2.0, *self.height() / 2.0);
        let from = self.rust().view;
        self.zoom_at(from, 1.25_f64.powf(steps), x, y);
    }

    pub fn wheel_to(mut self: Pin<&mut Self>, degrees: f64, x: f64, y: f64) {
        let delta = degrees - self.rust().wheel;
        self.as_mut().rust_mut().wheel = degrees;
        // A notch is 15°: 1.25× each.
        let from = self.rust().view;
        self.zoom_at(from, 1.25_f64.powf(delta / 15.0), x, y);
    }

    pub fn pinch_begin(mut self: Pin<&mut Self>) {
        let view = self.rust().view;
        self.as_mut().rust_mut().start = view;
    }

    pub fn pinch_to(self: Pin<&mut Self>, scale: f64, x: f64, y: f64) {
        // From the pinch's start, so rounding doesn't add up.
        let start = self.rust().start;
        let current = self.rust().view;
        let target = start.zoom * scale;
        self.zoom_at(current, target / current.zoom, x, y);
    }

    pub fn drag_begin(mut self: Pin<&mut Self>) {
        let view = self.rust().view;
        self.as_mut().rust_mut().start = view;
    }

    pub fn drag_to(self: Pin<&mut Self>, dx: f64, dy: f64) {
        let view = self
            .rust()
            .start
            .dragged(dx, dy, *self.width(), *self.height());
        self.show(view);
    }

    pub fn reset(self: Pin<&mut Self>) {
        self.show(View::default());
    }
}
