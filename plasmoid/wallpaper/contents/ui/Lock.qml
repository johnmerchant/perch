// The wallpaper on the lock screen: the pictures Perch writes while the
// screen is locked, if its settings allow any (src/lock.rs). This runs in
// the process that takes the password, so it draws image files and nothing
// else: no program, no connection, no video, no controls, no names. The
// files are named by the minute they are good for; without one for this
// minute the background stays plain.
import QtCore
import QtQuick

Item {
    id: lock

    readonly property string folder: StandardPaths.writableLocation(StandardPaths.RuntimeLocation) + "/perch-lock/"
    /// Pictures found so far, one after another from 0.
    property int found: 0
    property int _looks: 0
    property real _now: 0

    Timer {
        // Soon at first, as Perch starts on them when the screen locks;
        // then as often as it takes them.
        interval: lock._looks < 5 ? 2000 : lock.found > 0 ? 10000 : 30000
        running: true
        repeat: true
        triggeredOnStart: true
        onTriggered: { lock._now = Date.now(); lock._looks++ }
    }

    GridShape {
        id: shape
        count: lock.found
        width: lock.width
        height: lock.height
        aspect: first.status === Image.Ready && first.implicitHeight > 0 ? first.implicitWidth / first.implicitHeight : 16 / 9
        property Image first: Image {}
    }

    Repeater {
        id: pictures
        model: 9

        Image {
            id: picture
            required property int index

            width: lock.width / shape.columns
            height: lock.height / shape.rows
            x: (index % shape.columns) * width
            y: Math.floor(index / shape.columns) * height
            visible: index < lock.found
            fillMode: Image.PreserveAspectFit
            asynchronous: true
            cache: false
            retainWhileLoading: true
            // One past those found, to find the next or the end.
            source: lock._now > 0 && index <= lock.found
                ? lock.folder + Math.floor(lock._now / 60000) + "-" + index + "#" + lock._now : ""
            onStatusChanged: {
                // The end is marked by a picture of one pixel.
                if (status === Image.Ready && implicitWidth > 1) lock.found = Math.max(lock.found, index + 1)
                else if (status === Image.Ready || status === Image.Error) lock.found = Math.min(lock.found, index)
            }
            Component.onCompleted: if (index === 0) shape.first = picture
        }
    }
}
