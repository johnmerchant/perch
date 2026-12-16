import QtQuick
import QtQuick.Controls as Controls
import org.kde.kirigami as Kirigami
import org.perch

// Every camera at a glance.
Kirigami.ScrollablePage {
    id: page
    title: qsTr("Live")

    actions: [
        Kirigami.Action {
            icon.name: App.settings.gridVideo ? "view-preview" : "media-playback-start"
            text: App.settings.gridVideo ? qsTr("Snapshots") : qsTr("Live Video")
            tooltip: App.settings.gridVideo ? qsTr("Show snapshots, refreshed every few seconds")
                                            : qsTr("Play every camera's live video")
            onTriggered: App.settings.gridVideo = !App.settings.gridVideo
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
            required property string modelData
            required property int index
            width: grid.cellWidth
            height: grid.cellHeight
            CameraTile {
                anchors { fill: parent; margins: Kirigami.Units.smallSpacing }
                camera: modelData
                focus: grid.currentIndex === index
                onOpenRequested: applicationWindow().openCamera(modelData)
                onHistoryRequested: applicationWindow().openHistory(modelData, 0)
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
