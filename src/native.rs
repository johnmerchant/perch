//! The application's start-up, bound straight to Qt's own API: the
//! `QApplication`, the QML engine, the network watch and the screenshot test
//! hook. What cxx can't call itself comes from cxx-qt-lib's generic helpers
//! (`rust::cxxqtlib1::new_ptr` and `drop`, which C++ instantiates for the
//! types named here) and cxx-qt-lib-extras' `QApplication` constructor. Only
//! the theme icon needs a line of C++ (`src/theme_icon.h`, which says why).

// cxx-qt's bridge needs `unsafe extern "C++"` and generates unsafe FFI glue,
// and it takes no attribute on the bridge module; start-up also reaches Qt's
// objects through the pointers Qt hands out (each block says why it holds).
// So the crate's `unsafe_code = "deny"` is lifted for this file only.
#![allow(unsafe_code, clippy::multiple_unsafe_ops_per_block)]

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
        /// Only for its static functions.
        #[cxx_name = "QGuiApplication"]
        type GuiApplication;
        /// Only for its static functions.
        #[cxx_name = "QCoreApplication"]
        type CoreApplication;
        /// cxx-qt-lib's `QImage`, for the method it doesn't bind.
        #[cxx_name = "QImage"]
        type ImageRef;
        include!(<QtQml/QQmlApplicationEngine>);
        /// cxx-qt-lib's `QQmlApplicationEngine`, likewise.
        #[cxx_name = "QQmlApplicationEngine"]
        type EngineRef;
    }

    // Types nested in the class: the namespace path names them.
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

        /// `QObject::destroyed`.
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
        #[Self = "GuiApplication"]
        #[cxx_name = "setWindowIcon"]
        fn set_window_icon(icon: &QIcon);

        #[Self = "GuiApplication"]
        #[cxx_name = "setQuitOnLastWindowClosed"]
        fn set_quit_on_last_window_closed(quit: bool);

        #[Self = "GuiApplication"]
        #[cxx_name = "topLevelWindows"]
        fn top_level_windows() -> QWindowList;

        #[Self = "CoreApplication"]
        #[cxx_name = "setQuitLockEnabled"]
        fn set_quit_lock_enabled(enabled: bool);

        #[Self = "CoreApplication"]
        fn quit();

        /// `member` is a `SLOT()` string: "1" and the slot's signature.
        #[Self = "QTimer"]
        #[cxx_name = "singleShot"]
        unsafe fn single_shot(msec: i32, receiver: *const QObject, member: *const c_char);

        #[cxx_name = "rootObjects"]
        fn root_objects(self: &EngineRef) -> QList_QObjectMutPtr;

        #[cxx_name = "isEmpty"]
        fn is_empty(self: &QWindowList) -> bool;

        #[cxx_name = "takeFirst"]
        fn take_first(self: &mut QWindowList) -> *mut QWindow;

        #[cxx_name = "isVisible"]
        fn is_visible(self: &QWindow) -> bool;

        /// Whether the window is on screen: on Wayland, false while the
        /// compositor suspends it (minimized, or on another desktop).
        #[cxx_name = "isExposed"]
        fn is_exposed(self: &QWindow) -> bool;

        #[cxx_name = "grabWindow"]
        fn grab_window(self: Pin<&mut QQuickWindow>) -> QImage;

        #[cxx_name = "setPersistentGraphics"]
        fn set_persistent_graphics(self: Pin<&mut QQuickWindow>, persistent: bool);

        #[cxx_name = "setPersistentSceneGraph"]
        fn set_persistent_scene_graph(self: Pin<&mut QQuickWindow>, persistent: bool);

        /// `format` is a C string, or null for the file name's suffix.
        unsafe fn save(
            self: &ImageRef,
            file_name: &QString,
            format: *const c_char,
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

    // cxx-qt-lib's generic helpers, instantiated for the types above.
    #[namespace = "rust::cxxqtlib1"]
    unsafe extern "C++" {
        /// The `QApplication` constructor, keeping `args` alive as long.
        #[cxx_name = "qapplicationNew"]
        fn new_application(args: &QVector_QByteArray) -> UniquePtr<QApplication>;

        /// A `QTimer` with no parent, which its owner must delete.
        #[cxx_name = "new_ptr"]
        fn new_timer() -> *mut QTimer;

        #[cxx_name = "drop"]
        fn drop_window_list(list: &mut QWindowList);
    }

    #[namespace = "perch"]
    unsafe extern "C++" {
        include!("perch/src/theme_icon.h");
        #[cxx_name = "themeIcon"]
        fn theme_icon(name: &QString, fallback: &QString) -> UniquePtr<QIcon>;
    }
}

/// `QNetworkInformation::Features`: a `QFlags` of an `int` enum.
#[repr(transparent)]
#[derive(Clone, Copy)]
pub struct NetworkFeatures(i32);

// SAFETY: QFlags<Feature> holds one int, trivially copied and destroyed.
unsafe impl ExternType for NetworkFeatures {
    type Id = type_id!("QNetworkInformation::Features");
    type Kind = cxx::kind::Trivial;
}

/// `QNetworkInformation::Feature::Reachability`.
const FEATURE_REACHABILITY: i32 = 0x1;

/// `QNetworkInformation::Reachability`, an `enum class` of `int`.
#[repr(transparent)]
#[derive(Clone, Copy)]
pub struct NetworkReachability(i32);

// SAFETY: an enum class of int.
unsafe impl ExternType for NetworkReachability {
    type Id = type_id!("QNetworkInformation::Reachability");
    type Kind = cxx::kind::Trivial;
}

/// `QNetworkInformation::TransportMedium`, an `enum class` of `int`.
#[repr(transparent)]
#[derive(Clone, Copy)]
pub struct NetworkTransportMedium(i32);

// SAFETY: an enum class of int.
unsafe impl ExternType for NetworkTransportMedium {
    type Id = type_id!("QNetworkInformation::TransportMedium");
    type Kind = cxx::kind::Trivial;
}

/// `QWindowList`, Qt's `QList<QWindow *>`: three words, as every `QList`.
#[repr(C)]
pub struct QWindowList {
    _space: MaybeUninit<[usize; 3]>,
}

// SAFETY: cxx-qt-lib declares every QList relocatable (cxx-qt-lib/qlist.h),
// and Drop below runs the C++ destructor.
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
const APP_ID: &str = "dev.johnmerchant.Perch";
const BUILT_IN_ICON: &str =
    ":/qt/qml/dev/johnmerchant/perch/data/icons/hicolor/scalable/apps/dev.johnmerchant.Perch.svg";

/// Create the application, load the QML and run the event loop; returns the
/// exit code.
pub fn run_app() -> i32 {
    // Qt sees only the program's name: Perch's own arguments are not its.
    let mut args = QVector::<QByteArray>::default();
    args.append(QByteArray::from("perch"));

    // A QApplication, not a QGuiApplication: KDE's Qt Quick Controls style
    // (org.kde.desktop) draws with the widget style, as Plasma apps do.
    // Declared before the engine, so it is dropped after it.
    let mut app = ffi::new_application(&args);
    let Some(mut app_ref) = app.as_mut() else {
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
    // The installed icon, or the copy built into Perch when it runs from a
    // build tree and the icon theme has none.
    let icon = ffi::theme_icon(&QString::from(APP_ID), &QString::from(BUILT_IN_ICON));
    if let Some(icon) = icon.as_ref() {
        ffi::GuiApplication::set_window_icon(icon);
    }
    // The window closes to the system tray; Quit is in the tray menu.
    // Perch keeps running in the tray with no window, and on Plasma with no
    // tray icon of its own either (the applet asks it instead): it quits
    // only when asked, never because nothing is shown.
    ffi::GuiApplication::set_quit_on_last_window_closed(false);
    ffi::CoreApplication::set_quit_lock_enabled(false);

    if std::env::var_os("QT_QUICK_CONTROLS_STYLE").is_none_or(|s| s.is_empty()) {
        QQuickStyle::set_style(&QString::from("org.kde.desktop"));
    }

    let mut engine = QQmlApplicationEngine::new();
    let Some(mut engine_ref) = engine.as_mut() else {
        return 1;
    };
    engine_ref.as_mut().load(&QUrl::from(MAIN_QML));
    // SAFETY: EngineRef is the same C++ class under another Rust name.
    let roots =
        unsafe { &*std::ptr::from_ref(&*engine_ref).cast::<ffi::EngineRef>() }.root_objects();
    let Some(main) = roots.iter().next().copied() else {
        return 1;
    };

    release_graphics_when_hidden(main.as_mut_ptr());
    screenshot_hook(main.as_mut_ptr());
    app_ref.exec()
}

/// In the tray the main window is hidden, not closed, and Qt would keep its
/// graphics context, textures and shaders: let them go, to be made again
/// when it is shown.
fn release_graphics_when_hidden(main: *mut cxx_qt::QObject) {
    // SAFETY: the engine's first root object, just made, which Qt never
    // moves.
    let main = unsafe { Pin::new_unchecked(&mut *main) };
    if let Some(mut window) = main
        .downcast_pin::<ffi::QWindow>()
        .and_then(Downcast::downcast_pin::<ffi::QQuickWindow>)
    {
        window.as_mut().set_persistent_scene_graph(false);
        window.set_persistent_graphics(false);
    }
}

/// Test hook: `PERCH_SCREENSHOT=file.png` saves the window after
/// `PERCH_SCREENSHOT_DELAY` milliseconds (default 3000), then quits. Every
/// other visible window, such as the tray popup, goes beside it as
/// file-1.png, file-2.png and so on.
fn screenshot_hook(main: *mut cxx_qt::QObject) {
    let Some(shot) = std::env::var("PERCH_SCREENSHOT")
        .ok()
        .filter(|s| !s.is_empty())
    else {
        return;
    };
    let delay = std::env::var("PERCH_SCREENSHOT_DELAY")
        .ok()
        .and_then(|d| d.trim().parse().ok())
        .unwrap_or(3000);
    // Qt has no timer that calls a Rust closure, so a timer object is
    // deleted when the time is up and its `destroyed` signal takes the shot.
    // The QObject is Qt's to delete (deleteLater), so it isn't Rust's to own.
    let timer = ffi::new_timer();
    // Its address, not the pointer, crosses into the Send closure; the
    // closure runs on this thread, in the event loop, while `main` lives.
    let main = main as usize;
    // SAFETY: `new_ptr` returns a new object, never null, which nothing else
    // refers to yet.
    let mut pinned = unsafe { Pin::new_unchecked(&mut *timer) };
    pinned
        .as_mut()
        .on_destroyed(move |_, _| take_shots(main as *mut _, &shot))
        .release();
    let receiver = std::ptr::from_ref(Upcast::<cxx_qt::QObject>::upcast(&*pinned));
    // SAFETY: `timer` is alive until the slot named deletes it, and the slot
    // name is a C string.
    unsafe { ffi::QTimer::single_shot(delay, receiver, c"1deleteLater()".as_ptr()) };
}

/// The main window as `shot`, then every other visible Qt Quick window as
/// `shot` with -1, -2 and so on before its extension; then quit.
fn take_shots(main: *mut cxx_qt::QObject, shot: &str) {
    // SAFETY: the engine's first root object, alive while the event loop
    // that runs this closure runs.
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
    let mut windows = ffi::GuiApplication::top_level_windows();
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
        let name = match shot.rfind('.') {
            Some(dot) => format!("{}-{n}{}", &shot[..dot], &shot[dot..]),
            None => format!("{shot}-{n}"),
        };
        save(quick, &name);
    }
    ffi::CoreApplication::quit();
}

fn save(window: Pin<&mut ffi::QQuickWindow>, file: &str) {
    save_image(&window.grab_window(), file, -1);
}

/// Save a picture, in the format its file name says. `quality` is 0 to 100,
/// or -1 for the format's own default.
pub fn save_image(image: &cxx_qt_lib::QImage, file: &str, quality: i32) -> bool {
    // SAFETY: ImageRef is the same C++ class, QImage, under another Rust
    // name: cxx-qt-lib binds no `save`.
    let image = unsafe { &*std::ptr::from_ref(image).cast::<ffi::ImageRef>() };
    // SAFETY: a null format means "from the file name".
    unsafe { image.save(&QString::from(file), std::ptr::null(), quality) }
}

// Qt emits these; Perch only connects to them, which rustc doesn't count as
// a use of the emitters.
const _: fn(Pin<&mut ffi::QNetworkInformation>, NetworkReachability) =
    ffi::QNetworkInformation::reachability_changed;
const _: fn(Pin<&mut ffi::QNetworkInformation>, NetworkTransportMedium) =
    ffi::QNetworkInformation::transport_medium_changed;
const _: fn(Pin<&mut ffi::QNetworkInformation>, bool) =
    ffi::QNetworkInformation::is_metered_changed;

/// Qt's view of the network, if it has a backend for it here. Loaded by the
/// first who asks; Qt keeps one.
fn network() -> Option<Pin<&'static mut ffi::QNetworkInformation>> {
    if !ffi::QNetworkInformation::load_backend_by_features(NetworkFeatures(FEATURE_REACHABILITY)) {
        return None;
    }
    let info = ffi::QNetworkInformation::instance();
    // SAFETY: Qt's own instance, which lives as long as the application and
    // is only used on its thread; null when no backend loaded.
    let info = unsafe { info.as_mut() }?;
    // SAFETY: as above; Qt never moves it.
    Some(unsafe { Pin::new_unchecked(info) })
}

/// Whether this computer has no network at all, as far as Qt knows. (A home
/// network without the internet counts as one: Frigate may well be there.)
/// For the Qt thread.
pub fn network_down() -> bool {
    /// `QNetworkInformation::Reachability::Disconnected`.
    const DISCONNECTED: i32 = 1;
    let info = ffi::QNetworkInformation::instance();
    // SAFETY: Qt's own instance, which lives as long as the application;
    // null when no backend loaded.
    unsafe { info.as_ref() }.is_some_and(|i| i.reachability().0 == DISCONNECTED)
}

/// Call `changed` when the network's reachability or transport medium
/// changes, if Qt has a network information backend here.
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

/// Whether the network is metered, and a call to `changed` whenever that
/// changes until the guard is dropped. None when Qt can't tell; false from
/// a backend that doesn't know.
pub fn watch_metered(
    mut changed: impl FnMut(bool) + Send + 'static,
) -> Option<(bool, cxx_qt::QMetaObjectConnectionGuard)> {
    let info = network()?;
    let now = info.is_metered();
    Some((now, info.on_is_metered_changed(move |_, on| changed(on))))
}
