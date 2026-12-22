// Whether a maximized or full-screen window covers this part's screen, as
// Plasma's own animated wallpapers tell. In a file of its own: loaded with
// a Loader, a Plasma without it loses this alone.
import QtQuick
import org.kde.kwindowsystem
import org.kde.plasma.wallpapers.image as PlasmaWallpaper

Item {
    id: watch
    readonly property bool covered: monitor.count > 0 && !KWindowSystem.showingDesktop

    PlasmaWallpaper.MaximizedWindowMonitor {
        id: monitor
        regionGeometry: watch.Window.window
            ? Qt.rect(watch.Window.window.x, watch.Window.window.y, watch.Window.window.width, watch.Window.window.height)
            : Qt.rect(0, 0, 0, 0)
    }
}
