#include "perch/cpp/app.h"

#include <QtCore/QTimer>
#include <QtCore/QUrl>
#include <QtQuick/QQuickWindow>
#include <QtGui/QIcon>
#include <QtNetwork/QNetworkInformation>
#include <QtQml/QQmlApplicationEngine>
#include <QtQuickControls2/QQuickStyle>
#include <QtWidgets/QApplication>

namespace perch {

void watch_network(rust::Fn<void()> changed)
{
    if (!QNetworkInformation::loadBackendByFeatures(QNetworkInformation::Feature::Reachability))
        return;
    auto* info = QNetworkInformation::instance();
    if (!info)
        return;
    QObject::connect(info, &QNetworkInformation::reachabilityChanged, info,
                     [changed](QNetworkInformation::Reachability) { changed(); });
    QObject::connect(info, &QNetworkInformation::transportMediumChanged, info,
                     [changed](QNetworkInformation::TransportMedium) { changed(); });
}

std::int32_t run_app()
{
    static int argc = 1;
    static char arg0[] = "perch";
    static char* argv[] = { arg0, nullptr };

    // A QApplication, not a QGuiApplication: KDE's Qt Quick Controls style
    // (org.kde.desktop) draws with the widget style, as Plasma apps do.
    QApplication app(argc, argv);
    QApplication::setApplicationName(QStringLiteral("perch"));
    QApplication::setApplicationDisplayName(QStringLiteral("Perch"));
    QApplication::setOrganizationName(QStringLiteral("perch"));
    QApplication::setDesktopFileName(QStringLiteral("dev.johnmerchant.Perch"));
    // The installed icon, or the copy built into Perch when it runs from a
    // build tree and the icon theme has none.
    QApplication::setWindowIcon(QIcon::fromTheme(
        QStringLiteral("dev.johnmerchant.Perch"),
        QIcon(QStringLiteral(":/qt/qml/dev/johnmerchant/perch/data/icons/hicolor/scalable/apps/"
                             "dev.johnmerchant.Perch.svg"))));
    // The window closes to the system tray; Quit is in the tray menu.
    // Perch keeps running in the tray with no window, and on Plasma with no
    // tray icon of its own either (the applet asks it instead): it quits
    // only when asked, never because nothing is shown.
    QApplication::setQuitOnLastWindowClosed(false);
    QCoreApplication::setQuitLockEnabled(false);

    if (qEnvironmentVariableIsEmpty("QT_QUICK_CONTROLS_STYLE"))
        QQuickStyle::setStyle(QStringLiteral("org.kde.desktop"));

    QQmlApplicationEngine engine;
    engine.load(QUrl(QStringLiteral("qrc:/qt/qml/dev/johnmerchant/perch/qml/Main.qml")));
    if (engine.rootObjects().isEmpty())
        return 1;

    // Test hook: PERCH_SCREENSHOT=file.png saves the window after
    // PERCH_SCREENSHOT_DELAY milliseconds (default 3000), then quits. Every
    // other visible window, such as the tray popup, goes beside it as
    // file-1.png, file-2.png and so on.
    const QString shot = qEnvironmentVariable("PERCH_SCREENSHOT");
    if (!shot.isEmpty()) {
        bool ok = false;
        int delay = qEnvironmentVariableIntValue("PERCH_SCREENSHOT_DELAY", &ok);
        QTimer::singleShot(ok ? delay : 3000, &app, [&engine, shot] {
            auto* main = qobject_cast<QQuickWindow*>(engine.rootObjects().constFirst());
            if (main)
                main->grabWindow().save(shot);
            int n = 0;
            for (QWindow* w : QGuiApplication::topLevelWindows()) {
                auto* quick = qobject_cast<QQuickWindow*>(w);
                if (quick && quick != main && quick->isVisible()) {
                    QString name = shot;
                    name.insert(name.lastIndexOf(QLatin1Char('.')), QStringLiteral("-%1").arg(++n));
                    quick->grabWindow().save(name);
                }
            }
            QApplication::quit();
        });
    }
    return QApplication::exec();
}

} // namespace perch
