pragma ComponentBehavior: Bound

import QtQuick
import QtQuick.Controls as Controls
import org.kde.kirigami as Kirigami
import dev.johnmerchant.perch

// Every camera at a glance, or one of Frigate's camera groups. Drag a tile
// to move it; the order is kept for each group. Where each tile goes is
// worked out by App.live.
Kirigami.ScrollablePage {
    id: page
    title: qsTr("Live")
    readonly property string windowTitle: App.live.group !== "" ? qsTr("Live · %1").arg(App.live.group) : title

    // A choice of how many columns.
    component ColumnsChoice: Kirigami.Action {
        property int count
        text: count === 0 ? qsTr("Automatic") : qsTr("%n Column(s)", "", count)
        checkable: true
        checked: App.settings.liveColumns === count
        onTriggered: App.settings.liveColumns = count
    }

    actions: [
        // A setting, kept between runs (also in View and in Settings).
        // Its icon and words say what the grid shows now.
        Kirigami.Action {
            icon.name: App.gridVideo ? "camera-video" : App.videoHeld !== "" ? "battery-profile-powersave" : "camera-photo"
            text: App.gridVideo ? qsTr("Live Video") : App.videoHeld !== "" ? qsTr("Snapshots · %1").arg(App.videoHeld) : qsTr("Snapshots")
            tooltip: App.videoHeld !== ""
                ? qsTr("Showing snapshots, refreshed every %1 seconds, to save power or data. Click to play live video for now.").arg(App.snapshotInterval)
                : App.gridVideo
                ? qsTr("Showing every camera's live video. Click to show snapshots, refreshed every %1 seconds, instead.").arg(App.snapshotInterval)
                : qsTr("Showing snapshots, refreshed every %1 seconds. Click to play every camera's live video.").arg(App.snapshotInterval)
            checkable: true
            checked: App.gridVideo
            onToggled: App.settings.gridVideo = App.saver.switched(App.settings.gridVideo, checked)
        },
        Kirigami.Action {
            icon.name: "view-grid"
            text: qsTr("Columns")
            ColumnsChoice { count: 0 }
            ColumnsChoice { count: 1 }
            ColumnsChoice { count: 2 }
            ColumnsChoice { count: 3 }
            ColumnsChoice { count: 4 }
        },
        Kirigami.Action {
            icon.name: "view-sort-ascending"
            text: qsTr("Frigate's Order")
            tooltip: qsTr("Put this group's cameras back in the order Frigate has them")
            displayHint: Kirigami.DisplayHint.AlwaysHide
            onTriggered: App.live.resetOrder()
        }
    ]

    // Frigate's camera groups, when it has any.
    header: Controls.ToolBar {
        visible: App.liveGroups.length > 0
        Controls.TabBar {
            id: groups
            anchors.left: parent.left
            currentIndex: App.liveGroups.indexOf(App.live.group) + 1
            Controls.TabButton {
                text: qsTr("All Cameras")
                width: implicitWidth
                onClicked: App.settings.liveGroup = ""
            }
            Repeater {
                model: App.liveGroups
                Controls.TabButton {
                    required property string modelData
                    text: App.live.groupTitle(modelData)
                    width: implicitWidth
                    onClicked: App.settings.liveGroup = modelData
                }
            }
        }
    }

    Item {
        id: wall
        // What shows without scrolling, and a good size for a picture.
        readonly property real room: page.flickable.height - page.topPadding - page.bottomPadding
        readonly property real margin: Kirigami.Units.smallSpacing
        readonly property real minWidth: Kirigami.Units.gridUnit * 22
        // Tiles glide when rearranged, but follow the window's size at once.
        property bool arranging: false
        Timer { id: settled; interval: Kirigami.Units.longDuration * 2; onTriggered: wall.arranging = false }
        implicitHeight: App.live.wallHeight(App.live.columns, width, room, margin, minWidth, App.live.revision)

        component Glide: Behavior {
            NumberAnimation { duration: Kirigami.Units.longDuration; easing.type: Easing.OutCubic }
        }

        Repeater {
            model: App.liveCameras
            delegate: Item {
                id: cell
                required property string modelData
                readonly property rect place: App.live.placement(modelData, App.live.columns, wall.width, wall.room, wall.margin, wall.minWidth, App.live.revision)
                x: place.x + (drag.active ? drag.activeTranslation.x : 0)
                y: place.y + (drag.active ? drag.activeTranslation.y : 0)
                width: place.width
                height: place.height
                z: drag.active ? 1 : 0
                Glide on x { enabled: wall.arranging && !drag.active }
                Glide on y { enabled: wall.arranging && !drag.active }
                Glide on width { enabled: wall.arranging }
                Glide on height { enabled: wall.arranging }

                CameraTile {
                    anchors { fill: parent; margins: wall.margin }
                    camera: cell.modelData
                    opacity: drag.active ? 0.8 : 1
                    onOpenRequested: App.window.openCamera(cell.modelData)
                    onHistoryRequested: App.window.openHistory(cell.modelData, 0)
                }
                // Drag to rearrange: the others make room as it moves.
                DragHandler {
                    id: drag
                    target: null
                    cursorShape: active ? Qt.ClosedHandCursor : Qt.ArrowCursor
                    onActiveChanged: {
                        if (drag.active) {
                            settled.stop()
                            wall.arranging = true
                            App.live.beginDrag(cell.modelData)
                        } else {
                            App.live.endDrag()
                            settled.restart()
                        }
                    }
                    onActiveTranslationChanged: if (drag.active) App.live.dragTo(drag.activeTranslation.x, drag.activeTranslation.y, App.live.columns, wall.width, wall.room, wall.margin, wall.minWidth)
                }
            }
        }
    }

    Kirigami.PlaceholderMessage {
        anchors.centerIn: parent
        width: parent.width - Kirigami.Units.gridUnit * 4
        visible: App.liveCameras.length === 0
        icon.name: "camera-web"
        text: qsTr("No cameras")
        explanation: App.live.group === "" ? qsTr("Frigate has no cameras on its dashboard.") : qsTr("This group has no cameras.")
    }
}
