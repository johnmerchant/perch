#pragma once

#include <QtQml/QQmlApplicationEngine>

#include "rust/cxx.h"

namespace perch {

// Send `Authorization: Bearer <token>` on QML's requests (images) to `origin`
// alone, so the token never goes to another host. An empty token stops it.
void set_qml_auth(rust::Str origin, rust::Str token);

// Must run before the engine loads anything.
void install_auth_factory(QQmlApplicationEngine& engine);

} // namespace perch
