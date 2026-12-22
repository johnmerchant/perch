//! Perch's icon in the task manager: how many alerts wait for review, and
//! how far a download is. Both go out as the `com.canonical.Unity.LauncherEntry`
//! signal, which Plasma's task manager (and other docks) listen to.
//!
//! A task manager forgets what a program said when the program leaves the
//! bus, so the connection stays open while there is something to show and
//! closes when there is not. There is no thread: nothing comes back.

use dbus::arg::{PropMap, Variant};
use dbus::channel::{BusType, Channel};
use dbus::Message;
use std::collections::BTreeMap;
use std::sync::Mutex;
use std::time::{Duration, Instant};

const INTERFACE: &str = "com.canonical.Unity.LauncherEntry";
/// The interface leaves the path to the program; a Snap may only use this
/// one, with a number.
const PATH: &str = "/com/canonical/unity/launcherentry/1";
/// A download shorter than this shows no progress.
const LONG_ENOUGH: Duration = Duration::from_millis(500);
/// The least time between two reports of progress.
const BETWEEN: Duration = Duration::from_millis(250);

/// The desktop file's name, without `.desktop`: the task manager's name for
/// Perch. snapd puts the snap's in front. A test copy (`PERCH_INSTANCE`) has
/// one that no desktop file has, so it leaves the user's own Perch alone.
pub fn desktop_id() -> String {
    let set = |name: &str| std::env::var(name).ok().filter(|v| !v.is_empty());
    if set("PERCH_INSTANCE").is_some() {
        return "dev.johnmerchant.PerchTest".to_owned();
    }
    match set("SNAP_INSTANCE_NAME") {
        Some(snap) => format!("{snap}_dev.johnmerchant.Perch"),
        None => "dev.johnmerchant.Perch".to_owned(),
    }
}

/// What the icon shows.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Entry {
    count: i32,
    /// Percent.
    progress: Option<u8>,
}

impl Entry {
    fn properties(self) -> PropMap {
        let mut map = PropMap::new();
        let mut put = |name: &str, value| map.insert(name.to_owned(), Variant(value));
        put("count", Box::new(i64::from(self.count)));
        put("count-visible", Box::new(self.count > 0));
        let part = f64::from(self.progress.unwrap_or(0)) / 100.0;
        put("progress", Box::new(part));
        put("progress-visible", Box::new(self.progress.is_some()));
        map
    }
}

struct Icon {
    shown: Entry,
    bus: Option<Channel>,
    downloads: BTreeMap<u64, f64>,
    next: u64,
    reported: Option<Instant>,
}

static ICON: Mutex<Icon> = Mutex::new(Icon {
    shown: Entry {
        count: 0,
        progress: None,
    },
    bus: None,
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
        if self.bus.as_ref().is_none_or(|b| !b.is_connected()) {
            match Channel::get_private(BusType::Session) {
                Ok(bus) => self.bus = Some(bus),
                Err(e) => {
                    log::debug!("nothing shown in the task manager: {e}");
                    return;
                }
            }
        }
        let uri = format!("application://{}.desktop", desktop_id());
        if let (Some(bus), Ok(update)) = (&self.bus, Message::new_signal(PATH, INTERFACE, "Update"))
        {
            let _ = bus.send(update.append2(uri, self.shown.properties()));
            bus.flush();
        }
        if self.shown == Entry::default() {
            self.bus = None;
        }
    }

    /// The downloads' progress together, in percent.
    fn percent(&self) -> Option<u8> {
        let count = u32::try_from(self.downloads.len())
            .ok()
            .filter(|n| *n > 0)?;
        let part = self.downloads.values().sum::<f64>() / f64::from(count);
        // 0 to 100, so nothing is lost.
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        Some((part.clamp(0.0, 1.0) * 100.0).round() as u8)
    }

    fn show_progress(&mut self) {
        let progress = self.percent();
        self.show(Entry {
            progress,
            ..self.shown
        });
    }
}

/// Show `count` alerts on the icon; none hides the number.
pub fn set_count(count: i32) {
    let mut icon = crate::sync::lock(&ICON);
    let entry = Entry {
        count: count.max(0),
        ..icon.shown
    };
    icon.show(entry);
}

/// Say it again, for a task manager that started since.
pub fn repeat() {
    let mut icon = crate::sync::lock(&ICON);
    if icon.shown != Entry::default() {
        icon.send();
    }
}

/// A download of `parts` files the user asked for. Its progress shows on the
/// icon from when it has taken a moment until this is dropped, if it is
/// known: a clip Frigate is still cutting has no size yet.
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

    /// `done` bytes of the current file are here, of `total` if known.
    pub fn report(&self, done: u64, total: Option<u64>) {
        let Some(part) = progress(self.part, self.parts, done, total) else {
            return;
        };
        if self.started.elapsed() < LONG_ENOUGH {
            return;
        }
        let mut icon = crate::sync::lock(&ICON);
        if icon.reported.is_some_and(|t| t.elapsed() < BETWEEN) {
            return;
        }
        icon.reported = Some(Instant::now());
        icon.downloads.insert(self.key, part);
        icon.show_progress();
    }

    /// On to the next file.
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

/// How far along `part` of `parts` is, from 0 to 1. One file of unknown
/// size says nothing; among several, those already here still count.
fn progress(part: u32, parts: u32, done: u64, total: Option<u64>) -> Option<f64> {
    // A file's size in bytes fits a double well enough for a bar.
    #[allow(clippy::cast_precision_loss)]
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
                progress: None,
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
            progress: Some(40),
        }
        .properties();
        assert_eq!(p["progress"].0.as_f64(), Some(0.4));
        assert_eq!(p["progress-visible"].0.as_i64(), Some(1));
    }

    #[test]
    fn a_file_of_unknown_size_has_no_progress() {
        assert_eq!(progress(0, 1, 500, None), None);
        assert_eq!(progress(0, 1, 500, Some(0)), None);
        assert_eq!(progress(0, 1, 500, Some(1000)), Some(0.5));
        assert_eq!(progress(0, 1, 2000, Some(1000)), Some(1.0));
    }

    #[test]
    fn several_files_are_one_download() {
        assert_eq!(progress(1, 4, 500, Some(1000)), Some(0.375));
        assert_eq!(progress(2, 4, 500, None), Some(0.5));
    }
}
