pragma ComponentBehavior: Bound

import QtQuick
import org.kde.kirigami as Kirigami
import dev.johnmerchant.perch

// Every camera at a glance.
Kirigami.ScrollablePage {
    id: page
    title: qsTr("Live")

    actions: [
        // A setting, kept between runs (also in View and in Settings).
        Kirigami.Action {
            icon.name: "media-playback-start"
            text: qsTr("Live Video")
            tooltip: qsTr("Play every camera's live video, instead of snapshots refreshed every few seconds")
            checkable: true
            checked: App.settings.gridVideo
            onToggled: App.settings.gridVideo = checked
        }
    ]

    GridView {
        id: grid
        readonly property int columns: Math.max(1, Math.floor(width / (Kirigami.Units.gridUnit * 22)))
        cellWidth: Math.floor(width / columns)
        cellHeight: Math.floor(cellWidth * 9 / 16)
        model: App.cameras
        keyNavigationEnabled: true
        currentIndex: -1

        delegate: Item {
            id: cell
            required property string modelData
            required property int index
            width: grid.cellWidth
            height: grid.cellHeight
            CameraTile {
                anchors { fill: parent; margins: Kirigami.Units.smallSpacing }
                camera: cell.modelData
                focus: grid.currentIndex === cell.index
                onOpenRequested: App.window.openCamera(cell.modelData)
                onHistoryRequested: App.window.openHistory(cell.modelData, 0)
            }
        }
    }

    Kirigami.PlaceholderMessage {
        anchors.centerIn: parent
        width: parent.width - Kirigami.Units.gridUnit * 4
        visible: grid.count === 0
        icon.name: "camera-web"
        text: qsTr("No cameras")
        explanation: qsTr("Frigate has no cameras on its dashboard.")
    }
}
