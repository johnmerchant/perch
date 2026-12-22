//! What the Plasma tray applet shows. The applet runs in plasmashell with
//! no session, so it asks the app (`perch --tray-status`, through the
//! instance socket) and gets JSON: the state QML publishes with
//! `setTrayState`, plus each camera's latest snapshot as a file the app
//! keeps fresh in the cache while the applet's popup is open.

use crate::{client_object::cache_dir, instance, session};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Mutex;
use std::time::{Duration, Instant, SystemTime};

static STATE: Mutex<String> = Mutex::new(String::new());
/// When each camera's snapshot was last fetched (or is being fetched).
static FETCHED: Mutex<Option<HashMap<String, Instant>>> = Mutex::new(None);

pub fn set_state(json: String) {
    *crate::sync::lock(&STATE) = json;
}

fn snapshot_path(camera: &str) -> PathBuf {
    cache_dir().join("tray").join(format!("{camera}.jpg"))
}

/// The status JSON. While the popup is open snapshots are fetched every few
/// seconds; otherwise once a minute, so they're there when it opens.
pub fn status(expanded: bool) -> String {
    let mut state: Value = serde_json::from_str(&crate::sync::lock(&STATE)).unwrap_or(json!({}));
    state["running"] = json!(true);
    let every = if expanded {
        Duration::from_secs(3)
    } else {
        Duration::from_secs(60)
    };
    if let Some(cameras) = state["cameras"].as_array_mut() {
        for cam in cameras {
            let Some(name) = cam["name"].as_str().map(str::to_owned) else {
                continue;
            };
            if !instance::valid_argument(&name) {
                continue;
            }
            let path = snapshot_path(&name);
            if let Ok(modified) = std::fs::metadata(&path).and_then(|m| m.modified()) {
                let secs = modified
                    .duration_since(SystemTime::UNIX_EPOCH)
                    .unwrap_or_default();
                cam["snapshot"] = json!(format!("file://{}", path.display()));
                cam["snapshotTime"] = json!(u64::try_from(secs.as_millis()).unwrap_or(u64::MAX));
            }
            refresh(&name, every);
        }
    }
    state.to_string()
}

/// Fetch `camera`'s latest picture in the background, unless that was done
/// within `every`.
fn refresh(camera: &str, every: Duration) {
    {
        let mut fetched = crate::sync::lock(&FETCHED);
        let fetched = fetched.get_or_insert_with(HashMap::new);
        if fetched.get(camera).is_some_and(|t| t.elapsed() < every) {
            return;
        }
        fetched.insert(camera.to_owned(), Instant::now());
    }
    let camera = camera.to_owned();
    std::thread::spawn(move || {
        let Some(s) = session::current() else { return };
        let dest = snapshot_path(&camera);
        if let Some(dir) = dest.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        if let Err(e) = s.download(&format!("/api/{camera}/latest.jpg?height=270"), &dest) {
            log::warn!("tray snapshot for {camera}: {e}");
        }
    });
}

/// The saved picture of `camera` as a URL and when it was taken (Unix
/// seconds), if there is one; a newer one is fetched for next time.
pub fn last_picture(camera: &str) -> Option<(String, u64)> {
    if !instance::valid_argument(camera) {
        return None;
    }
    refresh(camera, Duration::from_secs(60));
    let path = snapshot_path(camera);
    let taken = std::fs::metadata(&path).and_then(|m| m.modified()).ok()?;
    let secs = taken.duration_since(SystemTime::UNIX_EPOCH).ok()?.as_secs();
    // The time makes each new picture a new URL.
    Some((format!("file://{}#{secs}", path.display()), secs))
}

/// `perch --tray-status [expanded]` and `perch --tray <command> [arg]`:
/// talk to the running app and print its answer. Returns the exit code.
pub fn cli(args: &[String]) -> Option<i32> {
    match args.first().map(String::as_str) {
        Some("--tray-status") => {
            let expanded = args.get(1).is_some_and(|a| a == "expanded");
            let line = if expanded {
                "status expanded"
            } else {
                "status"
            };
            match instance::ask(line) {
                Some(answer) if !answer.is_empty() => println!("{answer}"),
                _ => println!("{}", json!({ "running": false })),
            }
            Some(0)
        }
        Some("--tray") => {
            let name = args.get(1).map_or("", String::as_str);
            let arg = args.get(2).map_or("", String::as_str);
            if !instance::COMMANDS.contains(&name) || !instance::valid_argument(arg) {
                eprintln!("perch: unknown tray command");
                return Some(2);
            }
            Some(i32::from(
                instance::ask(&format!("command {name} {arg}")).is_none(),
            ))
        }
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    /// The applet carries a copy of the tray icon, for when the app's own
    /// icons are not installed where plasmashell looks.
    #[test]
    fn applet_icon_matches_the_app() {
        let app = include_bytes!(
            "../data/icons/hicolor/scalable/apps/dev.johnmerchant.Perch-symbolic.svg"
        );
        let applet = include_bytes!(
            "../plasmoid/package/contents/icons/dev.johnmerchant.Perch-symbolic.svg"
        );
        assert_eq!(app.as_slice(), applet.as_slice());
    }
}
