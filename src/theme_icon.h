#pragma once

#include <memory>

#include <QtGui/QIcon>

namespace perch {

inline std::unique_ptr<QIcon>
themeIconOnHeap(const QString& name, const QString& fallbackFile)
{
  return std::make_unique<QIcon>(QIcon::fromTheme(name, QIcon(fallbackFile)));
}

}
