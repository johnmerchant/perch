use crate::{client_object::cache_dir, instance, proxy, session};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{Duration, Instant, SystemTime};

const START_THE_APP: Option<i32> = None;
const SNAPSHOT_EVERY_WITH_POPUP_OPEN: Duration = Duration::from_secs(3);
const SNAPSHOT_EVERY: Duration = Duration::from_secs(60);

static STATE: Mutex<String> = Mutex::new(String::new());
static SNAPSHOT_FETCH_STARTED: Mutex<Option<HashMap<String, Instant>>> = Mutex::new(None);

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

pub fn status(expanded: bool) -> String {
    let mut state: Value = serde_json::from_str(&crate::sync::lock(&STATE)).unwrap_or(json!({}));
    state["running"] = json!(true);
    state["problems"] = crate::sync::lock(&PROBLEMS).clone();
    let every = if expanded {
        SNAPSHOT_EVERY_WITH_POPUP_OPEN
    } else {
        SNAPSHOT_EVERY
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
                cam["snapshot"] = json!(crate::urls::file_url(&path));
                cam["snapshotTime"] = json!(u64::try_from(secs.as_millis()).unwrap_or(u64::MAX));
            }
            refresh_if_older_than(&name, every);
        }
    }
    state.to_string()
}

pub struct Dismissal {
    pub to_review: Vec<String>,
    pub kept: Vec<Value>,
}

pub fn dismiss(notifications: Vec<Value>, newest_shown_ms: &str) -> Dismissal {
    let newest_shown = if newest_shown_ms.is_empty() {
        f64::INFINITY
    } else {
        newest_shown_ms.parse().unwrap_or(f64::NEG_INFINITY)
    };
    let (dismissed, kept): (Vec<Value>, Vec<Value>) = notifications
        .into_iter()
        .partition(|n| n["at"].as_f64().is_some_and(|at| at <= newest_shown));
    let to_review = dismissed
        .iter()
        .filter_map(|n| n["id"].as_str())
        .filter(|id| !id.is_empty())
        .map(str::to_owned)
        .collect();
    Dismissal { to_review, kept }
}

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

fn refresh_if_older_than(camera: &str, every: Duration) {
    {
        let mut fetched = crate::sync::lock(&SNAPSHOT_FETCH_STARTED);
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

pub fn last_picture(camera: &str) -> Option<(String, u64)> {
    if !instance::valid_argument(camera) {
        return None;
    }
    refresh_if_older_than(camera, SNAPSHOT_EVERY);
    let path = snapshot_path(camera);
    let taken = std::fs::metadata(&path).and_then(|m| m.modified()).ok()?;
    let secs = taken.duration_since(SystemTime::UNIX_EPOCH).ok()?.as_secs();
    let url_new_with_each_picture = format!("{}#{secs}", crate::urls::file_url(&path));
    Some((url_new_with_each_picture, secs))
}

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
            let activation_token = std::env::var("XDG_ACTIVATION_TOKEN").unwrap_or_default();
            let would_hide_what_was_just_shown = name == "toggle";
            if !activation_token.is_empty()
                && !instance::in_background(name)
                && !would_hide_what_was_just_shown
            {
                instance::ask(&format!("activate {activation_token}"));
            }
            if instance::ask(&format!("command {name} {arg}")).is_some() {
                return Some(0);
            }
            if !instance::starts_perch(name) {
                return Some(1);
            }
            instance::start_for(name, arg);
            START_THE_APP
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
    fn dismissing_leaves_what_came_after_the_popup_was_drawn() {
        let all = || {
            vec![
                json!({"at": 3000.0, "id": "new"}),
                json!({"at": 2000, "id": "seen"}),
                json!({"at": 1000, "severity": "connection"}),
            ]
        };
        let seen = dismiss(all(), "2000");
        assert_eq!(seen.to_review, ["seen"]);
        assert_eq!(seen.kept, [json!({"at": 3000.0, "id": "new"})]);
        let everything = dismiss(all(), "");
        assert_eq!(everything.to_review, ["new", "seen"]);
        assert_eq!(everything.kept.len(), 0);
        let nonsense = dismiss(all(), "x");
        assert_eq!(nonsense.to_review.len(), 0);
        assert_eq!(nonsense.kept.len(), 3);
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

    #[test]
    fn the_applet_carries_a_copy_of_the_apps_icon() {
        let app = include_bytes!(
            "../data/icons/hicolor/scalable/apps/dev.johnmerchant.Perch-symbolic.svg"
        );
        let applet = include_bytes!(
            "../plasmoid/package/contents/icons/dev.johnmerchant.Perch-symbolic.svg"
        );
        assert_eq!(app.as_slice(), applet.as_slice());
    }
}
