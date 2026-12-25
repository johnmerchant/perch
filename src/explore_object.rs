#![allow(
    unsafe_code,
    clippy::multiple_unsafe_ops_per_block,
    clippy::unnecessary_box_returns,
    clippy::float_cmp,
    reason = "cxx-qt's bridge generates unsafe FFI glue and takes no attribute itself, and compares f64 properties"
)]

#[cxx_qt::bridge]
pub mod qobject {
    unsafe extern "C++" {
        include!("cxx-qt-lib/qstring.h");
        type QString = cxx_qt_lib::QString;
    }

    extern "RustQt" {
        #[qobject]
        #[qml_element]
        #[qproperty(QString, camera)]
        #[qproperty(QString, label)]
        #[qproperty(QString, zone)]
        #[qproperty(QString, sub_label, cxx_name = "subLabel")]
        #[qproperty(QString, plate)]
        #[qproperty(f64, day)]
        #[qproperty(i32, range)]
        #[qproperty(bool, favorites)]
        #[qproperty(QString, search)]
        #[qproperty(QString, similar_to, cxx_name = "similarTo")]
        #[qproperty(i32, sort)]
        type ExploreQuery = super::ExploreQueryRust;

        #[qinvokable]
        #[cxx_name = "isOverview"]
        fn is_overview(&self) -> bool;

        #[qinvokable]
        #[cxx_name = "firstPage"]
        fn first_page(self: Pin<&mut Self>) -> QString;

        #[qinvokable]
        #[cxx_name = "nextPage"]
        fn next_page(&self, offset: i32) -> QString;

        #[qinvokable]
        #[cxx_name = "isLast"]
        fn is_last(&self, ok: bool, received: i32) -> bool;
    }
}

use crate::frigate;
use core::pin::Pin;
use cxx_qt::CxxQtType;
use cxx_qt_lib::QString;
use serde_json::{json, Value};

const ALL_TIME: f64 = 0.0;
const FRIGATES_OWN_ORDER: &str = "";
const RANGE_SECONDS: [f64; 5] = [3600.0, 86_400.0, 7.0 * 86_400.0, 30.0 * 86_400.0, ALL_TIME];
const FRIGATE_SORTS: [&str; 4] = [FRIGATES_OWN_ORDER, "date_asc", "score_desc", "score_asc"];
pub const OBJECTS_PER_PAGE: usize = 60;
const OVERVIEW_OBJECTS_PER_LABEL: usize = 12;
const MAX_SEARCH_RESULTS: usize = 50;

#[derive(Default)]
pub struct ExploreQueryRust {
    camera: QString,
    label: QString,
    zone: QString,
    sub_label: QString,
    plate: QString,
    day: f64,
    range: i32,
    favorites: bool,
    search: QString,
    similar_to: QString,
    sort: i32,
    first_page_span: (Option<f64>, Option<f64>),
}

#[derive(Default, Debug, Clone)]
pub struct Filters {
    pub camera: String,
    pub label: String,
    pub zone: String,
    pub sub_label: String,
    pub plate: String,
    pub favorites: bool,
    pub search: String,
    pub similar_to: String,
    pub sort: &'static str,
}

impl Filters {
    pub fn is_search(&self) -> bool {
        !self.search.trim().is_empty() || !self.similar_to.is_empty()
    }
}

pub fn is_overview(f: &Filters, span: (Option<f64>, Option<f64>)) -> bool {
    span == (None, None)
        && !f.favorites
        && !f.is_search()
        && f.sort.is_empty()
        && [&f.camera, &f.label, &f.zone, &f.sub_label, &f.plate]
            .iter()
            .all(|s| s.is_empty())
}

pub fn span(day: f64, range: i32, now: f64) -> (Option<f64>, Option<f64>) {
    if day > 0.0 {
        return (Some(day), Some(day + 86_400.0));
    }
    let seconds = usize::try_from(range)
        .ok()
        .and_then(|i| RANGE_SECONDS.get(i))
        .copied()
        .unwrap_or(ALL_TIME);
    if seconds > ALL_TIME {
        (Some((now - seconds).floor()), None)
    } else {
        (None, None)
    }
}

pub fn path(f: &Filters, (after, before): (Option<f64>, Option<f64>), offset: usize) -> String {
    let num = |v: Option<f64>| v.map_or(Value::Null, |v| json!(frigate::whole_secs(v)));
    let mut q = json!({
        "cameras": f.camera, "labels": f.label, "zones": f.zone,
        "sub_labels": f.sub_label, "recognized_license_plate": f.plate,
        "after": num(after), "before": num(before), "sort": f.sort,
    });
    if !f.similar_to.is_empty() {
        q["search_type"] = json!("similarity");
        q["event_id"] = json!(f.similar_to);
        q["limit"] = json!(MAX_SEARCH_RESULTS);
        return format!("/api/events/search{}", frigate::query(&q));
    }
    if !f.search.trim().is_empty() {
        q["query"] = json!(f.search.trim());
        q["search_type"] = json!("description,thumbnail");
        q["limit"] = json!(MAX_SEARCH_RESULTS);
        return format!("/api/events/search{}", frigate::query(&q));
    }
    if f.favorites {
        q["favorites"] = json!(1);
    }
    q["limit"] = json!(OBJECTS_PER_PAGE);
    q["include_thumbnails"] = json!(0);
    q["offset"] = json!(offset);
    format!("/api/events{}", frigate::query(&q))
}

pub fn is_last(f: &Filters, ok: bool, received: usize) -> bool {
    !ok || f.is_search() || received < OBJECTS_PER_PAGE
}

fn now() -> f64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0.0, |d| d.as_secs_f64())
}

impl qobject::ExploreQuery {
    fn filters(&self) -> Filters {
        let r = self.rust();
        Filters {
            camera: r.camera.to_string(),
            label: r.label.to_string(),
            zone: r.zone.to_string(),
            sub_label: r.sub_label.to_string(),
            plate: r.plate.to_string(),
            favorites: r.favorites,
            search: r.search.to_string(),
            similar_to: r.similar_to.to_string(),
            sort: usize::try_from(r.sort)
                .ok()
                .and_then(|i| FRIGATE_SORTS.get(i))
                .copied()
                .unwrap_or_default(),
        }
    }

    pub fn is_overview(&self) -> bool {
        is_overview(
            &self.filters(),
            span(self.rust().day, self.rust().range, now()),
        )
    }

    pub fn first_page(mut self: Pin<&mut Self>) -> QString {
        let span = span(self.rust().day, self.rust().range, now());
        self.as_mut().rust_mut().first_page_span = span;
        if is_overview(&self.filters(), span) {
            return QString::from(
                format!("/api/events/explore?limit={OVERVIEW_OBJECTS_PER_LABEL}").as_str(),
            );
        }
        QString::from(path(&self.filters(), span, 0).as_str())
    }

    pub fn next_page(&self, offset: i32) -> QString {
        let f = self.filters();
        if f.is_search() || is_overview(&f, self.rust().first_page_span) {
            return QString::default();
        }
        let offset = usize::try_from(offset).unwrap_or(0);
        QString::from(path(&f, self.rust().first_page_span, offset).as_str())
    }

    pub fn is_last(&self, ok: bool, received: i32) -> bool {
        let f = self.filters();
        is_overview(&f, self.rust().first_page_span)
            || is_last(&f, ok, usize::try_from(received).unwrap_or(0))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_day_overrides_the_range() {
        assert_eq!(span(1000.0, 1, 5e6), (Some(1000.0), Some(87_400.0)));
    }

    #[test]
    fn a_range_ends_open_and_an_unknown_one_is_all_time() {
        assert_eq!(span(0.0, 0, 10_000.5), (Some(6400.0), None));
        assert_eq!(span(0.0, 4, 10_000.0), (None, None));
        assert_eq!(span(0.0, -1, 10_000.0), (None, None));
        assert_eq!(span(0.0, 99, 10_000.0), (None, None));
    }

    #[test]
    fn any_filter_leaves_the_overview() {
        let all = (None, None);
        assert!(is_overview(&Filters::default(), all));
        assert!(!is_overview(&Filters::default(), (Some(1.0), None)));
        for f in [
            Filters {
                label: "dog".into(),
                ..Filters::default()
            },
            Filters {
                plate: "AB 123".into(),
                ..Filters::default()
            },
            Filters {
                search: "red coat".into(),
                ..Filters::default()
            },
            Filters {
                similar_to: "1.5-abc".into(),
                ..Filters::default()
            },
            Filters {
                favorites: true,
                ..Filters::default()
            },
            Filters {
                sort: "date_asc",
                ..Filters::default()
            },
        ] {
            assert!(!is_overview(&f, all));
        }
    }

    #[test]
    fn the_list_pages_with_every_filter() {
        let f = Filters {
            camera: "front".into(),
            sub_label: "Alex Doe".into(),
            plate: "AB 123".into(),
            favorites: true,
            ..Filters::default()
        };
        let p = path(&f, (Some(100.0), None), 120);
        assert_eq!(
            p,
            "/api/events?cameras=front&sub_labels=Alex%20Doe&recognized_license_plate=AB%20123\
             &after=100&favorites=1&limit=60&include_thumbnails=0&offset=120"
        );
        assert!(!is_last(&f, true, 60));
        assert!(is_last(&f, true, 59));
        assert!(is_last(&f, false, 60));
    }

    #[test]
    fn sorted_lists_and_searches() {
        let mut f = Filters {
            sort: "score_desc",
            ..Filters::default()
        };
        assert_eq!(
            path(&f, (None, None), 60),
            "/api/events?sort=score_desc&limit=60&include_thumbnails=0&offset=60"
        );
        f.search = "red coat".into();
        assert!(path(&f, (None, None), 0).contains("sort=score_desc"));
    }

    #[test]
    fn searches_come_in_one_page() {
        let mut f = Filters {
            label: "person".into(),
            search: " red coat ".into(),
            favorites: true,
            ..Filters::default()
        };
        assert_eq!(
            path(&f, (None, None), 0),
            "/api/events/search?labels=person&query=red%20coat\
             &search_type=description%2Cthumbnail&limit=50"
        );
        assert!(is_last(&f, true, 50));
        f.similar_to = "1.5-abc".into();
        assert_eq!(
            path(&f, (Some(1.0), Some(2.0)), 0),
            "/api/events/search?labels=person&after=1&before=2\
             &search_type=similarity&event_id=1.5-abc&limit=50"
        );
    }
}
