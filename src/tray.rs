//! What the Plasma tray applet shows. The applet runs in plasmashell with
//! no session, so it asks the app (`perch --tray-status`, through the
//! instance socket) and gets JSON: the state QML publishes with
//! `setTrayState`, plus each camera's latest snapshot as a file the app
//! keeps fresh in the cache while the applet's popup is open.

use crate::{client_object::cache_dir, instance, proxy, session};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{Duration, Instant, SystemTime};

static STATE: Mutex<String> = Mutex::new(String::new());
/// When each camera's snapshot was last fetched (or is being fetched).
static FETCHED: Mutex<Option<HashMap<String, Instant>>> = Mutex::new(None);

/// What is wrong now (`watch::Watch::problems`), for the popup.
static PROBLEMS: Mutex<Value> = Mutex::new(Value::Null);

pub fn set_problems(problems: Value) {
    *crate::sync::lock(&PROBLEMS) = problems;
}

pub fn set_state(json: String) {
    *crate::sync::lock(&STATE) = json;
}

pub fn snapshot_path(camera: &str) -> PathBuf {
    cache_dir().join("tray").join(format!("{camera}.jpg"))
}

/// The status JSON. While the popup is open snapshots are fetched every few
/// seconds; otherwise once a minute, so they're there when it opens.
pub fn status(expanded: bool) -> String {
    let mut state: Value = serde_json::from_str(&crate::sync::lock(&STATE)).unwrap_or(json!({}));
    state["running"] = json!(true);
    state["problems"] = crate::sync::lock(&PROBLEMS).clone();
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

/// What the desktop widget and the wallpaper ask for: the cameras alone,
/// each with the address of its latest picture, which they fetch from the
/// app's proxy when they want one. The app does nothing in between.
pub fn cameras() -> String {
    let state = serde_json::from_str(&crate::sync::lock(&STATE)).unwrap_or(json!({}));
    let battery = on_battery(Path::new("/sys/class/power_supply"));
    camera_status(&state, battery).to_string()
}

fn camera_status(state: &Value, on_battery: bool) -> Value {
    let cameras: Vec<Value> = state["cameras"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|cam| {
            let name = cam["name"]
                .as_str()
                .filter(|n| instance::valid_argument(n))?;
            let mut cam = cam.clone();
            cam["picture"] = json!(proxy::media_url(&format!("/api/{name}/latest.jpg")));
            Some(cam)
        })
        .collect();
    json!({
        "running": true,
        "connected": state["connected"] == true,
        "onBattery": on_battery,
        "cameras": cameras,
    })
}

/// Whether the computer runs on its battery: one is discharging, not
/// counting those of mice, keyboards and the like (`scope` "Device").
fn on_battery(supplies: &Path) -> bool {
    let Ok(entries) = std::fs::read_dir(supplies) else {
        return false;
    };
    entries.flatten().any(|supply| {
        let is = |file: &str, value: &str| {
            std::fs::read_to_string(supply.path().join(file)).is_ok_and(|v| v.trim() == value)
        };
        is("type", "Battery") && is("status", "Discharging") && !is("scope", "Device")
    })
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

/// `perch --tray-status [expanded|cameras]` and `perch --tray <command> [arg]`:
/// talk to the running app and print its answer. Returns the exit code, or
/// None to start the app: with none running, most commands start it and are
/// done then.
pub fn cli(args: &[String]) -> Option<i32> {
    match args.first().map(String::as_str) {
        Some("--tray-status") => {
            let line = match args.get(1).map(String::as_str) {
                Some("expanded") => "status expanded",
                Some("cameras") => "status cameras",
                _ => "status",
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
            // From a menu or launcher, with leave to bring a window forward.
            let token = std::env::var("XDG_ACTIVATION_TOKEN").unwrap_or_default();
            // (Brought forward first, "toggle" would hide it again.)
            if !token.is_empty() && !instance::in_background(name) && name != "toggle" {
                instance::ask(&format!("activate {token}"));
            }
            if instance::ask(&format!("command {name} {arg}")).is_some() {
                return Some(0);
            }
            if !instance::starts_perch(name) {
                return Some(1);
            }
            instance::start_for(name, arg);
            None
        }
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_widget_gets_cameras_and_nothing_else() {
        let state = json!({"connected": true, "unreviewedAlerts": 3,
            "recent": [{"id": "1"}], "notifications": [{"text": "x"}],
            "cameras": [{"name": "porch", "title": "Porch"}, {"name": "../x"}]});
        let status = camera_status(&state, false);
        let keys: Vec<_> = status.as_object().unwrap().keys().collect();
        assert_eq!(keys, ["running", "connected", "onBattery", "cameras"]);
        assert_eq!(status["cameras"].as_array().unwrap().len(), 1);
        let picture = status["cameras"][0]["picture"].as_str().unwrap();
        assert!(picture.ends_with("/f/api/porch/latest.jpg"), "{picture}");
        assert_eq!(
            camera_status(&json!({}), true),
            json!({"running": true, "connected": false, "onBattery": true, "cameras": []})
        );
    }

    #[test]
    fn on_battery_only_when_the_computers_own_discharges() {
        let dir = std::env::temp_dir().join(format!("perch-power-{}", std::process::id()));
        let supply = |name: &str, files: &[(&str, &str)]| {
            let supply = dir.join(name);
            std::fs::create_dir_all(&supply).unwrap();
            for (file, value) in files {
                std::fs::write(supply.join(file), format!("{value}\n")).unwrap();
            }
        };
        assert!(!on_battery(&dir), "a computer without any");
        supply("AC", &[("type", "Mains"), ("online", "0")]);
        supply(
            "mouse",
            &[
                ("type", "Battery"),
                ("status", "Discharging"),
                ("scope", "Device"),
            ],
        );
        supply("BAT0", &[("type", "Battery"), ("status", "Charging")]);
        assert!(!on_battery(&dir));
        supply("BAT0", &[("status", "Discharging")]);
        assert!(on_battery(&dir));
        let _ = std::fs::remove_dir_all(&dir);
    }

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
