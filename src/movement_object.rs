//! `MovementModel`: where tracked objects moved, as a list model for QML.
//! One element does the work for each part of the Movement view and of a
//! tracked object's tracking details, chosen by `view`:
//!
//! - `tracks`: the objects shown, each with its path as SVG path data in a
//!   `drawWidth` × `drawHeight` area, its colour, and its start and end.
//! - `labels`: each label of the day's objects, with its count and colour.
//! - `hours`: the day's objects by hour, one row per label, as stacked bars
//!   in a `drawWidth` × `drawHeight` chart.
//! - `lifecycle`: a tracked object's timeline (`timeline`), each step with
//!   its time, offset into the clip, score, area and box.
//!
//! The logic is in `movement`; this holds the inputs and builds the rows.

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
        include!("cxx-qt-lib/qmodelindex.h");
        type QModelIndex = cxx_qt_lib::QModelIndex;
        include!("cxx-qt-lib/qhash.h");
        type QHash_i32_QByteArray = cxx_qt_lib::QHash<cxx_qt_lib::QHashPair_i32_QByteArray>;
        include!("cxx-qt-lib/qpoint.h");
        type QPointF = cxx_qt_lib::QPointF;
    }

    unsafe extern "C++Qt" {
        include!(<QtCore/QAbstractListModel>);
        #[qobject]
        type QAbstractListModel;
    }

    extern "RustQt" {
        #[qobject]
        #[base = QAbstractListModel]
        #[qml_element]
        /// tracks, labels, hours or lifecycle.
        #[qproperty(QString, view)]
        /// Frigate's tracked objects (`/api/events`): a list.
        #[qproperty(QVariant, events)]
        /// One tracked object (`/api/events/{id}`), in place of `events`.
        #[qproperty(QVariant, object)]
        /// A tracked object's timeline (`/api/timeline`): a list.
        #[qproperty(QVariant, timeline)]
        /// When the tracked object's clip starts (Unix seconds), for the
        /// lifecycle's offsets.
        #[qproperty(f64, clip_start, cxx_name = "clipStart")]
        /// The day's local midnight (Unix seconds); 0 for no day.
        #[qproperty(f64, day)]
        /// Labels left out, comma-separated.
        #[qproperty(QString, hidden)]
        /// The hours chosen, first and last in either order; -1 for all.
        #[qproperty(i32, hour_from, cxx_name = "hourFrom")]
        #[qproperty(i32, hour_to, cxx_name = "hourTo")]
        /// Leave out objects that stayed put.
        #[qproperty(bool, hide_stationary, cxx_name = "hideStationary")]
        /// The colours chosen in Settings (`label=#rrggbb`, comma-separated).
        #[qproperty(QString, colours)]
        /// The area paths, boxes and bars are drawn in, in pixels.
        #[qproperty(f64, draw_width, cxx_name = "drawWidth")]
        #[qproperty(f64, draw_height, cxx_name = "drawHeight")]
        /// Rows.
        #[qproperty(i32, count)]
        /// Objects shown, whatever the view.
        #[qproperty(i32, shown)]
        /// The busiest hour (0..23) and how many it saw; -1 and 0 if none.
        #[qproperty(i32, busiest_hour, cxx_name = "busiestHour")]
        #[qproperty(i32, busiest_count, cxx_name = "busiestCount")]
        /// The hours chosen, on the chart: where and how wide; width 0 when
        /// all are.
        #[qproperty(f64, selection_x, cxx_name = "selectionX")]
        #[qproperty(f64, selection_width, cxx_name = "selectionWidth")]
        /// Now, on the chart; -1 when the day is not today.
        #[qproperty(f64, now_x, cxx_name = "nowX")]
        type MovementModel = super::MovementModelRust;

        /// The path passing nearest (x, y) in the drawing, within a few
        /// pixels: its tracked object's id, or "".
        #[qinvokable]
        fn nearest(&self, x: f64, y: f64) -> QString;

        /// The hour (0..23) at `x` on the chart.
        #[qinvokable]
        #[cxx_name = "hourAt"]
        fn hour_at(&self, x: f64) -> i32;

        /// Where a tracked object was at `time` (Unix seconds), in the
        /// drawing; (-1, -1) without a path.
        #[qinvokable]
        #[cxx_name = "pointAt"]
        fn point_at(&self, id: &QString, time: f64) -> QPointF;

        /// How many objects the chart shows in `hour` (0..23).
        #[qinvokable]
        #[cxx_name = "hourCount"]
        fn hour_count(&self, hour: i32) -> i32;

        /// When the tracked object with this id started (Unix seconds); 0
        /// if it isn't one of `events`.
        #[qinvokable]
        #[cxx_name = "startOf"]
        fn start_of(&self, id: &QString) -> f64;

        /// The tracked object with this id has a clip.
        #[qinvokable]
        #[cxx_name = "hasClip"]
        fn has_clip(&self, id: &QString) -> bool;

        /// The tracked object with this id, as Frigate gave it.
        #[qinvokable]
        #[cxx_name = "eventFor"]
        fn event_for(&self, id: &QString) -> QVariant;

        /// `hidden` with `label` shown or not.
        #[qinvokable]
        #[cxx_name = "withLabel"]
        fn with_label(&self, hidden: &QString, label: &QString, shown: bool) -> QString;
    }

    unsafe extern "RustQt" {
        #[qinvokable]
        #[cxx_override]
        fn data(self: &MovementModel, index: &QModelIndex, role: i32) -> QVariant;

        #[qinvokable]
        #[cxx_override]
        #[cxx_name = "roleNames"]
        fn role_names(self: &MovementModel) -> QHash_i32_QByteArray;

        #[qinvokable]
        #[cxx_override]
        #[cxx_name = "rowCount"]
        fn row_count(self: &MovementModel, parent: &QModelIndex) -> i32;
    }

    extern "RustQt" {
        #[inherit]
        #[cxx_name = "beginResetModel"]
        unsafe fn begin_reset_model(self: Pin<&mut MovementModel>);

        #[inherit]
        #[cxx_name = "endResetModel"]
        unsafe fn end_reset_model(self: Pin<&mut MovementModel>);
    }

    impl cxx_qt::Initialize for MovementModel {}
    impl cxx_qt::Threading for MovementModel {}
}

use crate::movement::{self, Filter, Track};
use crate::variant::from_variant;
use crate::variant::to_variant;
use core::pin::Pin;
use cxx_qt::{CxxQtType, Threading};
use cxx_qt_lib::{
    QByteArray, QColor, QHash, QHashPair_i32_QByteArray, QModelIndex, QPointF, QRectF, QString,
    QVariant,
};
use serde_json::Value;

/// How near (pixels) the pointer must be to a path to pick it.
const PICK: f64 = 10.0;

#[derive(Default)]
pub struct MovementModelRust {
    view: QString,
    events: QVariant,
    object: QVariant,
    timeline: QVariant,
    clip_start: f64,
    day: f64,
    hidden: QString,
    hour_from: i32,
    hour_to: i32,
    hide_stationary: bool,
    colours: QString,
    draw_width: f64,
    draw_height: f64,
    count: i32,
    shown: i32,
    busiest_hour: i32,
    busiest_count: i32,
    selection_x: f64,
    selection_width: f64,
    now_x: f64,

    /// Parsed from `events`, when it changes.
    tracks: Vec<Track>,
    events_json: Vec<Value>,
    rows: Vec<Row>,
    /// Each row's path in the drawing, for picking.
    drawn: Vec<Vec<(f64, f64)>>,
    hour_counts: Vec<usize>,
    pending: bool,
}

/// One row, whatever the view; roles a view doesn't use stay empty.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Row {
    id: String,
    label: String,
    sub_label: String,
    colour: String,
    path: String,
    arrow: String,
    start_point: (f64, f64),
    end_point: (f64, f64),
    has_path: bool,
    start_time: f64,
    end_time: f64,
    has_clip: bool,
    stationary: bool,
    count: i32,
    included: bool,
    kind: String,
    offset: f64,
    score: f64,
    area: f64,
    bbox: (f64, f64, f64, f64),
    has_box: bool,
    zones: String,
    attribute: String,
}

const ROLES: &[&str] = &[
    "eventId",
    "label",
    "subLabel",
    "colour",
    "path",
    "arrow",
    "startPoint",
    "endPoint",
    "hasPath",
    "startTime",
    "endTime",
    "hasClip",
    "stationary",
    "count",
    "included",
    "kind",
    "offset",
    "score",
    "area",
    "box",
    "hasBox",
    "zones",
    "attribute",
];
/// Qt's first role for models' own.
const USER_ROLE: i32 = 0x0100;

fn colour(hex: &str) -> QColor {
    QColor::try_from(hex).unwrap_or_default()
}

impl Row {
    fn role(&self, name: &str) -> QVariant {
        let point = |p: (f64, f64)| QVariant::from(&QPointF::new(p.0, p.1));
        match name {
            "eventId" => QVariant::from(&QString::from(self.id.as_str())),
            "label" => QVariant::from(&QString::from(self.label.as_str())),
            "subLabel" => QVariant::from(&QString::from(self.sub_label.as_str())),
            "colour" => QVariant::from(&colour(&self.colour)),
            "path" => QVariant::from(&QString::from(self.path.as_str())),
            "arrow" => QVariant::from(&QString::from(self.arrow.as_str())),
            "startPoint" => point(self.start_point),
            "endPoint" => point(self.end_point),
            "hasPath" => QVariant::from(&self.has_path),
            "startTime" => QVariant::from(&self.start_time),
            "endTime" => QVariant::from(&self.end_time),
            "hasClip" => QVariant::from(&self.has_clip),
            "stationary" => QVariant::from(&self.stationary),
            "count" => QVariant::from(&self.count),
            "included" => QVariant::from(&self.included),
            "kind" => QVariant::from(&QString::from(self.kind.as_str())),
            "offset" => QVariant::from(&self.offset),
            "score" => QVariant::from(&self.score),
            "area" => QVariant::from(&self.area),
            "box" => {
                let (x, y, w, h) = self.bbox;
                QVariant::from(&QRectF::new(x, y, w, h))
            }
            "hasBox" => QVariant::from(&self.has_box),
            "zones" => QVariant::from(&QString::from(self.zones.as_str())),
            "attribute" => QVariant::from(&QString::from(self.attribute.as_str())),
            _ => QVariant::default(),
        }
    }
}

/// Everything a view shows, from its inputs.
pub struct Built {
    pub rows: Vec<Row>,
    pub drawn: Vec<Vec<(f64, f64)>>,
    pub shown: usize,
    pub busiest: Option<(usize, usize)>,
    pub hour_counts: Vec<usize>,
    pub selection: (f64, f64),
    pub now_x: f64,
}

pub struct Inputs<'a> {
    pub view: &'a str,
    pub tracks: &'a [Track],
    pub timeline: &'a Value,
    pub clip_start: f64,
    pub filter: Filter,
    pub colours: &'a str,
    pub size: (f64, f64),
    pub now: f64,
}

/// Arrowheads in proportion to the drawing, within reason.
fn arrow_size(w: f64, h: f64) -> f64 {
    (w.min(h) * 0.025).clamp(6.0, 14.0)
}

/// The rows and summary a view shows, from its inputs.
#[allow(clippy::many_single_char_names)]
pub fn build(i: &Inputs) -> Built {
    let (w, h) = i.size;
    let f = &i.filter;
    let shown = movement::shown(i.tracks, f);
    let bins = movement::hourly(i.tracks, f);
    let busiest = movement::busiest(&bins);
    let selection = match movement::hour_range(f.hours) {
        #[allow(clippy::cast_precision_loss)]
        Some((a, b)) if w.is_finite() => (a as f64 * w / 24.0, (b + 1 - a) as f64 * w / 24.0),
        _ => (0.0, 0.0),
    };
    let now_x = if f.day > 0.0 && (f.day..f.day + 86_400.0).contains(&i.now) && w.is_finite() {
        (i.now - f.day) / 86_400.0 * w
    } else {
        -1.0
    };
    let colour = |label: &str| movement::colour(i.colours, label);
    let mut drawn = Vec::new();
    let rows: Vec<Row> = match i.view {
        "tracks" => shown
            .iter()
            .map(|&n| {
                let t = &i.tracks[n];
                let pts = movement::scaled(&t.points, w, h);
                let row = Row {
                    id: t.id.clone(),
                    label: t.label.clone(),
                    sub_label: t.sub_label.clone(),
                    colour: colour(&t.label),
                    path: movement::smooth_svg(&pts),
                    arrow: movement::arrow_svg(&pts, arrow_size(w, h)),
                    start_point: pts.first().copied().unwrap_or((-1.0, -1.0)),
                    end_point: pts.last().copied().unwrap_or((-1.0, -1.0)),
                    has_path: !pts.is_empty(),
                    start_time: t.start,
                    end_time: t.end.unwrap_or(-1.0),
                    has_clip: t.has_clip,
                    stationary: t.stationary,
                    ..Row::default()
                };
                drawn.push(pts);
                row
            })
            .collect(),
        "labels" => movement::label_counts(i.tracks, f)
            .into_iter()
            .map(|(label, n)| Row {
                colour: colour(&label),
                count: i32::try_from(n).unwrap_or(i32::MAX),
                included: !f.hidden.contains(&label),
                label,
                ..Row::default()
            })
            .collect(),
        "hours" => {
            let order: Vec<String> = movement::label_counts(i.tracks, f)
                .into_iter()
                .map(|(l, _)| l)
                .filter(|l| !f.hidden.contains(l))
                .collect();
            let bars = movement::bars_svg(&bins, &order, w, h);
            order
                .into_iter()
                .zip(bars)
                .map(|(label, path)| Row {
                    colour: colour(&label),
                    label,
                    path,
                    ..Row::default()
                })
                .collect()
        }
        "lifecycle" => movement::lifecycle(i.timeline, i.clip_start)
            .into_iter()
            .map(|s| {
                let b = s.bbox.unwrap_or_default();
                Row {
                    has_box: s.bbox.is_some(),
                    bbox: (b[0] * w, b[1] * h, b[2] * w, b[3] * h),
                    kind: s.kind,
                    start_time: s.time,
                    offset: s.offset,
                    score: s.score,
                    area: s.area,
                    zones: s.zones.join(", "),
                    attribute: s.attribute,
                    ..Row::default()
                }
            })
            .collect(),
        _ => Vec::new(),
    };
    Built {
        rows,
        drawn,
        shown: shown.len(),
        busiest,
        hour_counts: bins.iter().map(|b| b.values().sum()).collect(),
        selection,
        now_x,
    }
}

fn now() -> f64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0.0, |d| d.as_secs_f64())
}

fn labels(hidden: &str) -> std::collections::BTreeSet<String> {
    hidden
        .split(',')
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .map(str::to_owned)
        .collect()
}

impl cxx_qt::Initialize for qobject::MovementModel {
    fn initialize(mut self: Pin<&mut Self>) {
        self.as_mut().rust_mut().hour_from = -1;
        self.as_mut().rust_mut().hour_to = -1;
        self.as_mut().rust_mut().busiest_hour = -1;
        self.as_mut().rust_mut().now_x = -1.0;
        self.as_mut()
            .on_events_changed(|mut this| {
                let events = from_variant(this.events());
                let list = events.as_array().cloned().unwrap_or_default();
                this.as_mut().rust_mut().tracks = movement::tracks(&events);
                this.as_mut().rust_mut().events_json = list;
                this.schedule();
            })
            .release();
        self.as_mut()
            .on_object_changed(|mut this| {
                let one = from_variant(this.object());
                let list = if one.is_object() {
                    vec![one]
                } else {
                    Vec::new()
                };
                let events = Value::Array(list.clone());
                this.as_mut().rust_mut().tracks = movement::tracks(&events);
                this.as_mut().rust_mut().events_json = list;
                this.schedule();
            })
            .release();
        macro_rules! rebuild_on {
            ($($signal:ident),*) => {$(
                self.as_mut().$signal(|this| this.schedule()).release();
            )*};
        }
        rebuild_on!(
            on_view_changed,
            on_timeline_changed,
            on_clip_start_changed,
            on_day_changed,
            on_hidden_changed,
            on_hour_from_changed,
            on_hour_to_changed,
            on_hide_stationary_changed,
            on_colours_changed,
            on_draw_width_changed,
            on_draw_height_changed
        );
    }
}

impl qobject::MovementModel {
    /// Rebuild once, after every input a QML change sets is set.
    fn schedule(mut self: Pin<&mut Self>) {
        if self.rust().pending {
            return;
        }
        self.as_mut().rust_mut().pending = true;
        let _ = self.qt_thread().queue(|mut this| {
            this.as_mut().rust_mut().pending = false;
            this.rebuild();
        });
    }

    fn rebuild(mut self: Pin<&mut Self>) {
        let r = self.rust();
        let built = build(&Inputs {
            view: &r.view.to_string(),
            tracks: &r.tracks,
            timeline: &from_variant(&r.timeline),
            clip_start: r.clip_start,
            filter: Filter {
                day: r.day,
                hidden: labels(&r.hidden.to_string()),
                hours: Some((r.hour_from, r.hour_to)),
                hide_stationary: r.hide_stationary,
            },
            colours: &r.colours.to_string(),
            size: (r.draw_width, r.draw_height),
            now: now(),
        });
        let int = |n: usize| i32::try_from(n).unwrap_or(i32::MAX);
        if built.rows != self.rust().rows {
            // SAFETY: the reset brackets the change to the rows, on the Qt
            // thread, as QAbstractItemModel requires.
            unsafe { self.as_mut().begin_reset_model() };
            self.as_mut().rust_mut().rows = built.rows;
            // SAFETY: as above, closing the reset.
            unsafe { self.as_mut().end_reset_model() };
        }
        self.as_mut().rust_mut().drawn = built.drawn;
        self.as_mut().rust_mut().hour_counts = built.hour_counts;
        let rows = int(self.rust().rows.len());
        self.as_mut().set_count(rows);
        self.as_mut().set_shown(int(built.shown));
        let (hour, n) = built.busiest.map_or((-1, 0), |(h, n)| (int(h), int(n)));
        self.as_mut().set_busiest_hour(hour);
        self.as_mut().set_busiest_count(n);
        self.as_mut().set_selection_x(built.selection.0);
        self.as_mut().set_selection_width(built.selection.1);
        self.as_mut().set_now_x(built.now_x);
    }

    pub fn nearest(&self, x: f64, y: f64) -> QString {
        let r = self.rust();
        movement::nearest(&r.drawn, (x, y), PICK)
            .and_then(|i| r.rows.get(i))
            .map_or_else(QString::default, |row| QString::from(row.id.as_str()))
    }

    pub fn hour_at(&self, x: f64) -> i32 {
        let w = self.rust().draw_width;
        if !(w > 0.0 && x.is_finite()) {
            return 0;
        }
        #[allow(clippy::cast_possible_truncation)]
        let h = (x / w * 24.0).floor().clamp(0.0, 23.0) as i32;
        h
    }

    pub fn hour_count(&self, hour: i32) -> i32 {
        usize::try_from(hour)
            .ok()
            .and_then(|h| self.rust().hour_counts.get(h))
            .map_or(0, |&n| i32::try_from(n).unwrap_or(i32::MAX))
    }

    fn track(&self, id: &QString) -> Option<&Track> {
        let id = id.to_string();
        self.rust().tracks.iter().find(|t| t.id == id)
    }

    pub fn start_of(&self, id: &QString) -> f64 {
        self.track(id).map_or(0.0, |t| t.start)
    }

    pub fn has_clip(&self, id: &QString) -> bool {
        self.track(id).is_some_and(|t| t.has_clip)
    }

    pub fn point_at(&self, id: &QString, time: f64) -> QPointF {
        let r = self.rust();
        let id = id.to_string();
        r.tracks
            .iter()
            .find(|t| t.id == id)
            .and_then(|t| movement::position_at(&t.points, time))
            .map_or_else(
                || QPointF::new(-1.0, -1.0),
                |(x, y)| QPointF::new(x * r.draw_width, y * r.draw_height),
            )
    }

    pub fn event_for(&self, id: &QString) -> QVariant {
        let id = id.to_string();
        self.rust()
            .events_json
            .iter()
            .find(|e| e["id"].as_str() == Some(id.as_str()))
            .map_or_else(QVariant::default, to_variant)
    }

    pub fn with_label(&self, hidden: &QString, label: &QString, shown: bool) -> QString {
        let mut set = labels(&hidden.to_string());
        let label = label.to_string();
        if shown {
            set.remove(&label);
        } else if !label.is_empty() && !label.contains(',') {
            set.insert(label);
        }
        QString::from(set.into_iter().collect::<Vec<_>>().join(",").as_str())
    }

    pub fn data(&self, index: &QModelIndex, role: i32) -> QVariant {
        let row = usize::try_from(index.row()).ok();
        let name = usize::try_from(role - USER_ROLE)
            .ok()
            .and_then(|r| ROLES.get(r));
        match (row.and_then(|r| self.rust().rows.get(r)), name) {
            (Some(row), Some(name)) => row.role(name),
            _ => QVariant::default(),
        }
    }

    pub fn role_names(&self) -> QHash<QHashPair_i32_QByteArray> {
        let mut roles = QHash::<QHashPair_i32_QByteArray>::default();
        for (n, name) in (USER_ROLE..).zip(ROLES) {
            roles.insert(n, QByteArray::from(*name));
        }
        roles
    }

    pub fn row_count(&self, _parent: &QModelIndex) -> i32 {
        i32::try_from(self.rust().rows.len()).unwrap_or(i32::MAX)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn inputs<'a>(view: &'a str, tracks: &'a [Track], timeline: &'a Value) -> Inputs<'a> {
        Inputs {
            view,
            tracks,
            timeline,
            clip_start: 100.0,
            filter: Filter {
                day: 1000.0,
                hours: Some((-1, -1)),
                ..Filter::default()
            },
            colours: "car=#000000",
            size: (240.0, 100.0),
            now: 1000.0 + 43_200.0,
        }
    }

    #[test]
    fn views_build_their_rows() {
        let tracks = movement::tracks(&json!([
            {"id": "a", "label": "person", "start_time": 1000.0 + 3600.0, "end_time": 1000.0 + 3700.0,
             "data": {"path_data": [[[0.0, 0.0], 1.0], [[0.5, 0.5], 2.0]]}},
            {"id": "b", "label": "car", "start_time": 1000.0 + 7300.0, "data": {}},
        ]));
        let none = Value::Null;
        let b = build(&inputs("tracks", &tracks, &none));
        assert_eq!(b.rows.len(), 2);
        assert_eq!(b.rows[0].start_point, (0.0, 0.0));
        assert_eq!(b.rows[0].end_point, (120.0, 50.0));
        assert!(b.rows[0].path.starts_with("M 0.0 0.0 C"));
        assert!(!b.rows[1].has_path);
        assert_eq!(b.rows[1].end_time, -1.0);
        assert_eq!(b.rows[1].colour, "#000000");
        assert_eq!(b.drawn.len(), 2);
        assert_eq!(b.now_x, 120.0);
        assert_eq!(b.selection, (0.0, 0.0));

        let mut i = inputs("hours", &tracks, &none);
        i.filter.hours = Some((2, 1));
        let b = build(&i);
        assert_eq!(b.selection, (10.0, 20.0));
        assert_eq!(b.rows.len(), 2);
        assert_eq!(b.busiest, Some((1, 1)));

        let b = build(&inputs("labels", &tracks, &none));
        assert_eq!(b.rows.iter().map(|r| r.count).sum::<i32>(), 2);

        let tl = json!([{"timestamp": 104.0, "class_type": "visible", "data": {"box": [0.5, 0.5, 0.25, 0.5]}}]);
        let b = build(&inputs("lifecycle", &tracks, &tl));
        assert_eq!(b.rows[0].offset, 4.0);
        assert_eq!(b.rows[0].bbox, (120.0, 50.0, 60.0, 50.0));
        assert_eq!(
            build(&inputs("other", &tracks, &tl)).rows,
            Vec::<Row>::new()
        );
    }

    #[test]
    fn hidden_labels_toggle() {
        assert_eq!(
            labels(" car, ,dog"),
            ["car".to_owned(), "dog".to_owned()].into()
        );
    }
}
