//! Lets QML's own requests (camera snapshots, thumbnails) carry the login token.

#[cxx_qt::bridge]
pub mod ffi {
    unsafe extern "C++" {
        include!("cxx-qt-lib/qqmlapplicationengine.h");
        type QQmlApplicationEngine = cxx_qt_lib::QQmlApplicationEngine;
    }

    #[namespace = "perch"]
    unsafe extern "C++" {
        include!("perch/cpp/auth_nam.h");
        fn set_qml_auth(origin: &str, token: &str);
        fn install_auth_factory(engine: Pin<&mut QQmlApplicationEngine>);
    }
}

pub use ffi::{install_auth_factory, set_qml_auth};
