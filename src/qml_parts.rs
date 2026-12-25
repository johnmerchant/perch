use std::path::Path;

const CAMERA_BOARD: &str = include_str!("../plasmoid/shared/CameraBoard.qml");
const CAMERA_WALL: &str = include_str!("../plasmoid/shared/CameraWall.qml");

fn imports(qml: &str, module: &str) -> bool {
    qml.lines()
        .filter_map(|line| line.trim().strip_prefix("import "))
        .any(|import| import.starts_with(module))
}

#[test]
fn parts_drawn_headless_import_no_plasma() {
    for part in [
        CAMERA_WALL,
        include_str!("../plasmoid/shared/VideoPreview.qml"),
        include_str!("../plasmoid/package/contents/ui/TimelineStrip.qml"),
        include_str!("../plasmoid/package/contents/ui/TrayIcon.qml"),
    ] {
        assert!(!imports(part, "org.kde.plasma"), "{part}");
    }
}

#[test]
fn a_plasma_without_the_lock_or_cover_watch_loses_only_that() {
    assert!(!imports(CAMERA_BOARD, "org.kde.plasma.workspace"));
    assert!(!imports(CAMERA_BOARD, "org.kde.plasma.wallpapers"));
    assert!(CAMERA_BOARD.contains(r#"Loader { id: cover; source: "CoverWatch.qml" }"#));
    assert!(CAMERA_BOARD.contains(r#"Loader { id: lock; source: "LockWatch.qml" }"#));
}

#[test]
fn qt_multimedia_is_loaded_only_for_live_video() {
    assert!(!imports(CAMERA_BOARD, "QtMultimedia"));
    assert!(!imports(CAMERA_WALL, "QtMultimedia"));
    assert!(CAMERA_WALL.contains(r#"source: "VideoPreview.qml""#));
}

#[test]
fn any_program_but_plasmashell_gets_the_lock_screens_wallpaper() {
    let main = include_str!("../plasmoid/wallpaper/contents/ui/main.qml");
    assert!(main.contains(r#"=== "plasmashell" ? "Desktop.qml" : "Lock.qml""#));
}

#[test]
fn no_calendar_has_a_maximum_date_as_kirigami_addons_1_16_loops_forever() {
    let pages = Path::new(env!("CARGO_MANIFEST_DIR")).join("qml");
    for page in std::fs::read_dir(pages).unwrap() {
        let path = page.unwrap().path();
        let qml = std::fs::read_to_string(&path).unwrap();
        assert!(!qml.contains("maximumDate:"), "{}", path.display());
    }
}
