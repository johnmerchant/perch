pragma ComponentBehavior: Bound

import QtQuick
import QtQuick.Controls as Controls
import QtQuick.Layouts
import org.kde.kirigami as Kirigami
import org.kde.kirigamiaddons.formcard as FormCard
import dev.johnmerchant.perch

// What a camera's live video is, in a line that opens to the details.
FormCard.FormCard {
    id: card
    required property CameraView video
    readonly property string camera: video.camera
    readonly property bool open: App.settings.streamDetails
    readonly property bool _live: video.playing && video.hasVideo && info.stream !== ""
    readonly property string _size: info.height > 0 ? qsTr("%1×%2").arg(info.width).arg(info.height) : ""
    readonly property string _rate: info.frameRate > 0 ? qsTr("%1 fps").arg(info.frameRate) : ""
    readonly property real _detecting: App.client.cameraRate(App.client.stats, camera, "process_fps")
    readonly property real _detections: App.client.cameraRate(App.client.stats, camera, "detection_fps")
    readonly property real _skipped: App.client.cameraRate(App.client.stats, camera, "skipped_fps")
    readonly property real _reconnects: App.client.cameraRate(App.client.stats, camera, "reconnects_last_hour")
    readonly property real _stalls: App.client.cameraRate(App.client.stats, camera, "stalls_last_hour")
    readonly property bool _online: App.live.status(camera, App.live.revision) === 1

    CameraConnection {
        id: connection
        camera: card.camera
    }

    StreamInfo {
        id: info
        source: card.video.player.source
        onSourceChanged: info.refresh()
    }
    Timer {
        interval: 1000
        repeat: true
        triggeredOnStart: true
        running: card.visible && card.video.seen
        onTriggered: info.refresh()
    }

    component Detail: RowLayout {
        id: detail
        property string name
        property string value
        property color valueColor: Kirigami.Theme.disabledTextColor
        visible: value !== ""
        spacing: Kirigami.Units.largeSpacing
        Controls.Label { text: detail.name }
        Controls.Label {
            Layout.fillWidth: true
            text: detail.value
            horizontalAlignment: Text.AlignRight
            wrapMode: Text.Wrap
            color: detail.valueColor
            font.features: { "tnum": 1 }
        }
    }

    FormCard.FormButtonDelegate {
        text: card.video.held ? qsTr("Paused")
            : card._live ? qsTr("Live video")
            : card.video.reconnecting ? qsTr("Last picture, reconnecting…")
            : qsTr("Last picture, connecting…")
        description: !card._live ? "" : card._rate === "" ? qsTr("%1 · %2").arg(card._size).arg(info.codec)
            : qsTr("%1 · %2 · %3").arg(card._size).arg(info.codec).arg(card._rate)
        trailingLogo.direction: card.open ? Qt.UpArrow : Qt.DownArrow
        Accessible.description: card.open ? qsTr("Hide the stream's details") : qsTr("Show the stream's details")
        onClicked: App.settings.streamDetails = !card.open
    }
    FormCard.FormDelegateSeparator { visible: card.open }
    FormCard.AbstractFormDelegate {
        visible: card.open
        background: null
        contentItem: ColumnLayout {
            spacing: Kirigami.Units.smallSpacing
            Detail { name: qsTr("Stream"); value: info.stream }
            Detail { name: qsTr("Resolution"); value: card._size }
            Detail { name: qsTr("Codec"); value: info.codec }
            Detail { name: qsTr("Frame rate"); value: !card._live ? "" : card._rate || qsTr("Measuring…") }
            Detail { name: qsTr("Bit rate"); value: !card._live ? "" : info.bitRate > 0 ? qsTr("%1 Mbit/s").arg(info.bitRate) : qsTr("Measuring…") }
            Detail { name: qsTr("Sound"); value: !card._live ? "" : info.audio === "" ? qsTr("None") : qsTr("%1, %2 kHz").arg(info.audio).arg(info.audioRate) }
            Kirigami.Separator { Layout.fillWidth: true; visible: info.stream !== "" }
            Detail { name: qsTr("Detection size"); value: App.client.detectSize(card.camera) }
            Detail { name: qsTr("Detection frame rate"); value: card._detecting < 0 ? "" : qsTr("%1 of %2 fps").arg(card._detecting).arg(App.client.detectFps(card.camera)) }
            Detail { name: qsTr("Detections"); value: card._detections < 0 ? "" : qsTr("%1 a second").arg(card._detections) }
            Detail { name: qsTr("Skipped frames"); value: card._skipped < 0 ? "" : qsTr("%1 a second").arg(card._skipped) }
        }
    }
    FormCard.FormDelegateSeparator { visible: connectionRow.visible }
    FormCard.AbstractFormDelegate {
        id: connectionRow
        visible: card._online && connection.quality !== ""
        background: null
        contentItem: ColumnLayout {
            spacing: Kirigami.Units.smallSpacing
            Detail {
                name: qsTr("Connection")
                value: connection.name
                valueColor: !connection.unstable ? Kirigami.Theme.positiveTextColor
                    : connection.quality === "fair" ? Kirigami.Theme.neutralTextColor : Kirigami.Theme.negativeTextColor
            }
            Controls.Label {
                Layout.fillWidth: true
                visible: card._reconnects >= 0 && card._stalls >= 0
                text: qsTr("%1 reconnects and %2 stalls in the last hour").arg(card._reconnects).arg(card._stalls)
                color: Kirigami.Theme.disabledTextColor
                font: Kirigami.Theme.smallFont
                wrapMode: Text.Wrap
            }
        }
    }
}
