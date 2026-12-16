mod client_object;
mod frigate;
mod qml_auth;

use cxx_qt_lib::{QGuiApplication, QQmlApplicationEngine, QString, QUrl};

fn main() {
    let mut app = QGuiApplication::new();
    if let Some(mut app) = app.as_mut() {
        app.as_mut().set_application_name(&QString::from("perch"));
        app.as_mut().set_organization_name(&QString::from("perch"));
    }
    let mut engine = QQmlApplicationEngine::new();
    if let Some(mut engine) = engine.as_mut() {
        qml_auth::install_auth_factory(engine.as_mut());
        engine.load(&QUrl::from("qrc:/qt/qml/org/perch/qml/Main.qml"));
    }
    if let Some(app) = app.as_mut() {
        app.exec();
    }
}
