use crate::bus::Bus;
use dbus::arg::{PropMap, Variant};
use dbus::Message;
use std::collections::BTreeMap;
use std::sync::Mutex;
use std::time::{Duration, Instant};

const INTERFACE: &str = "com.canonical.Unity.LauncherEntry";
const PATH_A_SNAP_MAY_USE: &str = "/com/canonical/unity/launcherentry/1";
const TEST_COPY_WITHOUT_DESKTOP_FILE: &str = "dev.johnmerchant.PerchTest";
const SHOW_PROGRESS_AFTER: Duration = Duration::from_millis(500);
const LEAST_TIME_BETWEEN_REPORTS: Duration = Duration::from_millis(250);

pub fn desktop_id() -> String {
    let set = |name: &str| std::env::var(name).ok().filter(|v| !v.is_empty());
    if set("PERCH_INSTANCE").is_some() {
        return TEST_COPY_WITHOUT_DESKTOP_FILE.to_owned();
    }
    match set("SNAP_INSTANCE_NAME") {
        Some(snap) => format!("{snap}_dev.johnmerchant.Perch"),
        None => "dev.johnmerchant.Perch".to_owned(),
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Entry {
    count: i32,
    progress_percent: Option<u8>,
}

impl Entry {
    fn properties(self) -> PropMap {
        let mut map = PropMap::new();
        let mut put = |name: &str, value| map.insert(name.to_owned(), Variant(value));
        put("count", Box::new(i64::from(self.count)));
        put("count-visible", Box::new(self.count > 0));
        let part = f64::from(self.progress_percent.unwrap_or(0)) / 100.0;
        put("progress", Box::new(part));
        put(
            "progress-visible",
            Box::new(self.progress_percent.is_some()),
        );
        map
    }
}

struct Icon {
    shown: Entry,
    bus_while_something_shows: Option<Bus>,
    downloads: BTreeMap<u64, f64>,
    next: u64,
    reported: Option<Instant>,
}

static ICON: Mutex<Icon> = Mutex::new(Icon {
    shown: Entry {
        count: 0,
        progress_percent: None,
    },
    bus_while_something_shows: None,
    downloads: BTreeMap::new(),
    next: 0,
    reported: None,
});

impl Icon {
    fn show(&mut self, entry: Entry) {
        if entry != self.shown {
            self.shown = entry;
            self.send();
        }
    }

    fn send(&mut self) {
        if self
            .bus_while_something_shows
            .as_ref()
            .is_none_or(|b| !b.is_connected())
        {
            match Bus::session() {
                Ok(bus) => self.bus_while_something_shows = Some(bus),
                Err(e) => {
                    log::debug!("nothing shown in the task manager: {e}");
                    return;
                }
            }
        }
        let uri = format!("application://{}.desktop", desktop_id());
        if let (Some(bus), Ok(update)) = (
            &self.bus_while_something_shows,
            Message::new_signal(PATH_A_SNAP_MAY_USE, INTERFACE, "Update"),
        ) {
            let _ = bus.send(update.append2(uri, self.shown.properties()));
            bus.flush();
        }
        if self.shown == Entry::default() {
            self.bus_while_something_shows = None;
        }
    }

    fn downloads_percent(&self) -> Option<u8> {
        let count = u32::try_from(self.downloads.len())
            .ok()
            .filter(|n| *n > 0)?;
        let part = self.downloads.values().sum::<f64>() / f64::from(count);
        #[allow(
            clippy::cast_possible_truncation,
            clippy::cast_sign_loss,
            reason = "0 to 100, so nothing is lost"
        )]
        Some((part.clamp(0.0, 1.0) * 100.0).round() as u8)
    }

    fn show_progress(&mut self) {
        let progress_percent = self.downloads_percent();
        self.show(Entry {
            progress_percent,
            ..self.shown
        });
    }
}

pub fn set_count(count: i32) {
    let mut icon = crate::sync::lock(&ICON);
    let entry = Entry {
        count: count.max(0),
        ..icon.shown
    };
    icon.show(entry);
}

pub fn repeat_for_new_task_manager() {
    let mut icon = crate::sync::lock(&ICON);
    if icon.shown != Entry::default() {
        icon.send();
    }
}

pub struct Download {
    key: u64,
    parts: u32,
    part: u32,
    started: Instant,
}

impl Download {
    pub fn new(parts: usize) -> Self {
        let mut icon = crate::sync::lock(&ICON);
        icon.next += 1;
        Self {
            key: icon.next,
            parts: u32::try_from(parts).unwrap_or(u32::MAX).max(1),
            part: 0,
            started: Instant::now(),
        }
    }

    pub fn report(&self, done_bytes: u64, total_bytes: Option<u64>) {
        let Some(part) = part_done_of_all_files(self.part, self.parts, done_bytes, total_bytes)
        else {
            return;
        };
        if self.started.elapsed() < SHOW_PROGRESS_AFTER {
            return;
        }
        let mut icon = crate::sync::lock(&ICON);
        if icon
            .reported
            .is_some_and(|t| t.elapsed() < LEAST_TIME_BETWEEN_REPORTS)
        {
            return;
        }
        icon.reported = Some(Instant::now());
        icon.downloads.insert(self.key, part);
        icon.show_progress();
    }

    pub fn next_part(&mut self) {
        self.part += 1;
    }
}

impl Drop for Download {
    fn drop(&mut self) {
        let mut icon = crate::sync::lock(&ICON);
        if icon.downloads.remove(&self.key).is_some() {
            icon.show_progress();
        }
    }
}

fn part_done_of_all_files(part: u32, parts: u32, done: u64, total: Option<u64>) -> Option<f64> {
    #[allow(
        clippy::cast_precision_loss,
        reason = "a file's size in bytes fits a double well enough for a bar"
    )]
    let within = match total.filter(|t| *t > 0) {
        Some(total) => (done as f64 / total as f64).min(1.0),
        None if parts > 1 => 0.0,
        None => return None,
    };
    Some((f64::from(part) + within) / f64::from(parts))
}

#[cfg(test)]
mod tests {
    use super::*;
    use dbus::arg::RefArg;

    #[test]
    fn the_number_shows_only_when_there_is_one() {
        let shown = |count| {
            let p = Entry {
                count,
                progress_percent: None,
            }
            .properties();
            (
                p["count"].0.as_i64(),
                p["count-visible"].0.as_i64(),
                p["progress-visible"].0.as_i64(),
            )
        };
        assert_eq!(shown(3), (Some(3), Some(1), Some(0)));
        assert_eq!(shown(0), (Some(0), Some(0), Some(0)));
    }

    #[test]
    fn progress_is_a_part_of_one() {
        let p = Entry {
            count: 0,
            progress_percent: Some(40),
        }
        .properties();
        assert_eq!(p["progress"].0.as_f64(), Some(0.4));
        assert_eq!(p["progress-visible"].0.as_i64(), Some(1));
    }

    #[test]
    fn a_file_of_unknown_size_has_no_progress() {
        assert_eq!(part_done_of_all_files(0, 1, 500, None), None);
        assert_eq!(part_done_of_all_files(0, 1, 500, Some(0)), None);
        assert_eq!(part_done_of_all_files(0, 1, 500, Some(1000)), Some(0.5));
        assert_eq!(part_done_of_all_files(0, 1, 2000, Some(1000)), Some(1.0));
    }

    #[test]
    fn several_files_are_one_download() {
        assert_eq!(part_done_of_all_files(1, 4, 500, Some(1000)), Some(0.375));
        assert_eq!(part_done_of_all_files(2, 4, 500, None), Some(0.5));
    }
}
