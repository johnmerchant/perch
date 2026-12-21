#pragma once

// The one piece of start-up that cxx can't express: QIcon::fromTheme returns
// a QIcon by value, and cxx takes C++ values only of types it may move
// bitwise (QIcon is not, and cxx-qt-lib has no binding for it). Everything
// else is bound to Qt directly in src/native.rs.

#include <memory>

#include <QtGui/QIcon>

namespace perch {

// The icon theme's `name`, or the icon in the file `fallback`.
inline std::unique_ptr<QIcon>
themeIcon(const QString& name, const QString& fallback)
{
  return std::make_unique<QIcon>(QIcon::fromTheme(name, QIcon(fallback)));
}

} // namespace perch
