// A wallpaper as Plasma or its lock screen (`host`) loads it, without a
// configuration: the defaults.
import QtQuick

Item {
    id: root
    property string file
    property string host

    Component.onCompleted: {
        Qt.application.name = host
        const wallpaper = Qt.createComponent("file://" + file)
        if (wallpaper.status === Component.Ready)
            wallpaper.createObject(root, { width: Qt.binding(() => root.width), height: Qt.binding(() => root.height) })
        else
            console.error(wallpaper.errorString())
    }
}
