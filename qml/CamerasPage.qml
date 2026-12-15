import QtQuick
import QtQuick.Controls as Controls
import org.kde.kirigami as Kirigami

Kirigami.ScrollablePage {
    id: page
    required property var client
    title: "Cameras"

    // Bumped on a timer so every tile re-fetches its latest snapshot.
    property int tick: 0
    Timer {
        interval: 5000
        running: page.visible
        repeat: true
        onTriggered: page.tick++
    }

    actions: [
        Kirigami.Action {
            icon.name: "view-refresh"
            text: "Refresh"
            onTriggered: page.client.connectToServer()
        }
    ]

    GridView {
        id: grid
        cellWidth: Math.max(Kirigami.Units.gridUnit * 16, width / Math.max(1, Math.floor(width / (Kirigami.Units.gridUnit * 16))))
        cellHeight: cellWidth * 9 / 16 + Kirigami.Units.gridUnit * 2
        model: page.client.cameras

        delegate: Item {
            required property string modelData
            width: grid.cellWidth
            height: grid.cellHeight

            Kirigami.Card {
                anchors.fill: parent
                anchors.margins: Kirigami.Units.smallSpacing
                showClickFeedback: true
                onClicked: applicationWindow().pageStack.push(Qt.resolvedUrl("CameraPage.qml"),
                                                              { client: page.client, camera: modelData })

                banner.title: modelData
                contentItem: Image {
                    fillMode: Image.PreserveAspectCrop
                    asynchronous: true
                    cache: false
                    source: page.client.snapshotUrl(modelData, 360) + "&t=" + page.tick
                }
            }
        }
    }

    Kirigami.PlaceholderMessage {
        anchors.centerIn: parent
        visible: grid.count === 0
        text: "No cameras"
    }
}
