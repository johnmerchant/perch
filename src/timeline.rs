#![allow(
    unsafe_code,
    clippy::multiple_unsafe_ops_per_block,
    clippy::unnecessary_box_returns,
    clippy::float_cmp,
    reason = "cxx-qt generates unsafe FFI glue that boxes and compares, and takes no attribute on the bridge"
)]

use crate::{frigate, model};
use serde::Serialize;
use serde_json::Value;

pub const DAY: f64 = 86_400.0;
pub const MIN_SPAN: f64 = 600.0;
pub const MAX_SPAN: f64 = DAY;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Window {
    pub start: f64,
    pub span: f64,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Bounds {
    pub now: f64,
    pub day_end: f64,
}

impl Bounds {
    pub fn limit(self, span: f64) -> f64 {
        if span >= MAX_SPAN {
            self.day_end.max(self.now)
        } else {
            let a_little = span * 0.1;
            self.now + a_little
        }
    }
}

impl Window {
    pub fn end(self) -> f64 {
        self.start + self.span
    }

    #[must_use]
    pub fn clamped(self, bounds: Bounds) -> Self {
        let span = if self.span.is_finite() {
            self.span.clamp(MIN_SPAN, MAX_SPAN)
        } else {
            MAX_SPAN
        };
        let limit = bounds.limit(span);
        let start = if self.start.is_finite() {
            self.start
        } else {
            limit - span
        };
        Self {
            start: start.min(limit - span).max(0.0),
            span,
        }
    }

    #[must_use]
    pub fn zoomed(self, factor: f64, anchor_fraction: f64, bounds: Bounds) -> Self {
        let anchor = if anchor_fraction.is_finite() {
            anchor_fraction.clamp(0.0, 1.0)
        } else {
            0.5
        };
        let factor = if factor.is_finite() && factor > 0.0 {
            factor
        } else {
            1.0
        };
        let at = self.start + anchor * self.span;
        let span = (self.span * factor).clamp(MIN_SPAN, MAX_SPAN);
        Self {
            start: at - anchor * span,
            span,
        }
        .clamped(bounds)
    }

    #[must_use]
    pub fn panned(self, seconds: f64, bounds: Bounds) -> Self {
        let seconds = if seconds.is_finite() { seconds } else { 0.0 };
        Self {
            start: self.start + seconds,
            span: self.span,
        }
        .clamped(bounds)
    }

    #[must_use]
    pub fn followed(self, previous: f64, position: f64, bounds: Bounds) -> Self {
        let right_edge = self.end() - self.span * 0.02;
        let was_shown = previous >= self.start && previous <= self.end();
        if was_shown && position > previous && position >= right_edge {
            Self {
                start: position - self.span * 0.05,
                span: self.span,
            }
            .clamped(bounds)
        } else {
            self
        }
    }

    #[must_use]
    pub fn revealing(self, t: f64, bounds: Bounds) -> Self {
        let margin = self.span * 0.02;
        if !t.is_finite() || (t >= self.start + margin && t <= self.end() - margin) {
            return self;
        }
        let a_quarter_across = self.span * 0.25;
        Self {
            start: t - a_quarter_across,
            span: self.span,
        }
        .clamped(bounds)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
pub struct Tick {
    pub time: f64,
    pub major: bool,
    pub midnight: bool,
}

const LABELLED_AND_MINOR_STEPS: &[(f64, f64)] = &[
    (60.0, 15.0),
    (300.0, 60.0),
    (900.0, 300.0),
    (1800.0, 300.0),
    (3600.0, 900.0),
    (7200.0, 1800.0),
    (10_800.0, 3600.0),
    (21_600.0, 3600.0),
];
pub const LABEL_ROOM_PIXELS: f64 = 80.0;
const MAX_TICKS: usize = 400;

pub fn tick_steps(span: f64, width: f64) -> (f64, f64) {
    let scale = width / span;
    LABELLED_AND_MINOR_STEPS
        .iter()
        .copied()
        .find(|(major, _)| major * scale >= LABEL_ROOM_PIXELS)
        .unwrap_or(LABELLED_AND_MINOR_STEPS[LABELLED_AND_MINOR_STEPS.len() - 1])
}

pub fn ticks(w: Window, width: f64, local_midnights: &[f64]) -> Vec<Tick> {
    let mut out = Vec::new();
    if !(width > 0.0 && w.span > 0.0 && w.start.is_finite() && w.span.is_finite()) {
        return out;
    }
    let (major, minor) = tick_steps(w.span, width);
    let minor_per_major = (major / minor).round();
    for (i, &day) in local_midnights.iter().enumerate() {
        let day_end = local_midnights.get(i + 1).copied().unwrap_or(f64::INFINITY);
        let from = w.start.max(day);
        let to = w.end().min(day_end);
        if from > to || !day.is_finite() {
            continue;
        }
        let mut k = ((from - day) / minor).ceil();
        loop {
            let t = day + k * minor;
            if t > to || t >= day_end || out.len() >= MAX_TICKS {
                break;
            }
            out.push(Tick {
                time: t,
                major: k.rem_euclid(minor_per_major) == 0.0,
                midnight: k == 0.0,
            });
            k += 1.0;
        }
    }
    out
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Item {
    pub id: String,
    pub camera: String,
    pub start: f64,
    pub end: f64,
    pub alert: bool,
    pub labels: Vec<String>,
    pub zones: Vec<String>,
    pub thumb: String,
}

impl Item {
    pub fn from_review(r: &model::Review, thumb_path: &str, now: f64) -> Self {
        let mut labels = Vec::new();
        for l in r.data.objects.iter().chain(&r.data.audio) {
            let l = l.replace("-verified", "");
            if !labels.contains(&l) {
                labels.push(l);
            }
        }
        let end = r.end_time.unwrap_or(now).max(r.start_time);
        Self {
            id: r.id.clone(),
            camera: r.camera.clone(),
            start: r.start_time,
            end,
            alert: r.severity == model::Severity::Alert,
            labels,
            zones: r.data.zones.clone(),
            thumb: if thumb_path.is_empty() {
                String::new()
            } else {
                frigate::file_path(thumb_path)
            },
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct Card {
    #[serde(rename = "review")]
    pub id: String,
    pub camera: String,
    pub start: f64,
    pub end: f64,
    pub alert: bool,
    pub count: usize,
    pub labels: String,
    pub zones: String,
    pub thumb: String,
}

fn push_unique(list: &mut Vec<String>, items: &[String]) {
    for i in items {
        if !list.contains(i) {
            list.push(i.clone());
        }
    }
}

pub fn cards(items: &[Item], card_room_secs: f64) -> Vec<Card> {
    let card_room_secs = if card_room_secs.is_finite() {
        card_room_secs.max(0.0)
    } else {
        0.0
    };
    let mut sorted: Vec<&Item> = items.iter().filter(|i| i.start.is_finite()).collect();
    sorted.sort_by(|a, b| a.start.total_cmp(&b.start));
    let mut out: Vec<Card> = Vec::new();
    let mut labels: Vec<String> = Vec::new();
    let mut zones: Vec<String> = Vec::new();
    let mut alert_seen = false;
    for item in sorted {
        let end = if item.end.is_finite() {
            item.end.max(item.start)
        } else {
            item.start
        };
        if let Some(card) = out.last_mut() {
            if item.start < card.end.max(card.start + card_room_secs) {
                card.end = card.end.max(end);
                card.count += 1;
                if item.alert && !alert_seen {
                    alert_seen = true;
                    if !item.thumb.is_empty() {
                        card.thumb.clone_from(&item.thumb);
                    }
                }
                card.alert |= item.alert;
                push_unique(&mut labels, &item.labels);
                push_unique(&mut zones, &item.zones);
                card.labels = shown_names(&labels);
                card.zones = shown_names(&zones);
                continue;
            }
        }
        labels.clear();
        zones.clear();
        push_unique(&mut labels, &item.labels);
        push_unique(&mut zones, &item.zones);
        alert_seen = item.alert;
        out.push(Card {
            id: item.id.clone(),
            camera: item.camera.clone(),
            start: item.start,
            end,
            alert: item.alert,
            count: 1,
            labels: shown_names(&labels),
            zones: shown_names(&zones),
            thumb: item.thumb.clone(),
        });
    }
    out
}

fn shown_names(list: &[String]) -> String {
    list.iter()
        .map(|l| frigate::label_name(l))
        .collect::<Vec<_>>()
        .join(", ")
}

pub fn shown(items: &[Item], alerts: bool, detections: bool) -> impl Iterator<Item = &Item> {
    items
        .iter()
        .filter(move |i| if i.alert { alerts } else { detections })
}

pub fn counts(items: &[Item], w: Window) -> (usize, usize) {
    items
        .iter()
        .filter(|i| i.end >= w.start && i.start <= w.end())
        .fold(
            (0, 0),
            |(a, d), i| {
                if i.alert {
                    (a + 1, d)
                } else {
                    (a, d + 1)
                }
            },
        )
}

pub fn next_start<'a>(
    items: impl Iterator<Item = &'a Item>,
    position: f64,
    direction: i32,
) -> Option<f64> {
    crate::frigate::next_start(items.map(|i| i.start), position, direction)
}

const PLAYING_STARTS_EARLY_SECONDS: f64 = 5.0;
const ASKED_TIME_ROUNDED_DOWN_SECONDS: f64 = 5.0;

pub fn happening<'a>(items: impl Iterator<Item = &'a Item>, position: f64) -> String {
    let early = PLAYING_STARTS_EARLY_SECONDS + ASKED_TIME_ROUNDED_DOWN_SECONDS;
    items
        .filter(|i| i.start - early <= position && position <= i.end)
        .max_by(|a, b| {
            (a.alert, a.start)
                .partial_cmp(&(b.alert, b.start))
                .unwrap_or(std::cmp::Ordering::Equal)
        })
        .map(|i| {
            let names: Vec<_> = i.labels.iter().map(|l| frigate::label_name(l)).collect();
            names.join(", ")
        })
        .unwrap_or_default()
}

pub fn motion_scale(span: f64) -> f64 {
    const BUCKETS_ACROSS: f64 = 160.0;
    const SCALES: [f64; 5] = [30.0, 60.0, 120.0, 300.0, 600.0];
    let want = span / BUCKETS_ACROSS;
    SCALES.into_iter().find(|s| *s >= want).unwrap_or(600.0)
}

pub fn motion_range(w: Window) -> (f64, f64) {
    let from = ((w.start - w.span / 2.0) / w.span).floor() * w.span;
    let three_spans = 3.0 * w.span;
    (from, from + three_spans)
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Motion {
    pub from: f64,
    pub to: f64,
    pub spans: Vec<(f64, f64)>,
}

pub fn query_range(path: &str) -> Option<(f64, f64, f64)> {
    let query = path.split_once('?')?.1;
    let mut after = None;
    let mut before = None;
    let mut scale = 30.0;
    for pair in query.split('&') {
        let (k, v) = pair.split_once('=').unwrap_or((pair, ""));
        let v: Option<f64> = v.parse().ok().filter(|v: &f64| v.is_finite());
        match (k, v) {
            ("after", Some(v)) => after = Some(v),
            ("before", Some(v)) => before = Some(v),
            ("scale", Some(v)) if v > 0.0 => scale = v,
            _ => {}
        }
    }
    Some((after?, before?, scale))
}

pub fn motion(answer: &Value, from: f64, to: f64, scale: f64) -> Motion {
    let mut spans: Vec<(f64, f64)> = answer
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|b| b.get("start_time")?.as_f64())
        .filter(|t| t.is_finite())
        .map(|t| (t, t + scale))
        .collect();
    spans.sort_by(|a, b| a.0.total_cmp(&b.0));
    Motion {
        from,
        to,
        spans: joined_where_touching(spans),
    }
}

fn joined_where_touching(sorted: Vec<(f64, f64)>) -> Vec<(f64, f64)> {
    let mut out: Vec<(f64, f64)> = Vec::with_capacity(sorted.len());
    for (s, e) in sorted {
        match out.last_mut() {
            Some(last) if s <= last.1 => last.1 = last.1.max(e),
            _ => out.push((s, e.max(s))),
        }
    }
    out
}

pub const MIN_SKIP: f64 = 15.0;
pub const LAND_EARLY_SECONDS: f64 = 3.0;

pub fn quiet_skip(
    position: f64,
    activity: &[(f64, f64)],
    known_end: f64,
    latest: f64,
) -> Option<f64> {
    if !position.is_finite() {
        return None;
    }
    let mut spans: Vec<(f64, f64)> = activity
        .iter()
        .copied()
        .filter(|(s, e)| s.is_finite() && e.is_finite())
        .collect();
    spans.sort_by(|a, b| a.0.total_cmp(&b.0));
    let spans = joined_where_touching(spans);
    if spans
        .iter()
        .any(|(s, e)| position >= s - LAND_EARLY_SECONDS - MIN_SKIP && position < *e)
    {
        return None;
    }
    let next = spans.iter().map(|(s, _)| *s).find(|s| *s > position);
    let target = match next {
        Some(s) if s <= known_end => s - LAND_EARLY_SECONDS,
        _ => known_end,
    }
    .min(latest);
    (target.is_finite() && target - position >= MIN_SKIP).then_some(target)
}

pub fn preview_resolution(span: f64, width: f64) -> f64 {
    const PIXELS_PER_FRAME: f64 = 4.0;
    const ROUND_SECONDS: [f64; 11] = [
        1.0, 2.0, 5.0, 10.0, 15.0, 30.0, 60.0, 120.0, 300.0, 600.0, 900.0,
    ];
    let want = if width > 0.0 {
        span / width * PIXELS_PER_FRAME
    } else {
        60.0
    };
    ROUND_SECONDS
        .into_iter()
        .find(|n| *n >= want)
        .unwrap_or(900.0)
}

pub fn round_to(t: f64, step: f64) -> f64 {
    if step > 0.0 {
        (t / step).round() * step
    } else {
        t
    }
}

pub type Frame = (String, f64);

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Preview {
    pub wanted: Option<Frame>,
    pub loading: Option<Frame>,
    pub shown: Option<Frame>,
    failed: Option<Frame>,
}

impl Preview {
    pub fn want(&mut self, frame: Option<Frame>) {
        if let (Some(new), Some(old)) = (&frame, &self.shown) {
            let old_frame_would_mislead = new.0 != old.0;
            if old_frame_would_mislead {
                self.shown = None;
            }
        }
        self.wanted = frame;
    }

    pub fn loaded(&mut self, ok: bool) {
        if let Some(frame) = self.loading.take() {
            if ok {
                if self.wanted.as_ref().is_some_and(|w| w.0 == frame.0) {
                    self.shown = Some(frame);
                }
            } else {
                self.failed = Some(frame);
            }
        }
    }

    pub fn next(&mut self) -> Option<Frame> {
        if self.loading.is_some() {
            return None;
        }
        let want = self.wanted.clone()?;
        if Some(&want) == self.shown.as_ref() || Some(&want) == self.failed.as_ref() {
            return None;
        }
        self.loading = Some(want.clone());
        Some(want)
    }
}

pub fn frame_path(camera: &str, time: f64, height: i32) -> String {
    format!(
        "/api/{}/recordings/{time:.0}/snapshot.jpg?height={height}",
        frigate::encode(camera)
    )
}

pub fn previews_supported(version: &str) -> bool {
    let mut parts = version
        .split(|c: char| !c.is_ascii_digit())
        .filter(|p| !p.is_empty())
        .map(|p| p.parse::<u32>().unwrap_or(0));
    match (parts.next(), parts.next()) {
        (Some(major), Some(minor)) => major > 0 || minor >= 15,
        _ => true,
    }
}

#[cxx_qt::bridge]
pub mod qobject {
    unsafe extern "C++" {
        include!("cxx-qt-lib/qstring.h");
        type QString = cxx_qt_lib::QString;
        include!("cxx-qt-lib/qvariant.h");
        type QVariant = cxx_qt_lib::QVariant;
        include!("cxx-qt-lib/qurl.h");
        type QUrl = cxx_qt_lib::QUrl;
    }

    extern "RustQt" {
        #[qobject]
        #[qml_element]
        #[qproperty(f64, start, READ, NOTIFY)]
        #[qproperty(f64, span, READ, NOTIFY)]
        #[qproperty(f64, scale, READ, NOTIFY)]
        #[qproperty(f64, lane_width, cxx_name = "laneWidth", READ, WRITE = set_lane_width, NOTIFY)]
        #[qproperty(f64, card_width, cxx_name = "cardWidth", READ, WRITE = set_card_width, NOTIFY)]
        #[qproperty(f64, day_start, cxx_name = "dayStart", READ, NOTIFY)]
        #[qproperty(f64, range_start, cxx_name = "rangeStart", READ, NOTIFY)]
        #[qproperty(f64, range_end, cxx_name = "rangeEnd", READ, NOTIFY)]
        #[qproperty(QString, motion_query, cxx_name = "motionQuery", READ, NOTIFY)]
        #[qproperty(f64, motion_scale, cxx_name = "motionScale", READ, NOTIFY)]
        #[qproperty(QVariant, ticks, READ, NOTIFY)]
        #[qproperty(QVariant, lanes, READ, NOTIFY)]
        #[qproperty(bool, show_alerts, cxx_name = "showAlerts", READ, WRITE = set_show_alerts, NOTIFY)]
        #[qproperty(bool, show_detections, cxx_name = "showDetections", READ, WRITE = set_show_detections, NOTIFY)]
        #[qproperty(bool, show_motion, cxx_name = "showMotion", READ, WRITE = set_show_motion, NOTIFY)]
        #[qproperty(i32, alert_count, cxx_name = "alertCount", READ, NOTIFY)]
        #[qproperty(i32, detection_count, cxx_name = "detectionCount", READ, NOTIFY)]
        #[qproperty(QString, preview_camera, cxx_name = "previewCamera", READ, NOTIFY)]
        #[qproperty(f64, preview_time, cxx_name = "previewTime", READ, NOTIFY)]
        #[qproperty(QUrl, preview_shown, cxx_name = "previewShown", READ, NOTIFY)]
        #[qproperty(QUrl, preview_loading, cxx_name = "previewLoading", READ, NOTIFY)]
        #[qproperty(QString, version)]
        #[qproperty(f64, skip_to, cxx_name = "skipTo", READ, NOTIFY)]
        type TimelineView = super::TimelineRust;

        #[cxx_name = "setLaneWidth"]
        fn set_lane_width(self: Pin<&mut Self>, width: f64);
        #[cxx_name = "setCardWidth"]
        fn set_card_width(self: Pin<&mut Self>, width: f64);
        #[cxx_name = "setShowAlerts"]
        fn set_show_alerts(self: Pin<&mut Self>, on: bool);
        #[cxx_name = "setShowDetections"]
        fn set_show_detections(self: Pin<&mut Self>, on: bool);
        #[cxx_name = "setShowMotion"]
        fn set_show_motion(self: Pin<&mut Self>, on: bool);

        #[qinvokable]
        fn open(self: Pin<&mut Self>, ts: f64, span: f64);

        #[qinvokable]
        #[cxx_name = "zoomTo"]
        fn zoom_to(self: Pin<&mut Self>, span: f64);

        #[qinvokable]
        #[cxx_name = "zoomBy"]
        fn zoom_by(self: Pin<&mut Self>, factor: f64);

        #[qinvokable]
        fn wheel(self: Pin<&mut Self>, dy: f64, dx: f64, modifiers: i32, anchor: f64);

        #[qinvokable]
        #[cxx_name = "shiftDays"]
        fn shift_days(self: Pin<&mut Self>, days: i32);

        #[qinvokable]
        #[cxx_name = "goToDay"]
        fn go_to_day(self: Pin<&mut Self>, midnight: f64);

        #[qinvokable]
        #[cxx_name = "timeAt"]
        fn time_at(&self, x: f64) -> f64;

        #[qinvokable]
        fn follow(self: Pin<&mut Self>, position: f64);

        #[qinvokable]
        fn reveal(self: Pin<&mut Self>, t: f64) -> f64;

        #[qinvokable]
        #[cxx_name = "setReviews"]
        fn set_reviews(self: Pin<&mut Self>, reviews: &QVariant);

        #[qinvokable]
        fn review(&self, id: &QString) -> QVariant;

        #[qinvokable]
        #[cxx_name = "setMotion"]
        fn set_motion(self: Pin<&mut Self>, camera: &QString, path: &QString, answer: &QVariant);

        #[qinvokable]
        #[cxx_name = "nextEvent"]
        fn next_event(&self, position: f64, direction: i32, camera: &QString) -> f64;

        #[qinvokable]
        #[cxx_name = "happeningAt"]
        fn happening_at(&self, position: f64, camera: &QString) -> QString;

        #[qinvokable]
        #[cxx_name = "checkQuiet"]
        fn check_quiet(self: Pin<&mut Self>, position: f64, camera: &QString);

        #[qinvokable]
        fn hover(self: Pin<&mut Self>, camera: &QString, time: f64);

        #[qinvokable]
        #[cxx_name = "previewLoaded"]
        fn preview_loaded(self: Pin<&mut Self>, ok: bool);
    }

    impl cxx_qt::Initialize for TimelineView {}
}

use core::pin::Pin;
use cxx_qt::CxxQtType;
use cxx_qt_lib::{QString, QUrl, QVariant};
use std::collections::BTreeMap;

use crate::variant::{from_variant, to_variant};

pub struct TimelineRust {
    start: f64,
    span: f64,
    scale: f64,
    lane_width: f64,
    card_width: f64,
    day_start: f64,
    range_start: f64,
    range_end: f64,
    motion_query: QString,
    motion_scale: f64,
    ticks: QVariant,
    lanes: QVariant,
    show_alerts: bool,
    show_detections: bool,
    show_motion: bool,
    alert_count: i32,
    detection_count: i32,
    preview_camera: QString,
    preview_time: f64,
    preview_shown: QUrl,
    preview_loading: QUrl,
    version: QString,
    skip_to: f64,

    reviews: Vec<Value>,
    items: Vec<Item>,
    motion: BTreeMap<String, Motion>,
    position: f64,
    preview: Preview,
}

impl Default for TimelineRust {
    fn default() -> Self {
        Self {
            start: 0.0,
            span: DAY,
            scale: 0.0,
            lane_width: 0.0,
            card_width: 0.0,
            day_start: 0.0,
            range_start: 0.0,
            range_end: 0.0,
            motion_query: QString::default(),
            motion_scale: 300.0,
            ticks: QVariant::default(),
            lanes: QVariant::default(),
            show_alerts: true,
            show_detections: true,
            show_motion: true,
            alert_count: 0,
            detection_count: 0,
            preview_camera: QString::default(),
            preview_time: 0.0,
            preview_shown: QUrl::default(),
            preview_loading: QUrl::default(),
            version: QString::default(),
            skip_to: 0.0,
            reviews: Vec::new(),
            items: Vec::new(),
            motion: BTreeMap::new(),
            position: 0.0,
            preview: Preview::default(),
        }
    }
}

const RECORDED_AFTER_SECONDS: f64 = 30.0;

fn now() -> f64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0.0, |d| d.as_secs_f64())
}

fn midnight(ts: f64) -> f64 {
    crate::client_object::local_midnight(ts)
}

fn next_midnight(ts: f64) -> f64 {
    midnight(midnight(ts) + DAY * 1.5)
}

fn bounds() -> Bounds {
    let now = now();
    Bounds {
        now,
        day_end: next_midnight(now),
    }
}

impl cxx_qt::Initialize for qobject::TimelineView {
    fn initialize(mut self: Pin<&mut Self>) {
        let today = midnight(now());
        self.as_mut().set_window(Window {
            start: today,
            span: DAY,
        });
        self.as_mut().relayout();
    }
}

impl qobject::TimelineView {
    pub fn set_lane_width(mut self: Pin<&mut Self>, width: f64) {
        let width = if width.is_finite() {
            width.max(0.0)
        } else {
            0.0
        };
        if self.rust().lane_width == width {
            return;
        }
        self.as_mut().rust_mut().lane_width = width;
        self.as_mut().lane_width_changed();
        self.as_mut().window_changed(true);
    }

    pub fn set_card_width(mut self: Pin<&mut Self>, width: f64) {
        let width = if width.is_finite() {
            width.max(0.0)
        } else {
            0.0
        };
        if self.rust().card_width == width {
            return;
        }
        self.as_mut().rust_mut().card_width = width;
        self.as_mut().card_width_changed();
        self.relayout();
    }

    pub fn set_show_alerts(mut self: Pin<&mut Self>, on: bool) {
        if self.rust().show_alerts != on {
            self.as_mut().rust_mut().show_alerts = on;
            self.as_mut().show_alerts_changed();
            self.relayout();
        }
    }

    pub fn set_show_detections(mut self: Pin<&mut Self>, on: bool) {
        if self.rust().show_detections != on {
            self.as_mut().rust_mut().show_detections = on;
            self.as_mut().show_detections_changed();
            self.relayout();
        }
    }

    pub fn set_show_motion(mut self: Pin<&mut Self>, on: bool) {
        if self.rust().show_motion != on {
            self.as_mut().rust_mut().show_motion = on;
            self.as_mut().show_motion_changed();
        }
    }

    fn window(&self) -> Window {
        Window {
            start: self.rust().start,
            span: self.rust().span,
        }
    }

    fn set_window(mut self: Pin<&mut Self>, w: Window) {
        let old = self.window();
        let zoomed = old.span != w.span;
        if old == w && self.rust().range_end > 0.0 {
            return;
        }
        self.as_mut().rust_mut().start = w.start;
        self.as_mut().rust_mut().span = w.span;
        self.as_mut().start_changed();
        if zoomed {
            self.as_mut().span_changed();
        }
        self.window_changed(zoomed);
    }

    fn window_changed(mut self: Pin<&mut Self>, zoomed: bool) {
        let w = self.window();
        let width = self.rust().lane_width;
        let scale = if w.span > 0.0 { width / w.span } else { 0.0 };
        if self.rust().scale != scale {
            self.as_mut().rust_mut().scale = scale;
            self.as_mut().scale_changed();
        }

        let mut midnights = vec![midnight(w.start)];
        while let Some(&last) = midnights.last() {
            if last > w.end() || midnights.len() > 4 {
                break;
            }
            midnights.push(next_midnight(last));
        }
        let ticks = serde_json::to_value(ticks(w, width, &midnights)).unwrap_or_default();
        self.as_mut().rust_mut().ticks = to_variant(&ticks);
        self.as_mut().ticks_changed();

        let day = midnight(w.start + w.span / 2.0);
        if self.rust().day_start != day {
            self.as_mut().rust_mut().day_start = day;
            self.as_mut().day_start_changed();
        }
        let (range_start, range_end) = (midnight(w.start), next_midnight(w.end() - 1.0));
        if self.rust().range_start != range_start || self.rust().range_end != range_end {
            let mut r = self.as_mut().rust_mut();
            r.range_start = range_start;
            r.range_end = range_end;
            self.as_mut().range_start_changed();
            self.as_mut().range_end_changed();
        }

        let scale = motion_scale(w.span);
        let (from, to) = motion_range(w);
        let query = QString::from(&format!("?after={from:.0}&before={to:.0}&scale={scale:.0}"));
        if self.rust().motion_query != query {
            self.as_mut().rust_mut().motion_query = query;
            self.as_mut().rust_mut().motion_scale = scale;
            self.as_mut().motion_query_changed();
            self.as_mut().motion_scale_changed();
        }

        self.as_mut().count();
        if zoomed {
            self.relayout();
        }
    }

    fn count(mut self: Pin<&mut Self>) {
        let (alerts, detections) = counts(&self.rust().items, self.window());
        let alerts = i32::try_from(alerts).unwrap_or(i32::MAX);
        let detections = i32::try_from(detections).unwrap_or(i32::MAX);
        if self.rust().alert_count != alerts {
            self.as_mut().rust_mut().alert_count = alerts;
            self.as_mut().alert_count_changed();
        }
        if self.rust().detection_count != detections {
            self.as_mut().rust_mut().detection_count = detections;
            self.as_mut().detection_count_changed();
        }
    }

    fn relayout(mut self: Pin<&mut Self>) {
        let r = self.rust();
        let card_room_secs = if r.scale > 0.0 {
            (r.card_width + 2.0) / r.scale
        } else {
            0.0
        };
        let mut by_camera: BTreeMap<&str, Vec<Item>> = BTreeMap::new();
        for item in shown(&r.items, r.show_alerts, r.show_detections) {
            by_camera
                .entry(item.camera.as_str())
                .or_default()
                .push(item.clone());
        }
        let lanes: serde_json::Map<String, Value> = by_camera
            .into_iter()
            .map(|(camera, items)| {
                (
                    camera.to_owned(),
                    serde_json::to_value(cards(&items, card_room_secs)).unwrap_or_default(),
                )
            })
            .collect();
        let lanes = to_variant(&Value::Object(lanes));
        self.as_mut().rust_mut().lanes = lanes;
        self.as_mut().lanes_changed();
    }

    pub fn open(mut self: Pin<&mut Self>, ts: f64, span: f64) {
        let span = if span.is_finite() {
            span.clamp(MIN_SPAN, MAX_SPAN)
        } else {
            MAX_SPAN
        };
        let start = if span >= MAX_SPAN {
            midnight(ts)
        } else {
            ts - span * 0.25
        };
        self.as_mut()
            .set_window(Window { start, span }.clamped(bounds()));
    }

    fn anchor(&self) -> f64 {
        let w = self.window();
        let p = self.rust().position;
        if p >= w.start && p <= w.end() && w.span > 0.0 {
            (p - w.start) / w.span
        } else {
            0.5
        }
    }

    pub fn zoom_to(mut self: Pin<&mut Self>, span: f64) {
        let w = self.window();
        if span >= MAX_SPAN && w.span < MAX_SPAN {
            let day_in_the_middle = Window {
                start: midnight(w.start + w.span / 2.0),
                span: DAY,
            };
            self.as_mut()
                .set_window(day_in_the_middle.clamped(bounds()));
            return;
        }
        let factor = span / w.span;
        let anchor = self.anchor();
        self.as_mut().set_window(w.zoomed(factor, anchor, bounds()));
    }

    pub fn zoom_by(mut self: Pin<&mut Self>, factor: f64) {
        let anchor = self.anchor();
        let w = self.window().zoomed(factor, anchor, bounds());
        self.as_mut().set_window(w);
    }

    pub fn wheel(mut self: Pin<&mut Self>, dy: f64, dx: f64, modifiers: i32, anchor: f64) {
        const QT_CONTROL_MODIFIER: i32 = 0x0400_0000;
        let w = self.window();
        let next = if modifiers & QT_CONTROL_MODIFIER != 0 {
            w.zoomed(0.8_f64.powf(dy / 120.0), anchor, bounds())
        } else {
            let notches_later = (if dx.abs() > dy.abs() { dx } else { -dy }) / 120.0;
            w.panned(notches_later * w.span * 0.1, bounds())
        };
        self.as_mut().set_window(next);
    }

    pub fn shift_days(self: Pin<&mut Self>, days: i32) {
        let w = self.window();
        let day = midnight(w.start + w.span / 2.0);
        let target = midnight(day + f64::from(days) * DAY + DAY / 2.0);
        self.go_to_day(target);
    }

    pub fn go_to_day(mut self: Pin<&mut Self>, day: f64) {
        let w = self.window();
        let current = midnight(w.start + w.span / 2.0);
        let target = midnight(day.min(now()));
        let start = w.start + (target - current);
        self.as_mut().set_window(
            Window {
                start,
                span: w.span,
            }
            .clamped(bounds()),
        );
    }

    pub fn time_at(&self, x: f64) -> f64 {
        let r = self.rust();
        if r.scale > 0.0 {
            r.start + x / r.scale
        } else {
            r.start
        }
    }

    pub fn follow(mut self: Pin<&mut Self>, position: f64) {
        let previous = self.rust().position;
        self.as_mut().rust_mut().position = position;
        if position > 0.0 {
            let w = self.window().followed(previous, position, bounds());
            self.set_window(w);
        }
    }

    pub fn reveal(mut self: Pin<&mut Self>, t: f64) -> f64 {
        let t = t.min(now() - RECORDED_AFTER_SECONDS);
        let w = self.window().revealing(t, bounds());
        self.as_mut().rust_mut().position = t;
        self.set_window(w);
        t
    }

    pub fn set_reviews(mut self: Pin<&mut Self>, reviews: &QVariant) {
        let value = from_variant(reviews);
        let list: Vec<Value> = value.as_array().cloned().unwrap_or_default();
        let now = now();
        let items = list
            .iter()
            .map(|v| {
                let r: model::Review = model::from_value(v);
                Item::from_review(&r, v["thumb_path"].as_str().unwrap_or(""), now)
            })
            .collect();
        {
            let mut r = self.as_mut().rust_mut();
            r.reviews = list;
            r.items = items;
        }
        self.as_mut().count();
        self.relayout();
    }

    pub fn review(&self, id: &QString) -> QVariant {
        let id = id.to_string();
        self.rust()
            .reviews
            .iter()
            .find(|r| r["id"].as_str() == Some(id.as_str()))
            .map_or_else(QVariant::default, to_variant)
    }

    pub fn set_motion(
        mut self: Pin<&mut Self>,
        camera: &QString,
        path: &QString,
        answer: &QVariant,
    ) {
        let Some((from, to, scale)) = query_range(&path.to_string()) else {
            return;
        };
        let m = motion(&from_variant(answer), from, to, scale);
        self.as_mut()
            .rust_mut()
            .motion
            .insert(camera.to_string(), m);
    }

    pub fn next_event(&self, position: f64, direction: i32, camera: &QString) -> f64 {
        let r = self.rust();
        let camera = camera.to_string();
        let items = shown(&r.items, r.show_alerts, r.show_detections)
            .filter(|i| camera.is_empty() || i.camera == camera);
        next_start(items, position, direction).unwrap_or(-1.0)
    }

    pub fn happening_at(&self, position: f64, camera: &QString) -> QString {
        let r = self.rust();
        let camera = camera.to_string();
        let items = shown(&r.items, r.show_alerts, r.show_detections)
            .filter(|i| camera.is_empty() || i.camera == camera);
        QString::from(happening(items, position).as_str())
    }

    pub fn check_quiet(self: Pin<&mut Self>, position: f64, camera: &QString) {
        let r = self.rust();
        let camera = camera.to_string();
        let mine = |c: &str| camera.is_empty() || c == camera;
        let mut activity: Vec<(f64, f64)> = shown(&r.items, r.show_alerts, r.show_detections)
            .filter(|i| mine(&i.camera))
            .map(|i| (i.start, i.end))
            .collect();
        let latest = now() - RECORDED_AFTER_SECONDS;
        let reviews_known_until = latest.min(r.range_end);
        let mut known_end = reviews_known_until;
        if r.show_motion {
            let fetched: Vec<&Motion> = r
                .motion
                .iter()
                .filter(|(c, _)| mine(c))
                .map(|(_, m)| m)
                .collect();
            let motion_missing_here = fetched.is_empty()
                || fetched
                    .iter()
                    .any(|m| m.from > position || m.to <= position);
            if motion_missing_here {
                return;
            }
            for m in &fetched {
                known_end = known_end.min(m.to);
                activity.extend(m.spans.iter().copied());
            }
        }
        if let Some(target) = quiet_skip(position, &activity, known_end, latest) {
            self.skip_even_if_to_the_same_target(target);
        }
    }

    fn skip_even_if_to_the_same_target(mut self: Pin<&mut Self>, target: f64) {
        self.as_mut().rust_mut().skip_to = 0.0;
        self.as_mut().skip_to_changed();
        self.as_mut().rust_mut().skip_to = target;
        self.as_mut().skip_to_changed();
    }

    pub fn hover(mut self: Pin<&mut Self>, camera: &QString, time: f64) {
        let camera = camera.to_string();
        let version = self.rust().version.to_string();
        let frame = if camera.is_empty() || !time.is_finite() || !previews_supported(&version) {
            None
        } else {
            let step = preview_resolution(self.rust().span, self.rust().lane_width);
            Some((camera.clone(), round_to(time.min(now() - 5.0), step)))
        };
        let shown_time = frame.as_ref().map_or(0.0, |f| f.1);
        self.as_mut().rust_mut().preview.want(frame);
        if self.rust().preview_camera.to_string() != camera {
            self.as_mut().rust_mut().preview_camera = QString::from(&camera);
            self.as_mut().preview_camera_changed();
        }
        if self.rust().preview_time != shown_time {
            self.as_mut().rust_mut().preview_time = shown_time;
            self.as_mut().preview_time_changed();
        }
        self.load_preview();
    }

    pub fn preview_loaded(mut self: Pin<&mut Self>, ok: bool) {
        self.as_mut().rust_mut().preview.loaded(ok);
        self.load_preview();
    }

    fn load_preview(mut self: Pin<&mut Self>) {
        let url = |f: Option<&Frame>| {
            f.map_or_else(QUrl::default, |(camera, time)| {
                QUrl::from(crate::proxy::media_url(&frame_path(camera, *time, 270)).as_str())
            })
        };
        let next = self.as_mut().rust_mut().preview.next();
        let shown = url(self.rust().preview.shown.as_ref());
        if self.rust().preview_shown != shown {
            self.as_mut().rust_mut().preview_shown = shown;
            self.as_mut().preview_shown_changed();
        }
        if next.is_some() {
            let loading = url(next.as_ref());
            self.load_so_cached_frames_change_status_too(loading);
        }
    }

    fn load_so_cached_frames_change_status_too(mut self: Pin<&mut Self>, frame: QUrl) {
        self.as_mut().rust_mut().preview_loading = QUrl::default();
        self.as_mut().preview_loading_changed();
        self.as_mut().rust_mut().preview_loading = frame;
        self.as_mut().preview_loading_changed();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    const B: Bounds = Bounds {
        now: 1_000_000.0,
        day_end: 1_036_000.0,
    };

    #[test]
    fn the_window_stays_in_bounds() {
        let w = Window {
            start: 2_000_000.0,
            span: 3600.0,
        }
        .clamped(B);
        assert_eq!(w.end(), B.now + 360.0);
        let w = Window {
            start: 0.0,
            span: 1.0,
        }
        .clamped(B);
        assert_eq!(w.span, MIN_SPAN);
    }

    #[test]
    fn a_whole_day_may_run_to_the_end_of_today() {
        let w = Window {
            start: 1_036_000.0 - DAY,
            span: DAY,
        }
        .clamped(B);
        assert_eq!(w.end(), B.day_end);
    }

    #[test]
    fn a_window_that_is_no_number_shows_a_whole_day() {
        let w = Window {
            start: f64::NAN,
            span: f64::NAN,
        }
        .clamped(B);
        assert!(w.start.is_finite() && w.span == MAX_SPAN);
    }

    #[test]
    fn zooming_keeps_the_point_under_the_pointer() {
        let w = Window {
            start: 900_000.0,
            span: 14_400.0,
        };
        let z = w.zoomed(0.25, 0.75, B);
        assert_eq!(z.span, 3600.0);
        assert_eq!(z.start + 0.75 * z.span, w.start + 0.75 * w.span);
        assert_eq!(w.zoomed(1000.0, 0.5, B).span, MAX_SPAN);
        assert_eq!(w.zoomed(0.0001, 0.5, B).span, MIN_SPAN);
    }

    #[test]
    fn panning_moves_and_stops_at_now() {
        let w = Window {
            start: 900_000.0,
            span: 3600.0,
        };
        assert_eq!(w.panned(-360.0, B).start, 899_640.0);
        assert_eq!(w.panned(1e9, B).end(), B.now + 360.0);
    }

    #[test]
    fn the_window_pages_ahead_of_the_playhead() {
        let w = Window {
            start: 900_000.0,
            span: 3600.0,
        };
        assert_eq!(w.followed(901_000.0, 901_010.0, B), w);
        let paged = w.followed(903_520.0, 903_540.0, B);
        assert_eq!(paged.start, 903_540.0 - 180.0);
    }

    #[test]
    fn a_window_panned_away_from_the_playhead_is_left_alone() {
        let w = Window {
            start: 900_000.0,
            span: 3600.0,
        };
        assert_eq!(w.followed(950_000.0, 950_010.0, B), w);
    }

    #[test]
    fn revealing_brings_a_moment_into_view() {
        let w = Window {
            start: 900_000.0,
            span: 3600.0,
        };
        assert_eq!(w.revealing(901_000.0, B), w);
        let r = w.revealing(950_000.0, B);
        assert!(950_000.0 > r.start && 950_000.0 < r.end());
    }

    #[test]
    fn ticks_land_on_the_clock() {
        let w = Window {
            start: 3600.0 * 5.0 + 100.0,
            span: 3600.0,
        };
        let t = ticks(w, 1000.0, &[0.0, DAY]);
        let (major, minor) = tick_steps(3600.0, 1000.0);
        assert_eq!((major, minor), (300.0, 60.0));
        assert!(t.iter().all(|t| t.time % minor == 0.0));
        assert!(t.iter().all(|t| t.time >= w.start && t.time <= w.end()));
        assert!(t.iter().filter(|t| t.major).all(|t| t.time % major == 0.0));
    }

    #[test]
    fn a_whole_day_is_labelled_from_midnight_to_midnight() {
        let day = ticks(
            Window {
                start: 0.0,
                span: DAY,
            },
            800.0,
            &[0.0, DAY],
        );
        assert_eq!(day.iter().filter(|t| t.major).count(), 9);
        assert!(day[0].midnight && day[0].major);
    }

    #[test]
    fn ticks_count_from_midnight_after_a_25_hour_day() {
        let w = Window {
            start: DAY + 1800.0,
            span: 3600.0,
        };
        let t = ticks(w, 1000.0, &[0.0, DAY + 3600.0]);
        assert!(t.iter().any(|t| t.midnight && t.time == DAY + 3600.0));
        assert_eq!(ticks(w, 0.0, &[0.0]), []);
    }

    fn item(id: &str, start: f64, end: f64, alert: bool, label: &str) -> Item {
        Item {
            id: id.into(),
            camera: "front".into(),
            start,
            end,
            alert,
            labels: vec![label.into()],
            zones: vec!["porch".into()],
            thumb: format!("/clips/{id}.webp"),
        }
    }

    #[test]
    fn says_what_happens_at_a_moment_alerts_first() {
        let items = [
            item("a", 100.0, 160.0, true, "person"),
            item("b", 120.0, 200.0, false, "dog"),
        ];
        assert_eq!(happening(items.iter(), 50.0), "");
        let playing_started_early = 90.0;
        assert_eq!(happening(items.iter(), playing_started_early), "Person");
        assert_eq!(happening(items.iter(), 130.0), "Person");
        assert_eq!(happening(items.iter(), 180.0), "Dog");
        assert_eq!(happening(items.iter(), 201.0), "");
    }

    #[test]
    fn close_items_merge_into_one_card() {
        let items = [
            item("c", 500.0, 520.0, false, "cat"),
            item("a", 100.0, 110.0, false, "dog"),
            item("b", 130.0, 140.0, true, "person"),
        ];
        let c = cards(&items, 60.0);
        assert_eq!(c.len(), 2);
        assert_eq!(c[0].count, 2);
        assert_eq!(c[0].id, "a");
        assert!(c[0].alert);
        assert_eq!(c[0].labels, "Dog, Person");
        assert_eq!(c[0].zones, "Porch");
        assert_eq!(c[0].thumb, "/clips/b.webp", "the alert's");
        assert_eq!((c[0].start, c[0].end), (100.0, 140.0));
        assert_eq!(c[1].count, 1);
        let no_room_needed = 0.0;
        assert_eq!(cards(&items, no_room_needed).len(), 3);
    }

    #[test]
    fn a_long_item_swallows_what_starts_inside_it() {
        let long = [
            item("x", 0.0, 1000.0, false, "car"),
            item("y", 900.0, 950.0, false, "car"),
        ];
        assert_eq!(cards(&long, 0.0).len(), 1);
        assert_eq!(cards(&long, 0.0)[0].labels, "Car");
    }

    #[test]
    fn counts_follow_the_window_not_the_filter() {
        let items = [
            item("a", 100.0, 110.0, true, "person"),
            item("b", 5000.0, 5010.0, false, "dog"),
            item("c", 7000.0, 7010.0, true, "car"),
        ];
        let w = Window {
            start: 0.0,
            span: 6000.0,
        };
        assert_eq!(counts(&items, w), (1, 1));
        assert_eq!(shown(&items, true, false).count(), 2);
        assert_eq!(next_start(shown(&items, false, true), 0.0, 1), Some(5000.0));
        assert_eq!(
            next_start(shown(&items, true, true), 6000.0, -1),
            Some(5000.0)
        );
        assert_eq!(next_start(shown(&items, true, true), 8000.0, 1), None);
    }

    #[test]
    fn items_come_from_reviews_and_end_now_if_still_going() {
        let r: model::Review = model::from_value(&json!({
            "id": "1", "camera": "front", "start_time": 100.0, "end_time": null,
            "severity": "alert",
            "data": {"objects": ["person", "person-verified", "car"], "zones": ["porch"], "audio": ["speech"]},
        }));
        let i = Item::from_review(&r, "/media/frigate/clips/review/thumb-1.webp", 400.0);
        assert_eq!(i.end, 400.0);
        assert!(i.alert);
        assert_eq!(i.labels, ["person", "car", "speech"]);
        assert_eq!(i.thumb, "/clips/review/thumb-1.webp");
    }

    #[test]
    fn motion_is_read_from_frigate() {
        assert_eq!(
            query_range("/api/review/activity/motion?after=100&before=400&scale=30&cameras=a"),
            Some((100.0, 400.0, 30.0))
        );
        assert_eq!(query_range("/api/x?after=1"), None);
        assert_eq!(query_range("/api/x"), None);
    }

    #[test]
    fn every_bucket_frigate_lists_is_motion_even_at_zero() {
        let m = motion(
            &json!([{"start_time": 160, "motion": 0}, {"start_time": 100, "motion": 50},
                    {"start_time": 130, "motion": 100}, {"start_time": "x"}]),
            100.0,
            400.0,
            30.0,
        );
        assert_eq!(m.spans, [(100.0, 190.0)]);
        assert_eq!(motion(&json!({}), 0.0, 1.0, 30.0).spans, []);
    }

    #[test]
    fn panning_a_little_asks_for_the_same_motion() {
        assert_eq!(motion_scale(3600.0), 30.0);
        assert_eq!(motion_scale(DAY), 600.0);
        let w = Window {
            start: 10_000.0,
            span: 3600.0,
        };
        let (from, to) = motion_range(w);
        assert!(from <= w.start - w.span / 2.0 && to >= w.end() + w.span / 2.0);
        assert_eq!(
            motion_range(Window {
                start: 10_100.0,
                ..w
            }),
            (from, to)
        );
    }

    #[test]
    fn quiet_stretches_are_skipped_until_just_before_activity() {
        let activity = [(1000.0, 1100.0), (2000.0, 2050.0)];
        assert_eq!(
            quiet_skip(1200.0, &activity, 5000.0, 9000.0),
            Some(2000.0 - LAND_EARLY_SECONDS)
        );
        let busy = 1050.0;
        assert_eq!(quiet_skip(busy, &activity, 5000.0, 9000.0), None);
        let about_to_be_busy = 1990.0;
        assert_eq!(
            quiet_skip(about_to_be_busy, &activity, 5000.0, 9000.0),
            None
        );
    }

    #[test]
    fn skipping_stops_where_what_is_known_ends_or_at_the_latest() {
        let activity = [(1000.0, 1100.0), (2000.0, 2050.0)];
        assert_eq!(quiet_skip(3000.0, &activity, 5000.0, 9000.0), Some(5000.0));
        assert_eq!(quiet_skip(3000.0, &activity, 5000.0, 4000.0), Some(4000.0));
        assert_eq!(quiet_skip(3000.0, &activity, 3005.0, 9000.0), None);
        assert_eq!(quiet_skip(f64::NAN, &activity, 3005.0, 9000.0), None);
        let long_after = 1e12;
        assert_eq!(
            quiet_skip(2100.0, &activity, 4000.0, long_after),
            Some(4000.0)
        );
    }

    #[test]
    fn previews_load_one_at_a_time_and_only_the_latest_waits() {
        let mut p = Preview::default();
        p.want(Some(("a".into(), 10.0)));
        assert_eq!(p.next(), Some(("a".into(), 10.0)));
        p.want(Some(("a".into(), 20.0)));
        p.want(Some(("a".into(), 30.0)));
        assert_eq!(p.next(), None);
        p.loaded(true);
        assert_eq!(p.shown, Some(("a".into(), 10.0)));
        assert_eq!(p.next(), Some(("a".into(), 30.0)));
    }

    fn preview_showing(frame: Frame) -> Preview {
        Preview {
            shown: Some(frame),
            ..Preview::default()
        }
    }

    #[test]
    fn a_failed_preview_is_not_asked_for_again_and_the_last_stays() {
        let mut p = preview_showing(("a".into(), 10.0));
        p.want(Some(("a".into(), 30.0)));
        assert_eq!(p.next(), Some(("a".into(), 30.0)));
        p.loaded(false);
        assert_eq!(p.shown, Some(("a".into(), 10.0)));
        assert_eq!(p.next(), None);
    }

    #[test]
    fn another_cameras_preview_is_not_kept() {
        let mut p = preview_showing(("a".into(), 10.0));
        p.want(Some(("b".into(), 30.0)));
        assert_eq!(p.shown, None);
    }

    #[test]
    fn previews_are_of_round_moments() {
        assert_eq!(round_to(1234.0, 15.0), 1230.0);
        assert_eq!(preview_resolution(3600.0, 1000.0), 15.0);
        assert_eq!(
            frame_path("front_door", 1234.4, 270),
            "/api/front_door/recordings/1234/snapshot.jpg?height=270"
        );
    }

    #[test]
    fn previews_need_frigate_0_15_and_are_tried_when_unknown() {
        assert!(previews_supported("0.17.0-mock"));
        assert!(previews_supported("0.15.1-abc"));
        assert!(!previews_supported("0.14.1"));
        assert!(previews_supported(""));
    }
}
