// Perch's cameras as a wallpaper, on the desktop or the lock screen.
//
// The lock screen's greeter loads this file beside its password field, does
// not check that it compiled, and dies if it did not. So it imports only
// what Plasma's own wallpapers do, and everything else is behind the
// Loader: whatever fails there leaves a plain background. Only plasmashell
// gets the desktop's part; anything else gets the lock screen's, which
// draws picture files and does nothing more.
import QtQuick
import org.kde.plasma.plasmoid

WallpaperItem {
    id: root

    Rectangle {
        anchors.fill: parent
        color: "black"
    }
    Loader {
        anchors.fill: parent
        asynchronous: true
        source: Qt.application.name === "plasmashell" ? "Desktop.qml" : "Lock.qml"
        onLoaded: if (item.hasOwnProperty("configuration")) item.configuration = Qt.binding(() => root.configuration)
    }
}
