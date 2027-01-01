use crate::bus::{self, At, Bus};
use crate::{desktop, frigate, instance, session, sync::lock};
use std::io::Read;
use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt};
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{Duration, Instant, SystemTime};

const TAKE_PICTURES_EVERY: Duration = Duration::from_secs(10);
const WALLPAPER_DRAWS_AT_MOST: usize = 9;
const ONE_PIXEL_PNG_AFTER_THE_LAST: &[u8] = b"\x89\x50\x4e\x47\x0d\x0a\x1a\x0a\x00\x00\x00\x0d\x49\x48\x44\x52\x00\x00\x00\x01\x00\x00\x00\x01\x08\x00\x00\x00\x00\x3a\x7e\x9b\x55\x00\x00\x00\x0a\x49\x44\x41\x54\x78\xda\x63\x60\x00\x00\x00\x02\x00\x01\xe5\x27\xde\xfc\x00\x00\x00\x00\x49\x45\x4e\x44\xae\x42\x60\x82";

struct Allowed {
    cameras: Vec<String>,
    server: String,
    watch: Option<UnixStream>,
}

impl Allowed {
    fn change(&mut self, cameras: Vec<String>, server: String, pictures: Option<&Path>) {
        self.cameras = cameras
            .into_iter()
            .filter(|c| !c.is_empty() && instance::valid_argument(c))
            .take(WALLPAPER_DRAWS_AT_MOST)
            .collect();
        self.server = server;
        remove_from(pictures);
        if self.cameras.is_empty() {
            self.watch = None;
        }
    }

    fn still_allows(&self, cameras: &[String], server: &str) -> bool {
        self.cameras == cameras && self.server == server
    }
}

static ALLOWED: Mutex<Allowed> = Mutex::new(Allowed {
    cameras: Vec::new(),
    server: String::new(),
    watch: None,
});

pub fn available() -> bool {
    let greeter_sees_another_runtime_directory =
        std::env::var_os("FLATPAK_ID").is_some() || std::env::var_os("SNAP").is_some();
    desktop::plasma() && directory().is_some() && !greeter_sees_another_runtime_directory
}

fn directory() -> Option<PathBuf> {
    let test_instance = std::env::var("PERCH_INSTANCE").unwrap_or_default();
    std::env::var_os("XDG_RUNTIME_DIR")
        .filter(|d| !d.is_empty())
        .map(|d| PathBuf::from(d).join(format!("perch-lock{test_instance}")))
}

pub fn chosen(setting: &str, server: &str, cameras: &[String]) -> Vec<String> {
    let setting = frigate::muted(setting);
    cameras
        .iter()
        .filter(|c| setting.contains(&format!("{server}/{c}")))
        .cloned()
        .collect()
}

pub fn allow(cameras: Vec<String>) {
    let mut allowed = lock(&ALLOWED);
    let server = session::current().map_or_else(String::new, |s| s.key.clone());
    allowed.change(cameras, server, directory().as_deref());
    if !allowed.cameras.is_empty() && allowed.watch.is_none() && available() {
        allowed.watch = start()
            .map_err(|e| log::warn!("no pictures for the lock screen: {e}"))
            .ok();
    }
}

fn start() -> std::io::Result<UnixStream> {
    let (ours, theirs) = UnixStream::pair()?;
    std::thread::Builder::new()
        .name("lock-screen".into())
        .spawn(move || {
            let Err(e) = watch(&theirs) else { return };
            log::warn!("no pictures for the lock screen: {e}");
            let mut allowed = lock(&ALLOWED);
            let no_other_watch_has_begun = bus::wait(&theirs, &[], Some(Duration::ZERO));
            if no_other_watch_has_begun {
                allowed.watch = None;
                remove();
            }
        })?;
    Ok(ours)
}

pub fn remove() {
    remove_from(directory().as_deref());
}

fn remove_from(pictures: Option<&Path>) {
    if let Some(dir) = pictures {
        let _ = std::fs::remove_dir_all(dir);
    }
}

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
    let mut pictures_are_out = false;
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
                due = Instant::now() + TAKE_PICTURES_EVERY;
                take_and_write();
                pictures_are_out = true;
            }
            Some(due.saturating_duration_since(Instant::now()))
        } else {
            if pictures_are_out {
                remove();
                pictures_are_out = false;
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

fn take_and_write() {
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
    if !allowed.still_allows(&cameras, &server) {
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
    Ok(whole_jpeg_alone(&picture)
        .ok_or("not a whole JPEG of a sane size")?
        .to_vec())
}

mod jpeg_marker {
    pub const START_OF_IMAGE: u16 = 0xffd8;
    pub const HUFFMAN_TABLES: u16 = 0xffc4;
    pub const RESERVED: u16 = 0xffc8;
    pub const ARITHMETIC_CODING: u16 = 0xffcc;
    pub const START_OF_SCAN: u16 = 0xffda;
    pub const END_OF_IMAGE_NEVER_WITHIN_A_SCAN: [u8; 2] = [0xff, 0xd9];
}

const WIDEST_FOR_THE_GREETERS_MEMORY: u16 = 4096;
const TALLEST_FOR_THE_GREETERS_MEMORY: u16 = 2160;

fn whole_jpeg_alone(data: &[u8]) -> Option<&[u8]> {
    let two = |at: usize| Some(u16::from_be_bytes([*data.get(at)?, *data.get(at + 1)?]));
    if two(0)? != jpeg_marker::START_OF_IMAGE {
        return None;
    }
    let mut size = None;
    let mut at = 2;
    loop {
        let marker = two(at)?;
        match marker {
            jpeg_marker::START_OF_SCAN => break,
            0xffc0..=0xffcf
                if !matches!(
                    marker,
                    jpeg_marker::HUFFMAN_TABLES
                        | jpeg_marker::RESERVED
                        | jpeg_marker::ARITHMETIC_CODING
                ) =>
            {
                size = Some((two(at + 7)?, two(at + 5)?));
            }
            0xff01..=0xfffe => {}
            _ => return None,
        }
        at += 2 + usize::from(two(at + 2)?);
    }
    let (width, height) = size?;
    if !(1..=WIDEST_FOR_THE_GREETERS_MEMORY).contains(&width)
        || !(1..=TALLEST_FOR_THE_GREETERS_MEMORY).contains(&height)
    {
        return None;
    }
    let end = data[at..]
        .windows(2)
        .position(|w| w == jpeg_marker::END_OF_IMAGE_NEVER_WITHIN_A_SCAN)?;
    Some(&data[..at + end + 2])
}

fn minute() -> u64 {
    SystemTime::now()
        .duration_since(SystemTime::UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
        / 60
}

fn write_to(dir: &Path, minute: u64, pictures: &[Vec<u8>]) -> std::io::Result<()> {
    std::fs::DirBuilder::new()
        .recursive(true)
        .mode(0o700)
        .create(dir)?;
    let unnamed_until_whole = dir.join("part");
    for good_for in [minute, minute + 1] {
        for (n, data) in pictures
            .iter()
            .map(Vec::as_slice)
            .chain([ONE_PIXEL_PNG_AFTER_THE_LAST])
            .enumerate()
        {
            let _ = std::fs::remove_file(&unnamed_until_whole);
            let mut file = std::fs::OpenOptions::new()
                .write(true)
                .create_new(true)
                .mode(0o600)
                .open(&unnamed_until_whole)?;
            std::io::Write::write_all(&mut file, data)?;
            std::fs::rename(&unnamed_until_whole, dir.join(format!("{good_for}-{n}")))?;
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

    fn test_directory(name: &str) -> PathBuf {
        std::env::temp_dir().join(format!("perch-lock-{name}-{}", std::process::id()))
    }

    fn nothing_allowed() -> Allowed {
        Allowed {
            cameras: Vec::new(),
            server: String::new(),
            watch: None,
        }
    }

    #[test]
    fn a_changed_choice_removes_the_pictures_of_the_one_before() {
        let dir = test_directory("changed");
        write_to(&dir, 100, &[vec![1]]).unwrap();
        nothing_allowed().change(vec!["yard".to_owned()], "a1".to_owned(), Some(&dir));
        assert!(!dir.exists());
    }

    #[test]
    fn allowing_no_camera_ends_the_watch_at_once() {
        let (ours, theirs) = UnixStream::pair().unwrap();
        let mut allowed = Allowed {
            watch: Some(ours),
            ..nothing_allowed()
        };
        allowed.change(vec!["yard".to_owned()], "a1".to_owned(), None);
        assert!(bus::wait(&theirs, &[], Some(Duration::ZERO)));
        allowed.change(Vec::new(), "a1".to_owned(), None);
        assert!(!bus::wait(&theirs, &[], Some(Duration::ZERO)));
    }

    #[test]
    fn pictures_taken_before_the_choice_changed_are_not_allowed() {
        let (yard, porch) = (["yard".to_owned()], ["porch".to_owned()]);
        let mut allowed = nothing_allowed();
        allowed.change(yard.to_vec(), "a1".to_owned(), None);
        assert!(allowed.still_allows(&yard, "a1"));
        assert!(!allowed.still_allows(&porch, "a1"));
        assert!(!allowed.still_allows(&yard, "b2"));
    }

    #[test]
    fn no_more_cameras_than_the_wallpaper_draws_and_none_with_an_odd_name() {
        let mut allowed = nothing_allowed();
        let odd = ["", "../config", "yard?x=1"].map(str::to_owned);
        allowed.change(odd.to_vec(), "a1".to_owned(), None);
        assert_eq!(allowed.cameras, NONE);
        let many = (0..20).map(|n| format!("camera{n}")).collect();
        allowed.change(many, "a1".to_owned(), None);
        assert_eq!(allowed.cameras.len(), WALLPAPER_DRAWS_AT_MOST);
        let wallpaper = include_str!("../plasmoid/wallpaper/contents/ui/Lock.qml");
        assert!(wallpaper.contains(&format!("model: {WALLPAPER_DRAWS_AT_MOST}\n")));
    }

    #[test]
    fn the_picture_after_the_last_is_one_pixel() {
        let (width, height) = (
            &ONE_PIXEL_PNG_AFTER_THE_LAST[16..20],
            &ONE_PIXEL_PNG_AFTER_THE_LAST[20..24],
        );
        assert_eq!((width, height), (&[0, 0, 0, 1][..], &[0, 0, 0, 1][..]));
    }

    #[test]
    fn nothing_is_allowed_until_the_setting_says_so() {
        assert_eq!(lock(&ALLOWED).cameras, NONE);
        assert!(lock(&ALLOWED).watch.is_none());
    }

    #[test]
    fn pictures_are_for_this_user_alone() {
        let dir = test_directory("private");
        write_to(&dir, 100, &[vec![1]]).unwrap();
        let mode = |p: &Path| std::fs::metadata(p).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode(&dir), 0o700);
        assert_eq!(mode(&dir.join("100-0")), 0o600);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn pictures_are_named_by_the_minute_they_are_good_for_so_old_ones_never_show() {
        let dir = test_directory("minutes");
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
        assert_eq!(
            std::fs::read(dir.join("100-2")).unwrap(),
            ONE_PIXEL_PNG_AFTER_THE_LAST
        );
        write_to(&dir, 102, &[]).unwrap();
        assert_eq!(names(), ["102-0", "103-0"]);
        assert_eq!(
            std::fs::read(dir.join("102-0")).unwrap(),
            ONE_PIXEL_PNG_AFTER_THE_LAST
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    fn imports(qml: &str) -> Vec<String> {
        let of = |l: &str| l.trim().strip_prefix("import ").map(str::to_owned);
        qml.lines().filter_map(of).collect()
    }

    #[test]
    fn the_greeter_dies_if_this_does_not_compile_so_it_imports_what_plasmas_own_do() {
        let main = include_str!("../plasmoid/wallpaper/contents/ui/main.qml");
        assert_eq!(imports(main), ["QtQuick", "org.kde.plasma.plasmoid"]);
    }

    #[test]
    fn what_is_drawn_beside_the_password_field_loads_nothing_but_qt_quick() {
        let lock = include_str!("../plasmoid/wallpaper/contents/ui/Lock.qml");
        assert_eq!(imports(lock), ["QtCore", "QtQuick"]);
        let shape = include_str!("../plasmoid/shared/GridShape.qml");
        assert_eq!(imports(shape), ["QtQuick"]);
    }

    #[test]
    fn what_is_drawn_beside_the_password_field_runs_and_connects_to_nothing() {
        for qml in [
            include_str!("../plasmoid/wallpaper/contents/ui/Lock.qml"),
            include_str!("../plasmoid/shared/GridShape.qml"),
        ] {
            for way_out in [
                "://",
                "XMLHttpRequest",
                "Loader",
                "createComponent",
                "createQmlObject",
                "openUrlExternally",
            ] {
                assert!(!qml.contains(way_out), "{way_out}");
            }
        }
    }

    #[test]
    fn the_greeter_gets_only_whole_jpegs_of_a_sane_size_and_nothing_after_them() {
        let of = |width: u16, height: u16| {
            let mut data = b"\xff\xd8\xff\xe0\x00\x04ab\xff\xc0\x00\x0b\x08".to_vec();
            data.extend(height.to_be_bytes());
            data.extend(width.to_be_bytes());
            data.extend(b"\x01\x01\x11\x00\xff\xda\x00\x02 picture \xff\xd9");
            data
        };
        let whole = of(1280, 720);
        assert_eq!(whole_jpeg_alone(&whole), Some(&whole[..]));
        let more = [&whole[..], b"more"].concat();
        assert_eq!(whole_jpeg_alone(&more), Some(&whole[..]));
        for cut in 0..whole.len() {
            assert_eq!(whole_jpeg_alone(&whole[..cut]), None);
        }
        assert_eq!(whole_jpeg_alone(&of(65000, 65000)), None);
        assert_eq!(whole_jpeg_alone(&of(0, 720)), None);
        assert_eq!(
            whole_jpeg_alone(b"\xff\xd8\xff\xda\x00\x02 no size \xff\xd9"),
            None
        );
        assert_eq!(whole_jpeg_alone(b"<html>"), None);
    }
}
