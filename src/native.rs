//! The C++ side: the application's start-up (cpp/app.cpp). It stays C++
//! because cxx-qt-lib has no `QApplication`, which the desktop style and the
//! tray menu need.

// cxx-qt's bridge needs `unsafe extern "C++"` and generates unsafe FFI glue,
// and it takes no attribute on the bridge module, so the crate's
// `unsafe_code = "deny"` is lifted for this file only.
#![allow(unsafe_code, clippy::multiple_unsafe_ops_per_block)]

#[cxx_qt::bridge]
pub mod ffi {
    unsafe extern "C++" {
        include!("cxx-qt-lib/qqmlapplicationengine.h");
        type QQmlApplicationEngine = cxx_qt_lib::QQmlApplicationEngine;
    }

    #[namespace = "perch"]
    unsafe extern "C++" {
        include!("perch/cpp/app.h");
        fn run_app() -> i32;

        /// Call `changed` whenever the network's reachability or medium
        /// changes (Qt's `QNetworkInformation`), where Qt can tell.
        fn watch_network(changed: fn());
    }
}

pub use ffi::{run_app, watch_network};
