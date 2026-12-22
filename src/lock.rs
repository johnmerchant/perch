//! Pictures for the lock screen. Plasma's lock screen draws Perch's
//! wallpaper in its greeter, a process of the same user that takes the
//! password and must never be put at risk. So the greeter runs nothing of
//! Perch's, connects to nothing and gets no address: while the screen is
//! locked, and only with the user's setting on, this writes the latest
//! pictures of the cameras chosen for it as files, which the wallpaper
//! draws (plasmoid/wallpaper/contents/ui/Lock.qml).
//!
//! The files are in the user's runtime directory (in memory, readable by
//! that user alone), named by the minute they are good for, so pictures of
//! a Perch that has stopped are not shown as if they were new. They go when
//! the screen is unlocked, the setting is turned off, or Perch quits.
//!
//! With the setting off there is no thread and no D-Bus connection.

use crate::bus::{self, At, Bus};
use crate::{frigate, instance, session, sync::lock};
use std::io::Read;
use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt};
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{Duration, Instant, SystemTime};

/// How often pictures are taken while the screen is locked.
const EVERY: Duration = Duration::from_secs(10);
/// As many as the wallpaper draws.
const MOST: usize = 9;
/// Follows the last picture, so that the wallpaper looks no further: a PNG
/// of one pixel.
const END: &[u8] = b"\x89\x50\x4e\x47\x0d\x0a\x1a\x0a\x00\x00\x00\x0d\x49\x48\x44\x52\x00\x00\x00\x01\x00\x00\x00\x01\x08\x00\x00\x00\x00\x3a\x7e\x9b\x55\x00\x00\x00\x0a\x49\x44\x41\x54\x78\xda\x63\x60\x00\x00\x00\x02\x00\x01\xe5\x27\xde\xfc\x00\x00\x00\x00\x49\x45\x4e\x44\xae\x42\x60\x82";

/// What may be shown; nothing until the setting says so.
struct Allowed {
    cameras: Vec<String>,
    /// The server they are on: another may have cameras of the same names.
    server: String,
    /// While the screen is watched. Closing it ends that at once.
    watch: Option<UnixStream>,
}

static ALLOWED: Mutex<Allowed> = Mutex::new(Allowed {
    cameras: Vec::new(),
    server: String::new(),
    watch: None,
});

/// Whether this Perch can do it: a sandbox (Flatpak, Snap) has a runtime
/// directory of its own, which the greeter does not look in.
pub fn available() -> bool {
    directory().is_some()
        && std::env::var_os("FLATPAK_ID").is_none()
        && std::env::var_os("SNAP").is_none()
}

/// Where the wallpaper looks. `PERCH_INSTANCE`, a test's copy, has its own.
fn directory() -> Option<PathBuf> {
    let instance = std::env::var("PERCH_INSTANCE").unwrap_or_default();
    std::env::var_os("XDG_RUNTIME_DIR")
        .filter(|d| !d.is_empty())
        .map(|d| PathBuf::from(d).join(format!("perch-lock{instance}")))
}

/// The cameras of `server` that the setting (`server/camera`, separated by
/// commas) lets the lock screen show.
pub fn chosen(setting: &str, server: &str, cameras: &[String]) -> Vec<String> {
    let setting = frigate::muted(setting);
    cameras
        .iter()
        .filter(|c| setting.contains(&format!("{server}/{c}")))
        .cloned()
        .collect()
}

/// Let the lock screen show `cameras`, of the server signed in to, and no
/// others; none turns it off.
pub fn allow(cameras: Vec<String>) {
    let mut allowed = lock(&ALLOWED);
    allowed.cameras = cameras
        .into_iter()
        .filter(|c| !c.is_empty() && instance::valid_argument(c))
        .take(MOST)
        .collect();
    allowed.server = session::current().map_or_else(String::new, |s| s.key.clone());
    // Those written may be of cameras no longer allowed.
    remove();
    if allowed.cameras.is_empty() {
        allowed.watch = None;
    } else if allowed.watch.is_none() && available() {
        allowed.watch = start()
            .map_err(|e| log::warn!("no pictures for the lock screen: {e}"))
            .ok();
    }
}

/// Watch the screen on a thread of its own, until what this returns closes.
fn start() -> std::io::Result<UnixStream> {
    let (ours, theirs) = UnixStream::pair()?;
    std::thread::Builder::new()
        .name("lock-screen".into())
        .spawn(move || {
            let Err(e) = watch(&theirs) else { return };
            log::warn!("no pictures for the lock screen: {e}");
            let mut allowed = lock(&ALLOWED);
            // Unless another watch has begun since.
            if bus::wait(&theirs, &[], Some(Duration::ZERO)) {
                allowed.watch = None;
                remove();
            }
        })?;
    Ok(ours)
}

/// Remove the pictures; at start (a Perch that crashed may have left some)
/// and at exit.
pub fn remove() {
    if let Some(dir) = directory() {
        let _ = std::fs::remove_dir_all(dir);
    }
}

/// Follow the screen locking and unlocking until told to stop, asleep but
/// for the pictures while it is locked.
fn watch(stop: &UnixStream) -> Result<(), bus::Error> {
    const NAME: &str = "org.freedesktop.ScreenSaver";
    let screen = At {
        service: NAME,
        path: "/org/freedesktop/ScreenSaver",
        interface: NAME,
    };
    let bus = Bus::session()?;
    bus.follow(&format!(
        "type='signal',sender='{NAME}',interface='{NAME}',member='ActiveChanged'"
    ))?;
    let active = bus.call(screen.method("GetActive")?, Duration::from_secs(5));
    let mut locked = active.is_ok_and(|a| a.get1() == Some(true));

    let mut due = Instant::now();
    let mut wrote = false;
    loop {
        while let Some(signal) = bus.pop_message() {
            if signal.member().is_some_and(|m| &*m == "ActiveChanged") {
                locked = signal.get1().unwrap_or(locked);
            }
        }
        if !bus.is_connected() {
            return Err(bus::Error::new_failed("the session bus went away"));
        }
        let sleep = if locked {
            if Instant::now() >= due {
                due = Instant::now() + EVERY;
                write();
                wrote = true;
            }
            Some(due.saturating_duration_since(Instant::now()))
        } else {
            if wrote {
                remove();
                wrote = false;
            }
            due = Instant::now();
            None
        };
        if !bus::wait(stop, &[&bus], sleep) {
            return Ok(());
        }
        let _ = bus.read_write(Some(Duration::ZERO));
    }
}

/// Take a picture of each allowed camera and write them out.
fn write() {
    let (cameras, server) = {
        let allowed = lock(&ALLOWED);
        (allowed.cameras.clone(), allowed.server.clone())
    };
    let Some(session) = session::current().filter(|s| s.key == server) else {
        return;
    };
    let pictures: Vec<Vec<u8>> = cameras
        .iter()
        .filter_map(|camera| {
            picture(&session, camera)
                .map_err(|e| log::warn!("lock screen picture of {camera}: {e}"))
                .ok()
        })
        .collect();
    let allowed = lock(&ALLOWED);
    // Changed while they were taken: none of them are to be shown.
    if allowed.cameras != cameras || allowed.server != server {
        return;
    }
    if let Some(dir) = directory() {
        if let Err(e) = write_to(&dir, minute(), &pictures) {
            log::warn!("lock screen pictures: {e}");
        }
    }
}

fn picture(session: &session::Session, camera: &str) -> Result<Vec<u8>, session::BoxError> {
    let resp = session.send(
        "GET",
        &format!("/api/{camera}/latest.jpg?height=720"),
        None,
        &[],
    )?;
    if !resp.status().is_success() {
        return Err(format!("HTTP {}", resp.status().as_u16()).into());
    }
    let mut picture = Vec::new();
    resp.into_body()
        .into_with_config()
        .limit(8 << 20)
        .reader()
        .read_to_end(&mut picture)?;
    Ok(jpeg(&picture)
        .ok_or("not a whole JPEG of a sane size")?
        .to_vec())
}

/// The whole JPEG that `data` starts with, without what may follow it: the
/// greeter is handed nothing else, and none of a size that costs it much
/// memory (they were asked for 720 pixels high).
fn jpeg(data: &[u8]) -> Option<&[u8]> {
    let two = |at: usize| Some(u16::from_be_bytes([*data.get(at)?, *data.get(at + 1)?]));
    if two(0)? != 0xffd8 {
        return None;
    }
    let mut size = None;
    let mut at = 2;
    loop {
        let marker = two(at)?;
        match marker {
            // The picture itself, up to the end marker, which cannot occur
            // within it.
            0xffda => break,
            // Start of frame; C4, C8 and CC are other things.
            0xffc0..=0xffcf if !matches!(marker, 0xffc4 | 0xffc8 | 0xffcc) => {
                size = Some((two(at + 7)?, two(at + 5)?));
            }
            0xff01..=0xfffe => {}
            _ => return None,
        }
        at += 2 + usize::from(two(at + 2)?);
    }
    let (width, height) = size?;
    if !(1..=4096).contains(&width) || !(1..=2160).contains(&height) {
        return None;
    }
    let end = data[at..].windows(2).position(|w| w == b"\xff\xd9")?;
    Some(&data[..at + end + 2])
}

fn minute() -> u64 {
    SystemTime::now()
        .duration_since(SystemTime::UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
        / 60
}

/// Write `pictures` as `<minute>-<n>`, for this minute and the next, each
/// whole before it has its name; and remove those of minutes gone by.
fn write_to(dir: &Path, minute: u64, pictures: &[Vec<u8>]) -> std::io::Result<()> {
    std::fs::DirBuilder::new()
        .recursive(true)
        .mode(0o700)
        .create(dir)?;
    let part = dir.join("part");
    for good_for in [minute, minute + 1] {
        for (n, data) in pictures.iter().map(Vec::as_slice).chain([END]).enumerate() {
            let _ = std::fs::remove_file(&part);
            let mut file = std::fs::OpenOptions::new()
                .write(true)
                .create_new(true)
                .mode(0o600)
                .open(&part)?;
            std::io::Write::write_all(&mut file, data)?;
            std::fs::rename(&part, dir.join(format!("{good_for}-{n}")))?;
        }
    }
    for old in std::fs::read_dir(dir)?.flatten() {
        let name = old.file_name();
        let named = name.to_str().and_then(|n| n.split_once('-'));
        if named
            .and_then(|(m, _)| m.parse::<u64>().ok())
            .is_none_or(|m| m < minute)
        {
            let _ = std::fs::remove_file(old.path());
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::PermissionsExt;

    const NONE: [String; 0] = [];

    #[test]
    fn only_the_cameras_chosen_on_this_server() {
        let cameras = ["porch".to_owned(), "yard".to_owned()];
        assert_eq!(chosen("", "a1", &cameras), NONE);
        assert_eq!(chosen("porch", "a1", &cameras), NONE);
        assert_eq!(chosen("a1/porch,b2/yard", "a1", &cameras), ["porch"]);
        assert_eq!(chosen("a1/porch,b2/yard", "b2", &cameras), ["yard"]);
        assert_eq!(chosen("a1/gone", "a1", &cameras), NONE);
        assert_eq!(chosen("/porch", "a1", &cameras), NONE);
    }

    #[test]
    fn nothing_is_allowed_until_the_setting_says_so() {
        assert_eq!(lock(&ALLOWED).cameras, NONE);
        assert!(lock(&ALLOWED).watch.is_none());
    }

    #[test]
    fn pictures_are_private_and_good_for_two_minutes() {
        let dir = std::env::temp_dir().join(format!("perch-lock-test-{}", std::process::id()));
        let names = || {
            let mut names: Vec<_> = std::fs::read_dir(&dir)
                .unwrap()
                .map(|f| f.unwrap().file_name().into_string().unwrap())
                .collect();
            names.sort();
            names
        };
        write_to(&dir, 100, &[vec![1], vec![2]]).unwrap();
        assert_eq!(
            names(),
            ["100-0", "100-1", "100-2", "101-0", "101-1", "101-2"]
        );
        assert_eq!(std::fs::read(dir.join("101-1")).unwrap(), [2]);
        assert_eq!(std::fs::read(dir.join("100-2")).unwrap(), END);
        let mode = |p: &Path| std::fs::metadata(p).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode(&dir), 0o700);
        assert_eq!(mode(&dir.join("100-0")), 0o600);
        // None came: only the end is there to find.
        write_to(&dir, 102, &[]).unwrap();
        assert_eq!(names(), ["102-0", "103-0"]);
        assert_eq!(std::fs::read(dir.join("102-0")).unwrap(), END);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// The greeter dies if the wallpaper's own file does not compile, so
    /// that imports what Plasma's wallpapers do and no more; and what is
    /// drawn beside the password field runs no program and loads nothing
    /// that could.
    #[test]
    fn the_greeter_loads_nothing_but_qt_quick() {
        let imports = |qml: &str| -> Vec<String> {
            let of = |l: &str| l.trim().strip_prefix("import ").map(str::to_owned);
            qml.lines().filter_map(of).collect()
        };
        let main = include_str!("../plasmoid/wallpaper/contents/ui/main.qml");
        assert_eq!(imports(main), ["QtQuick", "org.kde.plasma.plasmoid"]);
        let lock = include_str!("../plasmoid/wallpaper/contents/ui/Lock.qml");
        assert_eq!(imports(lock), ["QtCore", "QtQuick"]);
        let shape = include_str!("../plasmoid/shared/GridShape.qml");
        assert_eq!(imports(shape), ["QtQuick"]);
    }

    #[test]
    fn only_whole_jpegs_of_a_sane_size() {
        let of = |width: u16, height: u16| {
            let mut data = b"\xff\xd8\xff\xe0\x00\x04ab\xff\xc0\x00\x0b\x08".to_vec();
            data.extend(height.to_be_bytes());
            data.extend(width.to_be_bytes());
            data.extend(b"\x01\x01\x11\x00\xff\xda\x00\x02 picture \xff\xd9");
            data
        };
        let whole = of(1280, 720);
        assert_eq!(jpeg(&whole), Some(&whole[..]));
        let more = [&whole[..], b"more"].concat();
        assert_eq!(jpeg(&more), Some(&whole[..]));
        for cut in 0..whole.len() {
            assert_eq!(jpeg(&whole[..cut]), None);
        }
        assert_eq!(jpeg(&of(65000, 65000)), None);
        assert_eq!(jpeg(&of(0, 720)), None);
        assert_eq!(jpeg(b"\xff\xd8\xff\xda\x00\x02 no size \xff\xd9"), None);
        assert_eq!(jpeg(b"<html>"), None);
    }
}
