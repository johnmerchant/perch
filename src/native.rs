//! The C++ side: the application's start-up (cpp/app.cpp). It stays C++
//! because cxx-qt-lib has no QApplication, which the desktop style and the
//! tray menu need.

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
    }
}

pub use ffi::run_app;
