#![allow(
    unsafe_code,
    clippy::multiple_unsafe_ops_per_block,
    reason = "cxx-qt's bridge needs unsafe extern C++, and start-up reaches Qt's objects by pointer"
)]

use cxx::{type_id, ExternType};
use cxx_qt::casting::{Downcast, Upcast};
use cxx_qt_lib::{
    QByteArray, QGuiApplication, QQmlApplicationEngine, QQuickStyle, QString, QUrl, QVector,
};
use std::mem::MaybeUninit;
use std::pin::Pin;

#[cxx_qt::bridge]
pub mod ffi {
    unsafe extern "C++" {
        include!("cxx-qt-lib/common.h");
        include!("cxx-qt-lib/qstring.h");
        type QString = cxx_qt_lib::QString;
        include!("cxx-qt-lib/qurl.h");
        type QUrl = cxx_qt_lib::QUrl;
        include!("cxx-qt-lib/qbytearray.h");
        type QByteArray = cxx_qt_lib::QByteArray;
        include!("cxx-qt-lib/qvector.h");
        type QVector_QByteArray = cxx_qt_lib::QVector<QByteArray>;
        include!("cxx-qt-lib/qlist.h");
        type QList_QObjectMutPtr = cxx_qt_lib::QList<cxx_qt_lib::QObjectMutPtr>;
        include!("cxx-qt-lib/qimage.h");
        type QImage = cxx_qt_lib::QImage;
        include!("cxx-qt-lib-extras/gui/qapplication.h");
        type QApplication = cxx_qt_lib_extras::QApplication;

        include!(<QtGui/QIcon>);
        type QIcon;
        include!(<QtGui/QWindow>);
        type QWindowList = super::QWindowList;
        include!(<QtGui/QGuiApplication>);
        #[cxx_name = "QGuiApplication"]
        type GuiApplicationStatics;
        #[cxx_name = "QCoreApplication"]
        type CoreApplicationStatics;
        #[cxx_name = "QImage"]
        type ImageWithSave;
        include!(<QtQml/QQmlApplicationEngine>);
        #[cxx_name = "QQmlApplicationEngine"]
        type EngineWithRootObjects;
    }

    #[namespace = "QNetworkInformation"]
    unsafe extern "C++" {
        include!(<QtNetwork/QNetworkInformation>);
        type Features = super::NetworkFeatures;
        type Reachability = super::NetworkReachability;
        type TransportMedium = super::NetworkTransportMedium;
    }

    unsafe extern "C++Qt" {
        #[qobject]
        type QWindow;

        include!(<QtQuick/QQuickWindow>);
        #[qobject]
        #[base = QWindow]
        type QQuickWindow;

        include!(<QtCore/QTimer>);
        #[qobject]
        type QTimer;

        #[qsignal]
        pub unsafe fn destroyed(self: Pin<&mut QTimer>, object: *mut QObject);

        #[qobject]
        type QNetworkInformation;

        #[qsignal]
        #[cxx_name = "reachabilityChanged"]
        pub fn reachability_changed(
            self: Pin<&mut QNetworkInformation>,
            reachability: Reachability,
        );

        #[qsignal]
        #[cxx_name = "transportMediumChanged"]
        pub fn transport_medium_changed(
            self: Pin<&mut QNetworkInformation>,
            medium: TransportMedium,
        );

        #[qsignal]
        #[cxx_name = "isMeteredChanged"]
        pub fn is_metered_changed(self: Pin<&mut QNetworkInformation>, metered: bool);
    }

    unsafe extern "C++" {
        #[Self = "GuiApplicationStatics"]
        #[cxx_name = "setWindowIcon"]
        fn set_window_icon(icon: &QIcon);

        #[Self = "GuiApplicationStatics"]
        #[cxx_name = "setQuitOnLastWindowClosed"]
        fn set_quit_on_last_window_closed(quit: bool);

        #[Self = "GuiApplicationStatics"]
        #[cxx_name = "topLevelWindows"]
        fn top_level_windows() -> QWindowList;

        #[Self = "CoreApplicationStatics"]
        #[cxx_name = "setQuitLockEnabled"]
        fn set_quit_lock_enabled(enabled: bool);

        #[Self = "CoreApplicationStatics"]
        fn quit();

        #[Self = "QTimer"]
        #[cxx_name = "singleShot"]
        unsafe fn single_shot(
            msec: i32,
            receiver: *const QObject,
            slot_macro_string: *const c_char,
        );

        #[cxx_name = "rootObjects"]
        fn root_objects(self: &EngineWithRootObjects) -> QList_QObjectMutPtr;

        #[cxx_name = "isEmpty"]
        fn is_empty(self: &QWindowList) -> bool;

        #[cxx_name = "takeFirst"]
        fn take_first(self: &mut QWindowList) -> *mut QWindow;

        #[cxx_name = "isVisible"]
        fn is_visible(self: &QWindow) -> bool;

        #[cxx_name = "isExposed"]
        fn is_exposed(self: &QWindow) -> bool;

        #[cxx_name = "grabWindow"]
        fn grab_window(self: Pin<&mut QQuickWindow>) -> QImage;

        #[cxx_name = "setPersistentGraphics"]
        fn set_persistent_graphics(self: Pin<&mut QQuickWindow>, persistent: bool);

        #[cxx_name = "setPersistentSceneGraph"]
        fn set_persistent_scene_graph(self: Pin<&mut QQuickWindow>, persistent: bool);

        unsafe fn save(
            self: &ImageWithSave,
            file_name: &QString,
            format_or_null_for_suffix: *const c_char,
            quality: i32,
        ) -> bool;

        #[Self = "QNetworkInformation"]
        #[cxx_name = "loadBackendByFeatures"]
        fn load_backend_by_features(features: Features) -> bool;

        #[Self = "QNetworkInformation"]
        fn instance() -> *mut QNetworkInformation;

        #[cxx_name = "isMetered"]
        fn is_metered(self: &QNetworkInformation) -> bool;

        fn reachability(self: &QNetworkInformation) -> Reachability;
    }

    #[namespace = "rust::cxxqtlib1"]
    unsafe extern "C++" {
        #[cxx_name = "qapplicationNew"]
        fn new_application(args: &QVector_QByteArray) -> UniquePtr<QApplication>;

        #[cxx_name = "new_ptr"]
        fn new_timer_without_parent() -> *mut QTimer;

        #[cxx_name = "drop"]
        fn drop_window_list(list: &mut QWindowList);
    }

    #[namespace = "perch"]
    unsafe extern "C++" {
        include!("perch/src/theme_icon.h");
        #[cxx_name = "themeIconOnHeap"]
        fn theme_icon_on_heap(name: &QString, fallback_file: &QString) -> UniquePtr<QIcon>;
    }
}

#[repr(transparent)]
#[derive(Clone, Copy)]
pub struct NetworkFeatures(i32);

// SAFETY: QFlags<Feature> holds one int, trivially copied and destroyed.
unsafe impl ExternType for NetworkFeatures {
    type Id = type_id!("QNetworkInformation::Features");
    type Kind = cxx::kind::Trivial;
}

const FEATURE_REACHABILITY: i32 = 0x1;

#[repr(transparent)]
#[derive(Clone, Copy)]
pub struct NetworkReachability(i32);

// SAFETY: an enum class of int.
unsafe impl ExternType for NetworkReachability {
    type Id = type_id!("QNetworkInformation::Reachability");
    type Kind = cxx::kind::Trivial;
}

#[repr(transparent)]
#[derive(Clone, Copy)]
pub struct NetworkTransportMedium(i32);

// SAFETY: an enum class of int.
unsafe impl ExternType for NetworkTransportMedium {
    type Id = type_id!("QNetworkInformation::TransportMedium");
    type Kind = cxx::kind::Trivial;
}

#[repr(C)]
pub struct QWindowList {
    _three_words_as_every_qlist: MaybeUninit<[usize; 3]>,
}

// SAFETY: cxx-qt-lib/qlist.h declares every QList relocatable, and Drop runs the C++ destructor.
unsafe impl ExternType for QWindowList {
    type Id = type_id!("QWindowList");
    type Kind = cxx::kind::Trivial;
}

impl Drop for QWindowList {
    fn drop(&mut self) {
        ffi::drop_window_list(self);
    }
}

const MAIN_QML: &str = "qrc:/qt/qml/dev/johnmerchant/perch/qml/Main.qml";
const SLOT_DELETE_LATER: &std::ffi::CStr = c"1deleteLater()";
const FORMATS_DEFAULT_QUALITY: i32 = -1;
const APP_ID: &str = "dev.johnmerchant.Perch";
const BUILT_IN_ICON: &str =
    ":/qt/qml/dev/johnmerchant/perch/data/icons/hicolor/scalable/apps/dev.johnmerchant.Perch.svg";

pub fn run_app() -> i32 {
    let mut only_the_program_name = QVector::<QByteArray>::default();
    only_the_program_name.append(QByteArray::from("perch"));

    let mut widget_app_outliving_engine = ffi::new_application(&only_the_program_name);
    let Some(mut app_ref) = widget_app_outliving_engine.as_mut() else {
        return 1;
    };
    app_ref
        .as_mut()
        .set_application_name(&QString::from("perch"));
    app_ref
        .as_mut()
        .set_application_display_name(&QString::from("Perch"));
    app_ref
        .as_mut()
        .set_application_version(&QString::from(env!("CARGO_PKG_VERSION")));
    app_ref
        .as_mut()
        .set_organization_name(&QString::from("perch"));
    QGuiApplication::set_desktop_file_name(&QString::from(APP_ID));
    let installed_or_built_in_icon =
        ffi::theme_icon_on_heap(&QString::from(APP_ID), &QString::from(BUILT_IN_ICON));
    if let Some(icon) = installed_or_built_in_icon.as_ref() {
        ffi::GuiApplicationStatics::set_window_icon(icon);
    }
    keep_running_with_no_window();

    if std::env::var_os("QT_QUICK_CONTROLS_STYLE").is_none_or(|s| s.is_empty()) {
        QQuickStyle::set_style(&QString::from("org.kde.desktop"));
    }

    let mut engine = QQmlApplicationEngine::new();
    let Some(mut engine_ref) = engine.as_mut() else {
        return 1;
    };
    engine_ref.as_mut().load(&QUrl::from(MAIN_QML));
    // SAFETY: EngineWithRootObjects is the same C++ class under another Rust name.
    let roots = unsafe { &*std::ptr::from_ref(&*engine_ref).cast::<ffi::EngineWithRootObjects>() }
        .root_objects();
    let Some(main) = roots.iter().next().copied() else {
        return 1;
    };

    release_graphics_when_hidden(main.as_mut_ptr());
    screenshot_test_hook(main.as_mut_ptr());
    app_ref.exec()
}

fn keep_running_with_no_window() {
    ffi::GuiApplicationStatics::set_quit_on_last_window_closed(false);
    ffi::CoreApplicationStatics::set_quit_lock_enabled(false);
}

fn release_graphics_when_hidden(main: *mut cxx_qt::QObject) {
    // SAFETY: the engine's first root object, just made, which Qt never moves.
    let main = unsafe { Pin::new_unchecked(&mut *main) };
    if let Some(mut window) = main
        .downcast_pin::<ffi::QWindow>()
        .and_then(Downcast::downcast_pin::<ffi::QQuickWindow>)
    {
        window.as_mut().set_persistent_scene_graph(false);
        window.set_persistent_graphics(false);
    }
}

fn screenshot_test_hook(main: *mut cxx_qt::QObject) {
    let Some(shot) = std::env::var("PERCH_SCREENSHOT")
        .ok()
        .filter(|s| !s.is_empty())
    else {
        return;
    };
    let delay_ms = std::env::var("PERCH_SCREENSHOT_DELAY")
        .ok()
        .and_then(|d| d.trim().parse().ok())
        .unwrap_or(3000);
    let timer_shooting_when_deleted = ffi::new_timer_without_parent();
    let main_address_for_send_closure = main as usize;
    // SAFETY: `new_ptr` returns a new object, never null, which nothing else refers to yet.
    let mut pinned = unsafe { Pin::new_unchecked(&mut *timer_shooting_when_deleted) };
    pinned
        .as_mut()
        .on_destroyed(move |_, _| {
            save_every_visible_window_and_quit(main_address_for_send_closure as *mut _, &shot);
        })
        .release();
    let receiver = std::ptr::from_ref(Upcast::<cxx_qt::QObject>::upcast(&*pinned));
    // SAFETY: the timer lives until the slot deletes it, and the slot name is a C string.
    unsafe { ffi::QTimer::single_shot(delay_ms, receiver, SLOT_DELETE_LATER.as_ptr()) };
}

fn save_every_visible_window_and_quit(main: *mut cxx_qt::QObject, shot: &str) {
    // SAFETY: the engine's first root object, alive while the event loop that runs this runs.
    let main_object = unsafe { Pin::new_unchecked(&mut *main) };
    let main_window = main_object
        .downcast_pin::<ffi::QWindow>()
        .and_then(Downcast::downcast_pin::<ffi::QQuickWindow>);
    let main_ptr = main_window
        .as_ref()
        .map_or(std::ptr::null(), |w| std::ptr::from_ref(&**w));
    if let Some(window) = main_window {
        save(window, shot);
    }
    let mut windows = ffi::GuiApplicationStatics::top_level_windows();
    let mut n = 0;
    while !windows.is_empty() {
        let window = windows.take_first();
        // SAFETY: Qt's list of its live top-level windows, just taken.
        let Some(window) = (unsafe { window.as_mut() }) else {
            continue;
        };
        // SAFETY: a QWindow, which Qt never moves.
        let window = unsafe { Pin::new_unchecked(window) };
        if !window.is_visible() {
            continue;
        }
        let Some(quick) = window.downcast_pin::<ffi::QQuickWindow>() else {
            continue;
        };
        if std::ptr::eq(&raw const *quick, main_ptr) {
            continue;
        }
        n += 1;
        save(quick, &numbered_beside(shot, n));
    }
    ffi::CoreApplicationStatics::quit();
}

fn numbered_beside(shot: &str, n: i32) -> String {
    match shot.rfind('.') {
        Some(dot) => format!("{}-{n}{}", &shot[..dot], &shot[dot..]),
        None => format!("{shot}-{n}"),
    }
}

fn save(window: Pin<&mut ffi::QQuickWindow>, file: &str) {
    save_image(&window.grab_window(), file, FORMATS_DEFAULT_QUALITY);
}

pub fn save_image(image: &cxx_qt_lib::QImage, file: &str, quality: i32) -> bool {
    // SAFETY: ImageWithSave is the same C++ class, QImage, under another Rust name.
    let image = unsafe { &*std::ptr::from_ref(image).cast::<ffi::ImageWithSave>() };
    // SAFETY: a null format means "from the file name".
    unsafe { image.save(&QString::from(file), std::ptr::null(), quality) }
}

const _: fn(Pin<&mut ffi::QNetworkInformation>, NetworkReachability) =
    ffi::QNetworkInformation::reachability_changed;
const _: fn(Pin<&mut ffi::QNetworkInformation>, NetworkTransportMedium) =
    ffi::QNetworkInformation::transport_medium_changed;
const _: fn(Pin<&mut ffi::QNetworkInformation>, bool) =
    ffi::QNetworkInformation::is_metered_changed;

fn network() -> Option<Pin<&'static mut ffi::QNetworkInformation>> {
    if !ffi::QNetworkInformation::load_backend_by_features(NetworkFeatures(FEATURE_REACHABILITY)) {
        return None;
    }
    let info = ffi::QNetworkInformation::instance();
    // SAFETY: Qt's own instance, alive as long as the application and used on its thread; or null.
    let info = unsafe { info.as_mut() }?;
    // SAFETY: as above; Qt never moves it.
    Some(unsafe { Pin::new_unchecked(info) })
}

pub fn network_down() -> bool {
    const REACHABILITY_DISCONNECTED: i32 = 1;
    let info = ffi::QNetworkInformation::instance();
    // SAFETY: Qt's own instance, which lives as long as the application; null without a backend.
    unsafe { info.as_ref() }.is_some_and(|i| i.reachability().0 == REACHABILITY_DISCONNECTED)
}

pub fn watch_network(changed: fn()) {
    let Some(mut info) = network() else {
        return;
    };
    info.as_mut()
        .on_reachability_changed(move |_, _| changed())
        .release();
    info.on_transport_medium_changed(move |_, _| changed())
        .release();
}

pub fn watch_metered(
    mut changed: impl FnMut(bool) + Send + 'static,
) -> Option<(bool, cxx_qt::QMetaObjectConnectionGuard)> {
    let info = network()?;
    let metered_and_known_to_be = info.is_metered();
    Some((
        metered_and_known_to_be,
        info.on_is_metered_changed(move |_, on| changed(on)),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn other_windows_are_saved_beside_the_main_one() {
        assert_eq!(numbered_beside("/a/file.png", 1), "/a/file-1.png");
        assert_eq!(numbered_beside("file", 2), "file-2");
    }
}
