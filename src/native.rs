//! The C++ side: the application's start-up (cpp/app.cpp) and the network
//! access manager that lets QML's own requests (camera snapshots,
//! thumbnails) carry the login token (cpp/auth_nam.cpp).

#[cxx_qt::bridge]
pub mod ffi {
    unsafe extern "C++" {
        include!("cxx-qt-lib/qqmlapplicationengine.h");
        type QQmlApplicationEngine = cxx_qt_lib::QQmlApplicationEngine;
    }

    #[namespace = "perch"]
    unsafe extern "C++" {
        include!("perch/cpp/auth_nam.h");
        include!("perch/cpp/app.h");
        fn set_qml_auth(origin: &str, token: &str);
        fn run_app() -> i32;
    }
}

pub use ffi::{run_app, set_qml_auth};
