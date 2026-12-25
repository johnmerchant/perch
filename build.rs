#![allow(
    clippy::expect_used,
    reason = "a build script reports failure by panicking"
)]

use cxx_qt_build::{CxxQtBuilder, QmlFile, QmlModule};
use std::path::{Path, PathBuf};

const HEADER_CC_DOES_NOT_TRACK: &str = "src/theme_icon.h";
const LIST_MODEL_BASE_FOR_QMLLINT: &str = "QtQml.Models";

fn add_sorted_qml_files(dir: &Path, out: &mut Vec<PathBuf>) {
    let mut entries: Vec<_> = std::fs::read_dir(dir)
        .expect("read the qml directory")
        .flatten()
        .map(|e| e.path())
        .collect();
    entries.sort();
    for path in entries {
        if path.is_dir() {
            add_sorted_qml_files(&path, out);
        } else if path.extension().is_some_and(|e| e == "qml") {
            out.push(path);
        }
    }
}

fn main() {
    println!("cargo::rerun-if-changed=qml");
    println!("cargo::rerun-if-changed={HEADER_CC_DOES_NOT_TRACK}");
    let mut files = Vec::new();
    add_sorted_qml_files(Path::new("qml"), &mut files);
    let module = QmlModule::new("dev.johnmerchant.perch")
        .depend(LIST_MODEL_BASE_FOR_QMLLINT)
        .qml_files(files.iter().map(|p| {
            let holds_shared_state = p.file_name().is_some_and(|n| n == "App.qml");
            QmlFile::from(p.clone()).singleton(holds_shared_state)
        }));

    CxxQtBuilder::new_qml_module(module)
        .qrc_resources([
            "data/icons/hicolor/scalable/apps/dev.johnmerchant.Perch.svg",
            "data/icons/hicolor/scalable/apps/dev.johnmerchant.Perch-alert.svg",
            "data/icons/hicolor/scalable/apps/dev.johnmerchant.Perch-symbolic.svg",
            "data/icons/hicolor/scalable/apps/dev.johnmerchant.Perch-alert-symbolic.svg",
            "data/objects/bicycle.svg",
            "data/objects/bird.svg",
            "data/objects/cat.svg",
            "data/objects/dog.svg",
            "data/objects/motorcycle.svg",
        ])
        .qt_module("Network")
        .files([
            "src/client_object.rs",
            "src/actions_object.rs",
            "src/request_object.rs",
            "src/chat_object.rs",
            "src/grid_object.rs",
            "src/timeline.rs",
            "src/live_object.rs",
            "src/live_popup_object.rs",
            "src/copies_object.rs",
            "src/power_object.rs",
            "src/exports_object.rs",
            "src/motion_object.rs",
            "src/shortcuts_object.rs",
            "src/explore_object.rs",
            "src/drag_object.rs",
            "src/faces_object.rs",
            "src/krunner_object.rs",
            "src/health_object.rs",
            "src/gamepad_object.rs",
            "src/talk_object.rs",
            "src/microphone.rs",
            "src/movement_object.rs",
            "src/taskbar_object.rs",
            "src/preroll_object.rs",
            "src/update_object.rs",
            "src/stream_info_object.rs",
            "src/recorded_object.rs",
            "src/native.rs",
        ])
        .qt_module("Widgets")
        .qt_module("Multimedia")
        .qt_module("QuickControls2")
        .qt_module("Quick")
        .build();
}
