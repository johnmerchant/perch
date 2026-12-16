import QtQuick
import QtQuick.Controls as Controls
import QtQuick.Layouts
import QtMultimedia
import org.kde.kirigami as Kirigami

Kirigami.Page {
    id: page
    required property var client
    required property string camera
    title: camera

    property int tick: 0
    property var events: []
    property string playingClip: ""

    Timer {
        interval: 1000
        running: page.visible && page.playingClip === ""
        repeat: true
        onTriggered: page.tick++
    }

    // The clip this page asked for; the client downloads it first, since
    // the media player cannot send Frigate's login token.
    property string wantedClip: ""

    Connections {
        target: page.client
        function onEventsJsonChanged() { page.events = JSON.parse(page.client.eventsJson || "[]") }
        function onClipFileChanged() {
            if (page.wantedClip !== "" && page.client.clipFile.toString().indexOf(page.wantedClip) !== -1) {
                page.playingClip = page.client.clipFile
                player.play()
            }
        }
    }
    Component.onCompleted: client.refreshEvents(camera)

    actions: [
        Kirigami.Action {
            icon.name: "media-playback-start"
            text: "Live"
            visible: page.playingClip !== ""
            onTriggered: { player.stop(); page.playingClip = "" }
        },
        Kirigami.Action {
            icon.name: "view-refresh"
            text: "Refresh events"
            onTriggered: page.client.refreshEvents(page.camera)
        }
    ]

    RowLayout {
        anchors.fill: parent
        spacing: Kirigami.Units.largeSpacing

        Item {
            Layout.fillWidth: true
            Layout.fillHeight: true

            Image {
                anchors.fill: parent
                visible: page.playingClip === ""
                fillMode: Image.PreserveAspectFit
                cache: false
                source: page.client.snapshotUrl(page.camera, 720) + "&t=" + page.tick
            }

            MediaPlayer {
                id: player
                source: page.playingClip
                videoOutput: video
            }
            VideoOutput {
                id: video
                anchors.fill: parent
                visible: page.playingClip !== ""
            }
            Controls.BusyIndicator {
                anchors.centerIn: parent
                running: page.client.clipBusy
            }
        }

        ListView {
            Layout.preferredWidth: Kirigami.Units.gridUnit * 16
            Layout.fillHeight: true
            clip: true
            model: page.events
            header: Kirigami.Heading { level: 3; text: "Events"; padding: Kirigami.Units.smallSpacing }

            delegate: Controls.ItemDelegate {
                required property var modelData
                width: ListView.view.width
                enabled: modelData.has_clip
                onClicked: {
                    page.wantedClip = modelData.id
                    page.client.fetchClip(modelData.id)
                }
                contentItem: RowLayout {
                    Image {
                        Layout.preferredWidth: Kirigami.Units.gridUnit * 4
                        Layout.preferredHeight: Kirigami.Units.gridUnit * 3
                        fillMode: Image.PreserveAspectCrop
                        asynchronous: true
                        source: page.client.eventThumbnailUrl(modelData.id)
                    }
                    ColumnLayout {
                        Controls.Label { text: modelData.label; font.bold: true }
                        Controls.Label {
                            text: new Date(modelData.start_time * 1000).toLocaleString(Qt.locale(), Locale.ShortFormat)
                            opacity: 0.7
                        }
                    }
                }
            }
        }
    }
}
