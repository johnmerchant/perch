import QtCore
import QtQuick

Item {
    id: lock

    readonly property string folder: StandardPaths.writableLocation(StandardPaths.RuntimeLocation) + "/perch-lock/"
    property int found: 0
    property int _looks: 0
    property real _now: 0

    Timer {
        readonly property int whilePerchStarts: 2000
        readonly property int asPerchTakesThem: 10000
        readonly property int whileNoneCome: 30000
        interval: lock._looks < 5 ? whilePerchStarts : lock.found > 0 ? asPerchTakesThem : whileNoneCome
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
            readonly property bool foundOrNext: index <= lock.found
            source: lock._now > 0 && foundOrNext
                ? lock.folder + Math.floor(lock._now / 60000) + "-" + index + "#" + lock._now : ""
            onStatusChanged: {
                const onePixelMarksTheEnd = implicitWidth <= 1
                if (status === Image.Ready && !onePixelMarksTheEnd) lock.found = Math.max(lock.found, index + 1)
                else if (status === Image.Ready || status === Image.Error) lock.found = Math.min(lock.found, index)
            }
            Component.onCompleted: if (index === 0) shape.first = picture
        }
    }
}
