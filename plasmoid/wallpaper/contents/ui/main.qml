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
