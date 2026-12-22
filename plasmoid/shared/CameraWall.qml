// Cameras in a grid, each in its true shape: snapshots taken again every
// `interval` seconds, or live video. It works only while `active`. No
// Plasma import, so it can be drawn headless; and Qt Multimedia is loaded
// only for live video.
import QtQuick
import org.kde.kirigami as Kirigami

Item {
    id: wall

    /// The cameras, as `perch --tray-status cameras` has them.
    property var cameras: []
    property bool live: false
    property bool active: true
    property int interval: 10
    property bool showNames: true
    property bool clickable: false
    property real spacing: Kirigami.Units.smallSpacing

    /// A camera was clicked.
    signal opened(string camera)
    /// Pictures do not come: the app may be gone, or have new addresses.
    signal lost()

    readonly property real aspect: cameras.length > 0 && cameras[0].aspect > 0 ? cameras[0].aspect : 16 / 9
    readonly property int columns: shape.columns
    readonly property int rows: shape.rows
    GridShape { id: shape; count: wall.cameras.length; aspect: wall.aspect; width: wall.width; height: wall.height }
    // In steps, so that resizing does not ask for a new size each time.
    readonly property int pictureHeight: Math.min(1080, Math.ceil(height / rows * Screen.devicePixelRatio / 180) * 180)

    property int _tick: 0
    Timer {
        interval: Math.max(1, wall.interval) * 1000
        running: wall.active && wall.cameras.length > 0
        // Live video needs one, to show until it starts.
        repeat: !wall.live
        triggeredOnStart: true
        onTriggered: wall._tick++
    }

    Grid {
        anchors.fill: parent
        columns: wall.columns
        spacing: wall.spacing

        Repeater {
            // By number: a new answer from the app changes the cells in
            // place, and does not start their video again.
            model: wall.cameras.length

            Rectangle {
                id: cell
                required property int index
                readonly property var camera: wall.cameras[index] || ({})
                readonly property string live: camera.live && wall.cameras.length === 1 && camera.main ? camera.main : camera.live || ""

                width: (wall.width - wall.spacing * (wall.columns - 1)) / wall.columns
                height: (wall.height - wall.spacing * (wall.rows - 1)) / wall.rows
                color: "black"
                radius: wall.spacing > 0 ? Kirigami.Units.cornerRadius : 0
                clip: true

                Accessible.role: wall.clickable ? Accessible.Button : Accessible.Graphic
                Accessible.name: camera.title || ""
                Accessible.onPressAction: if (wall.clickable) wall.opened(camera.name)

                Image {
                    id: picture
                    anchors.fill: parent
                    fillMode: Image.PreserveAspectFit
                    asynchronous: true
                    cache: false
                    retainWhileLoading: true
                    onStatusChanged: if (status === Image.Error) wall.lost()
                    property int tick: wall._tick
                    // Set, not bound: resizing alone takes no new picture.
                    onTickChanged: take()
                    Component.onCompleted: if (tick > 0) take()
                    function take() {
                        if (cell.camera.picture)
                            source = cell.camera.picture + "?height=" + wall.pictureHeight + "&t=" + tick
                    }
                }

                Loader {
                    anchors.fill: parent
                    active: wall.live && wall.active && cell.live !== ""
                    source: "VideoPreview.qml"
                    onLoaded: {
                        // Its snapshot shows through until the video starts.
                        item.color = "transparent"
                        item.live = true
                        item.badge = false
                        item.aspect = Qt.binding(() => cell.camera.aspect || 0)
                        item.source = Qt.binding(() => cell.live)
                        item.failed.connect(wall.lost)
                    }
                }

                Rectangle {
                    visible: name.visible
                    anchors { left: parent.left; right: parent.right; bottom: parent.bottom }
                    height: name.implicitHeight + Kirigami.Units.smallSpacing * 2
                    gradient: Gradient {
                        GradientStop { position: 0; color: "transparent" }
                        GradientStop { position: 1; color: Qt.rgba(0, 0, 0, 0.6) }
                    }
                }
                Text {
                    id: name
                    // Not over a picture a panel's height.
                    visible: wall.showNames && cell.height > Kirigami.Units.gridUnit * 4
                    anchors { left: parent.left; right: parent.right; bottom: parent.bottom; margins: Kirigami.Units.smallSpacing }
                    text: cell.camera.title || ""
                    textFormat: Text.PlainText
                    elide: Text.ElideRight
                    color: "white"
                    font: Kirigami.Theme.smallFont
                }

                MouseArea {
                    anchors.fill: parent
                    enabled: wall.clickable
                    cursorShape: Qt.PointingHandCursor
                    onClicked: wall.opened(cell.camera.name)
                }
            }
        }
    }
}
