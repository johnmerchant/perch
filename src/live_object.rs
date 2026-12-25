#![allow(
    unsafe_code,
    clippy::multiple_unsafe_ops_per_block,
    clippy::unnecessary_box_returns,
    clippy::float_cmp,
    clippy::too_many_arguments,
    reason = "cxx-qt needs unsafe extern C++, generates unsafe glue and takes no attribute on its bridge"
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
        #[qinvokable]
        #[cxx_name = "windowExposed"]
        unsafe fn window_exposed(self: &LiveWall, window: *mut QWindow) -> bool;
    }

    extern "RustQt" {
        #[qobject]
        #[qml_element]
        #[qproperty(QString, config_json, cxx_name = "configJson", READ, WRITE = set_config_json, NOTIFY)]
        #[qproperty(bool, connected, READ, WRITE = set_connected, NOTIFY)]
        #[qproperty(QVariant, stats, READ, WRITE = set_stats, NOTIFY)]
        #[qproperty(QVariant, camera_state, cxx_name = "cameraState", READ, WRITE = set_camera_state, NOTIFY)]
        #[qproperty(QVariant, recent_reviews, cxx_name = "recentReviews", READ, WRITE = set_recent_reviews, NOTIFY)]
        #[qproperty(QString, motion_text, cxx_name = "motionText")]
        #[qproperty(QString, layout, READ, WRITE = set_layout, NOTIFY)]
        #[qproperty(QString, group, READ, WRITE = set_group, NOTIFY)]
        #[qproperty(i32, columns)]
        #[qproperty(QStringList, groups)]
        #[qproperty(QStringList, members)]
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

        #[qinvokable]
        #[cxx_name = "groupTitle"]
        fn group_title(&self, group: &QString) -> QString;

        #[qinvokable]
        fn placement(
            &self,
            camera: &QString,
            columns: i32,
            width: f64,
            height: f64,
            margin: f64,
            min_width: f64,
            rebinds_on_revision: i32,
        ) -> QRectF;

        #[qinvokable]
        #[cxx_name = "wallHeight"]
        fn wall_height(
            &self,
            columns: i32,
            width: f64,
            height: f64,
            margin: f64,
            min_width: f64,
            rebinds_on_revision: i32,
        ) -> f64;

        #[qinvokable]
        #[cxx_name = "isWide"]
        fn is_wide(&self, camera: &QString, rebinds_on_revision: i32) -> bool;

        #[qinvokable]
        #[cxx_name = "setWide"]
        fn set_wide(self: Pin<&mut Self>, camera: &QString, on: bool);

        #[qinvokable]
        #[cxx_name = "beginDrag"]
        fn begin_drag(self: Pin<&mut Self>, camera: &QString);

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

        #[qinvokable]
        #[cxx_name = "endDrag"]
        fn end_drag(self: Pin<&mut Self>);

        #[qinvokable]
        #[cxx_name = "resetOrder"]
        fn reset_order(self: Pin<&mut Self>);

        #[qinvokable]
        fn activity(&self, camera: &QString, rebinds_on_revision: i32) -> QString;

        #[qinvokable]
        fn happening(&self, camera: &QString, rebinds_on_revision: i32) -> QString;

        #[qinvokable]
        fn neighbour(&self, camera: &QString, by: i32) -> QString;

        #[qinvokable]
        fn status(&self, camera: &QString, rebinds_on_revision: i32) -> i32;

        #[qinvokable]
        #[cxx_name = "releaseMemory"]
        fn release_memory_glibc_would_keep(&self);

        #[qinvokable]
        fn adjustment(&self, camera: &QString, kind: &QString, rebinds_on_revision: i32) -> f64;

        #[qinvokable]
        #[cxx_name = "setAdjustment"]
        fn set_adjustment(self: Pin<&mut Self>, camera: &QString, kind: &QString, value: f64);

        #[qinvokable]
        fn adjusted(&self, camera: &QString, rebinds_on_revision: i32) -> bool;

        #[qinvokable]
        #[cxx_name = "resetAdjustments"]
        fn reset_adjustments(self: Pin<&mut Self>, camera: &QString);
    }

    extern "RustQt" {
        #[qobject]
        #[qml_element]
        #[qproperty(f64, width, READ, WRITE = set_width, NOTIFY)]
        #[qproperty(f64, height, READ, WRITE = set_height, NOTIFY)]
        #[qproperty(f64, zoom)]
        #[qproperty(f64, pan_x, cxx_name = "panX")]
        #[qproperty(f64, pan_y, cxx_name = "panY")]
        #[qproperty(bool, zoomed)]
        type ZoomPan = super::ZoomPanRust;

        #[cxx_name = "setWidth"]
        fn set_width(self: Pin<&mut Self>, value: f64);
        #[cxx_name = "setHeight"]
        fn set_height(self: Pin<&mut Self>, value: f64);

        #[qinvokable]
        #[cxx_name = "zoomBy"]
        fn zoom_by(self: Pin<&mut Self>, steps: f64);

        #[qinvokable]
        #[cxx_name = "wheelTo"]
        fn wheel_to(self: Pin<&mut Self>, degrees: f64, x: f64, y: f64);

        #[qinvokable]
        #[cxx_name = "pinchBegin"]
        fn pinch_begin(self: Pin<&mut Self>);

        #[qinvokable]
        #[cxx_name = "pinchTo"]
        fn pinch_to(self: Pin<&mut Self>, scale: f64, x: f64, y: f64);

        #[qinvokable]
        #[cxx_name = "dragBegin"]
        fn drag_begin(self: Pin<&mut Self>);

        #[qinvokable]
        #[cxx_name = "dragTo"]
        fn drag_to(self: Pin<&mut Self>, dx: f64, dy: f64);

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

#[derive(Clone)]
struct Drag {
    camera: String,
    order_before: Vec<String>,
}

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
    all_cameras: Vec<String>,
    group_list: Vec<Group>,
    aspects: std::collections::BTreeMap<String, f64>,
    arrangement: Arrangement,
    order_if_dropped_now: Vec<String>,
    drag: Option<Drag>,
    activity: Activity,
    stats_value: Value,
    state_value: Value,
    newest_fetch: u64,
}

const RELATIVE_TIMES_MOVE_ON_EVERY: std::time::Duration = std::time::Duration::from_secs(30);

fn stats_have_come(stats: &Value) -> bool {
    stats.get("cameras").is_some()
}

fn now() -> f64 {
    frigate::secs_f64(cxx_qt_lib::QDateTime::current_secs_since_epoch())
}

impl cxx_qt::Initialize for qobject::LiveWall {
    fn initialize(self: Pin<&mut Self>) {
        let qt_thread = self.qt_thread();
        std::thread::spawn(move || loop {
            std::thread::sleep(RELATIVE_TIMES_MOVE_ON_EVERY);
            let object_is_gone = qt_thread.queue(qobject::LiveWall::bump).is_err();
            if object_is_gone {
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

    fn rearrange(mut self: Pin<&mut Self>) {
        let key = self.known_group_or_all();
        let members = live::members(&self.rust().all_cameras, &self.rust().group_list, &key);
        let order = self.rust().arrangement.arranged(&key, &members);
        {
            let mut r = self.as_mut().rust_mut();
            r.order_if_dropped_now = order;
            r.drag = None;
        }
        let members = string_list(members);
        if self.members() != &members {
            self.as_mut().set_members(members);
        }
        self.bump();
    }

    fn known_group_or_all(&self) -> String {
        let group = self.rust().group.to_string();
        if self.rust().group_list.iter().any(|g| g.name == group) {
            group
        } else {
            String::new()
        }
    }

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
            r.all_cameras = cameras;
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
            if stats_have_come(&v) {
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

    fn fetch_activity(mut self: Pin<&mut Self>) {
        if !self.rust().connected || self.rust().all_cameras.is_empty() {
            return;
        }
        self.as_mut().rust_mut().newest_fetch += 1;
        let fetch = self.rust().newest_fetch;
        let cameras = self.rust().all_cameras.clone();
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
                if this.rust().newest_fetch != fetch {
                    return;
                }
                {
                    let mut r = this.as_mut().rust_mut();
                    for item in &items {
                        r.activity.see(item);
                    }
                    if let Some(s) = stats.filter(stats_have_come) {
                        let newer_came_from_the_socket = stats_have_come(&r.stats_value);
                        if !newer_came_from_the_socket {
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
        _rebinds_on_revision: i32,
    ) -> QRectF {
        let camera = camera.to_string();
        let order = match &self.rust().drag {
            Some(drag) if drag.camera == camera => &drag.order_before,
            _ => &self.rust().order_if_dropped_now,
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
        _rebinds_on_revision: i32,
    ) -> f64 {
        let room = live::Room {
            width,
            height,
            margin,
            min_width,
        };
        live::height(&self.cells(&self.rust().order_if_dropped_now, columns, room))
    }

    pub fn is_wide(&self, camera: &QString, _rebinds_on_revision: i32) -> bool {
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
        let order_before = self.rust().order_if_dropped_now.clone();
        if order_before.contains(&camera) {
            self.as_mut().rust_mut().drag = Some(Drag {
                camera,
                order_before,
            });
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
        let Some(Drag {
            camera,
            order_before,
        }) = self.rust().drag.clone()
        else {
            return;
        };
        let room = live::Room {
            width,
            height,
            margin,
            min_width,
        };
        let cells = self.cells(&order_before, columns, room);
        let Some(from) = order_before.iter().position(|c| *c == camera) else {
            return;
        };
        let Some(to) = live::drop_index(&cells, from, dx, dy) else {
            return;
        };
        let order = live::moved(&order_before, from, to);
        if order != self.rust().order_if_dropped_now {
            self.as_mut().rust_mut().order_if_dropped_now = order;
            self.bump();
        }
    }

    pub fn end_drag(mut self: Pin<&mut Self>) {
        let Some(drag) = self.as_mut().rust_mut().drag.take() else {
            return;
        };
        let key = self.known_group_or_all();
        let order = self.rust().order_if_dropped_now.clone();
        if order == drag.order_before {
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
        let key = self.known_group_or_all();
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

    pub fn activity(&self, camera: &QString, _rebinds_on_revision: i32) -> QString {
        let text =
            self.rust()
                .activity
                .text(&camera.to_string(), now(), &self.motion_text().to_string());
        QString::from(text.as_str())
    }

    pub fn happening(&self, camera: &QString, _rebinds_on_revision: i32) -> QString {
        let motion = self.motion_text().to_string();
        let text = self.rust().activity.happening(&camera.to_string(), &motion);
        QString::from(text.as_str())
    }

    pub fn neighbour(&self, camera: &QString, by: i32) -> QString {
        let r = self.rust();
        let here = camera.to_string();
        let all = if r.order_if_dropped_now.contains(&here) {
            &r.order_if_dropped_now
        } else {
            &r.all_cameras
        };
        let on: Vec<&str> = all
            .iter()
            .map(String::as_str)
            .filter(|c| {
                *c == here
                    || live::status(&r.stats_value, &r.state_value, c) != live::Status::TurnedOff
            })
            .collect();
        QString::from(live::neighbour(&on, &here, by).unwrap_or(&here))
    }

    pub fn release_memory_glibc_would_keep(&self) {
        crate::memory::give_back();
    }

    pub unsafe fn window_exposed(&self, window: *mut qobject::QWindow) -> bool {
        // SAFETY: QML passes its own window, alive while it asks.
        unsafe { window.as_ref() }.is_none_or(crate::native::ffi::QWindow::is_exposed)
    }

    pub fn status(&self, camera: &QString, _rebinds_on_revision: i32) -> i32 {
        live::status(
            &self.rust().stats_value,
            &self.rust().state_value,
            &camera.to_string(),
        ) as i32
    }

    pub fn adjustment(&self, camera: &QString, kind: &QString, _rebinds_on_revision: i32) -> f64 {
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

    pub fn adjusted(&self, camera: &QString, _rebinds_on_revision: i32) -> bool {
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

const ZOOM_PER_STEP: f64 = 1.25;
const WHEEL_NOTCH_DEGREES: f64 = 15.0;

pub struct ZoomPanRust {
    width: f64,
    height: f64,
    zoom: f64,
    pan_x: f64,
    pan_y: f64,
    zoomed: bool,
    view: View,
    view_when_gesture_began: View,
    wheel_degrees: f64,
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
            view_when_gesture_began: View::default(),
            wheel_degrees: 0.0,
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
        self.zoom_at(from, ZOOM_PER_STEP.powf(steps), x, y);
    }

    pub fn wheel_to(mut self: Pin<&mut Self>, degrees: f64, x: f64, y: f64) {
        let delta = degrees - self.rust().wheel_degrees;
        self.as_mut().rust_mut().wheel_degrees = degrees;
        let from = self.rust().view;
        self.zoom_at(from, ZOOM_PER_STEP.powf(delta / WHEEL_NOTCH_DEGREES), x, y);
    }

    pub fn pinch_begin(mut self: Pin<&mut Self>) {
        let view = self.rust().view;
        self.as_mut().rust_mut().view_when_gesture_began = view;
    }

    pub fn pinch_to(self: Pin<&mut Self>, scale: f64, x: f64, y: f64) {
        let start = self.rust().view_when_gesture_began;
        let current = self.rust().view;
        let target_zoom = start.zoom * scale;
        self.zoom_at(current, target_zoom / current.zoom, x, y);
    }

    pub fn drag_begin(mut self: Pin<&mut Self>) {
        let view = self.rust().view;
        self.as_mut().rust_mut().view_when_gesture_began = view;
    }

    pub fn drag_to(self: Pin<&mut Self>, dx: f64, dy: f64) {
        let view =
            self.rust()
                .view_when_gesture_began
                .dragged(dx, dy, *self.width(), *self.height());
        self.show(view);
    }

    pub fn reset(self: Pin<&mut Self>) {
        self.show(View::default());
    }
}
