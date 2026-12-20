//! Exports and the cases that group them (Frigate 0.18 and later): the
//! Exports page's rows and filters, the files a case downloads to, and how
//! much of a period the recordings cover.

use crate::model::lenient;
use serde::Deserialize;
use serde_json::{json, Value};
use std::collections::{BTreeMap, BTreeSet};

/// The filter for exports in no case, as Frigate's `export_case_id` has it.
pub const UNFILED: &str = "unassigned";

/// Whether Frigate's version ("0.18.4-2d3a9c1") is at least `major.minor`.
/// An unknown version is not.
pub fn version_at_least(version: &str, major: u64, minor: u64) -> bool {
    let mut parts = version
        .trim()
        .split(|c: char| !c.is_ascii_digit())
        .map(str::parse::<u64>);
    match (parts.next(), parts.next()) {
        (Some(Ok(a)), Some(Ok(b))) => (a, b) >= (major, minor),
        _ => false,
    }
}

/// Frigate's names for the case fields start with the struct's.
#[allow(clippy::struct_field_names)]
#[derive(Deserialize, Default, Debug, Clone, PartialEq)]
pub struct Export {
    #[serde(default, deserialize_with = "lenient")]
    pub id: String,
    #[serde(default, deserialize_with = "lenient")]
    pub camera: String,
    #[serde(default, deserialize_with = "lenient")]
    pub name: String,
    #[serde(default, deserialize_with = "lenient")]
    pub date: f64,
    #[serde(default, deserialize_with = "lenient")]
    pub in_progress: bool,
    #[serde(default, deserialize_with = "lenient")]
    pub video_path: String,
    #[serde(default, deserialize_with = "lenient")]
    pub thumb_path: String,
    /// The case's id: `/api/exports` names it after the foreign key.
    #[serde(default, deserialize_with = "lenient")]
    pub export_case: Option<String>,
    /// ... and an export job after its column.
    #[serde(default, deserialize_with = "lenient")]
    pub export_case_id: Option<String>,
}

impl Export {
    pub fn case(&self) -> &str {
        self.export_case
            .as_deref()
            .or(self.export_case_id.as_deref())
            .unwrap_or("")
    }
}

#[derive(Deserialize, Default, Debug, Clone, PartialEq)]
pub struct Case {
    #[serde(default, deserialize_with = "lenient")]
    pub id: String,
    #[serde(default, deserialize_with = "lenient")]
    pub name: String,
    #[serde(default, deserialize_with = "lenient")]
    pub created_at: f64,
}

/// A list from Frigate, each item lenient; anything else is empty.
pub fn parse_list<T: serde::de::DeserializeOwned + Default>(v: &Value) -> Vec<T> {
    v.as_array()
        .map(|a| a.iter().map(crate::model::from_value).collect())
        .unwrap_or_default()
}

/// Whether `export` shows under `filter`: "" for all, `UNFILED`, or a case.
/// An export whose case is gone counts as unfiled.
fn shows(export: &Export, filter: &str, cases: &[Case]) -> bool {
    let case = export.case();
    let known = !case.is_empty() && cases.iter().any(|c| c.id == case);
    match filter {
        "" => true,
        UNFILED => !known,
        f => case == f,
    }
}

/// The exports under `filter`, newest first, as rows for QML with typed
/// roles (`id` is QML's own, so `exportId`).
pub fn rows(exports: &[Export], cases: &[Case], filter: &str) -> Vec<Value> {
    let names: BTreeMap<&str, &str> = cases
        .iter()
        .map(|c| (c.id.as_str(), c.name.as_str()))
        .collect();
    let mut shown: Vec<&Export> = exports.iter().filter(|e| shows(e, filter, cases)).collect();
    shown.sort_by(|a, b| b.date.total_cmp(&a.date));
    shown
        .into_iter()
        .map(|e| {
            let case_name = names.get(e.case()).copied().unwrap_or("");
            json!({
                "exportId": e.id, "name": e.name, "camera": e.camera, "date": e.date,
                "inProgress": e.in_progress,
                "video": crate::frigate::file_path(&e.video_path),
                "thumb": if e.thumb_path.is_empty() { String::new() } else { crate::frigate::file_path(&e.thumb_path) },
                "caseId": if case_name.is_empty() { "" } else { e.case() },
                "caseName": case_name,
            })
        })
        .collect()
}

/// The Exports page's filters: all, unfiled, then each case by name, with
/// how many exports each holds (`key`, `label`, `count`).
pub fn filters(exports: &[Export], cases: &[Case], all: &str, unfiled: &str) -> Vec<Value> {
    let count = |f: &str| exports.iter().filter(|e| shows(e, f, cases)).count();
    let entry = |key: &str, name: &str| {
        let n = count(key);
        json!({ "key": key, "label": format!("{name} ({n})"), "name": name, "count": n })
    };
    let mut out = vec![entry("", all), entry(UNFILED, unfiled)];
    let mut sorted: Vec<&Case> = cases.iter().collect();
    sorted.sort_by_key(|c| c.name.to_lowercase());
    out.extend(sorted.into_iter().map(|c| entry(&c.id, &c.name)));
    out
}

/// Where an export can be filed: no case (`unfiled`), then each case by
/// name (`key`, `label`).
pub fn choices(cases: &[Case], unfiled: &str) -> Vec<Value> {
    let mut sorted: Vec<&Case> = cases.iter().collect();
    sorted.sort_by_key(|c| c.name.to_lowercase());
    std::iter::once(json!({ "key": "", "label": unfiled }))
        .chain(
            sorted
                .into_iter()
                .map(|c| json!({ "key": c.id, "label": c.name })),
        )
        .collect()
}

/// A file name from an export's name: no path separators or characters
/// file systems refuse, and never empty.
pub fn safe_name(name: &str, fallback: &str) -> String {
    let cleaned: String = name
        .chars()
        .map(|c| {
            if c.is_control() || "/\\:*?\"<>|".contains(c) {
                '_'
            } else {
                c
            }
        })
        .collect();
    let cleaned = cleaned.trim().trim_matches('.').trim();
    if cleaned.is_empty() {
        fallback.to_owned()
    } else {
        cleaned.chars().take(120).collect()
    }
}

/// The finished exports of `case` and the file each saves to, named after
/// the export and unique among them and `taken` (files already there).
pub fn case_files(
    exports: &[Export],
    case: &str,
    taken: &BTreeSet<String>,
) -> Vec<(Export, String)> {
    let mut used = taken.clone();
    let mut mine: Vec<&Export> = exports
        .iter()
        .filter(|e| e.case() == case && !e.in_progress && !e.video_path.is_empty())
        .collect();
    mine.sort_by(|a, b| a.date.total_cmp(&b.date));
    mine.into_iter()
        .map(|e| {
            let fallback = format!("{}_{}", e.camera, crate::frigate::whole_secs(e.date));
            let base = safe_name(&e.name, &safe_name(&fallback, "export"));
            let mut name = format!("{base}.mp4");
            let mut n = 1;
            while used.contains(&name) {
                name = format!("{base} ({n}).mp4");
                n += 1;
            }
            used.insert(name.clone());
            (e.clone(), name)
        })
        .collect()
}

/// How much of a period the recordings cover.
#[derive(Debug, Default, Clone, Copy, PartialEq)]
pub struct Coverage {
    /// Seconds of the period with recordings.
    pub covered: f64,
    /// The period's length.
    pub length: f64,
    /// Stretches without recordings longer than a few seconds.
    pub gaps: i32,
}

impl Coverage {
    /// "full", "partial" or "none".
    pub fn state(&self) -> &'static str {
        if self.length <= 0.0 || self.covered <= 0.0 {
            "none"
        } else if self.gaps == 0 && self.covered >= self.length - GAP {
            "full"
        } else {
            "partial"
        }
    }
}

/// Segments closer than this are continuous: Frigate's segments meet with
/// small gaps between them.
const GAP: f64 = 5.0;

/// How `/api/{camera}/recordings` segments (`start_time`, `end_time`) cover
/// `start` to `end`.
pub fn coverage(segments: &Value, start: f64, end: f64) -> Coverage {
    let length = (end - start).max(0.0);
    let mut spans: Vec<(f64, f64)> = segments
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|s| Some((s["start_time"].as_f64()?, s["end_time"].as_f64()?)))
        .map(|(a, b)| (a.max(start), b.min(end)))
        .filter(|(a, b)| b > a)
        .collect();
    spans.sort_by(|a, b| a.0.total_cmp(&b.0));
    let (mut covered, mut gaps, mut reached) = (0.0, 0, start);
    for (a, b) in spans {
        if a - reached > GAP {
            gaps += 1;
        }
        if b > reached {
            covered += b - a.max(reached);
            reached = b;
        }
    }
    if covered > 0.0 && end - reached > GAP {
        gaps += 1;
    }
    Coverage {
        covered,
        length,
        gaps,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn export(id: &str, case: Option<&str>, date: f64) -> Export {
        Export {
            id: id.into(),
            camera: "front".into(),
            name: format!("Export {id}"),
            date,
            video_path: format!("/media/frigate/exports/{id}.mp4"),
            thumb_path: format!("/media/frigate/clips/export/{id}.webp"),
            export_case: case.map(Into::into),
            ..Export::default()
        }
    }
    fn case(id: &str, name: &str) -> Case {
        Case {
            id: id.into(),
            name: name.into(),
            created_at: 0.0,
        }
    }

    #[test]
    fn versions() {
        assert!(version_at_least("0.18.4-2d3a9c1", 0, 18));
        assert!(version_at_least("0.18.0", 0, 18));
        assert!(version_at_least("1.0.0", 0, 18));
        assert!(!version_at_least("0.17.0-mock", 0, 18));
        assert!(!version_at_least("", 0, 18));
        assert!(!version_at_least("dev", 0, 18));
    }

    #[test]
    fn the_case_comes_by_either_name() {
        let a: Export = crate::model::from_value(&json!({"id": "a", "export_case": "c1"}));
        let b: Export = crate::model::from_value(&json!({"id": "b", "export_case_id": "c2"}));
        let c: Export = crate::model::from_value(&json!({"id": "c", "export_case": null}));
        assert_eq!((a.case(), b.case(), c.case()), ("c1", "c2", ""));
    }

    #[test]
    fn rows_follow_the_filter() {
        let cases = [case("c1", "Burglary"), case("c2", "Parcels")];
        let exports = [
            export("a", Some("c1"), 10.0),
            export("b", None, 30.0),
            export("c", Some("gone"), 20.0),
            export("d", Some("c2"), 40.0),
        ];
        let ids = |f: &str| -> Vec<String> {
            rows(&exports, &cases, f)
                .iter()
                .map(|r| r["exportId"].as_str().unwrap().to_owned())
                .collect()
        };
        assert_eq!(ids(""), ["d", "b", "c", "a"]);
        assert_eq!(ids(UNFILED), ["b", "c"]);
        assert_eq!(ids("c1"), ["a"]);
        let first = &rows(&exports, &cases, "c2")[0];
        assert_eq!(first["caseName"], "Parcels");
        assert_eq!(first["video"], "/exports/d.mp4");
        assert_eq!(first["thumb"], "/clips/export/d.webp");
        // An export of a case that is gone is unfiled.
        assert_eq!(rows(&exports, &cases, UNFILED)[1]["caseId"], "");

        let f = filters(&exports, &cases, "All", "Unfiled");
        let labels: Vec<&str> = f.iter().map(|v| v["label"].as_str().unwrap()).collect();
        assert_eq!(
            labels,
            ["All (4)", "Unfiled (2)", "Burglary (1)", "Parcels (1)"]
        );
        let c = choices(&cases, "No case");
        assert_eq!(c[0], json!({"key": "", "label": "No case"}));
        assert_eq!(c[1]["key"], "c1");
    }

    #[test]
    fn case_files_are_unique_and_safe() {
        let mut a = export("a", Some("c"), 10.0);
        a.name = "Gate / side: 1".into();
        let mut b = export("b", Some("c"), 20.0);
        b.name = "Gate / side: 1".into();
        let mut c = export("c", Some("c"), 5.0);
        c.name = String::new();
        let mut busy = export("d", Some("c"), 30.0);
        busy.in_progress = true;
        let other = export("e", Some("x"), 30.0);
        let taken = BTreeSet::from(["Gate _ side_ 1.mp4".to_owned()]);
        let files = case_files(&[a, b, c, busy, other], "c", &taken);
        let names: Vec<&str> = files.iter().map(|(_, n)| n.as_str()).collect();
        assert_eq!(
            names,
            [
                "front_5.mp4",
                "Gate _ side_ 1 (1).mp4",
                "Gate _ side_ 1 (2).mp4"
            ]
        );
        assert_eq!(safe_name("..", "x"), "x");
        assert_eq!(safe_name(" a\u{7}b ", "x"), "a_b");
    }

    #[test]
    fn coverage_of_a_period() {
        let segs = json!([
            {"start_time": 90.0, "end_time": 110.0},
            {"start_time": 110.5, "end_time": 150.0},
            {"start_time": 170.0, "end_time": 210.0},
        ]);
        let c = coverage(&segs, 100.0, 200.0);
        assert!((c.covered - 79.5).abs() < 1e-9);
        assert_eq!(c.gaps, 1);
        assert_eq!(c.state(), "partial");
        let full = coverage(
            &json!([{"start_time": 0.0, "end_time": 300.0}]),
            100.0,
            200.0,
        );
        assert_eq!((full.gaps, full.state()), (0, "full"));
        let none = coverage(&json!([]), 100.0, 200.0);
        assert_eq!(none.state(), "none");
        // A gap at the end counts.
        let tail = coverage(
            &json!([{"start_time": 100.0, "end_time": 150.0}]),
            100.0,
            200.0,
        );
        assert_eq!((tail.gaps, tail.state()), (1, "partial"));
        // Overlaps count once.
        let o = coverage(
            &json!([{"start_time": 100.0, "end_time": 160.0}, {"start_time": 150.0, "end_time": 200.0}]),
            100.0,
            200.0,
        );
        assert!((o.covered - 100.0).abs() < 1e-9);
        assert_eq!(o.state(), "full");
        assert_eq!(coverage(&json!("junk"), 0.0, 10.0).state(), "none");
    }
}
