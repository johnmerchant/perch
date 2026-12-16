use cxx_qt_build::{CxxQtBuilder, QmlModule};

fn main() {
    CxxQtBuilder::new_qml_module(
        QmlModule::new("org.perch")
            .qml_file("qml/Main.qml")
            .qml_file("qml/ConnectPage.qml")
            .qml_file("qml/CamerasPage.qml")
            .qml_file("qml/CameraPage.qml"),
    )
    .qt_module("Network")
    .files(["src/client_object.rs", "src/qml_auth.rs"])
    .cpp_file("cpp/auth_nam.cpp")
    .build();
}
