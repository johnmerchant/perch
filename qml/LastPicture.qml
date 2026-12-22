import QtQuick
import QtQuick.Controls as Controls
import QtQuick.Effects
import QtQuick.Layouts
import org.kde.kirigami as Kirigami
import dev.johnmerchant.perch

// A live view's last known picture, while its video connects: grey and
// dimmed, so that it is plainly not live, with how old it is. Nothing here
// moves: an endless animation would redraw the window all the while.
Item {
    id: last
    property string camera
    /// The video was playing until just now.
    property bool reconnecting: false
    /// The video, if it was playing, and when it stopped (Unix seconds):
    /// its last frame is kept.
    property Item video: null
    property real videoTime: 0
    /// The server's latest picture: newer than the saved one, if it answers.
    property url latest

    property int _asked: 0
    readonly property url saved: _asked >= 0 ? App.client.lastPicture(camera) : ""
    readonly property real savedTime: _asked >= 0 ? App.client.lastPictureTime(camera) : 0
    readonly property bool hasLatest: latestImage.status === Image.Ready
    readonly property bool hasPicture: !!video || hasLatest || savedImage.status === Image.Ready
    readonly property real time: video ? videoTime : hasLatest ? 0 : savedTime

    // Asking also fetches a newer one, soon there.
    Timer {
        interval: 2000
        repeat: true
        running: last.visible && !last.video && !last.hasLatest
        onTriggered: last._asked++
    }

    Rectangle { anchors.fill: parent; color: "black" }
    Item {
        id: pictures
        anchors.fill: parent
        visible: false
        Image {
            id: savedImage
            anchors.fill: parent
            asynchronous: true
            retainWhileLoading: true
            cache: false
            source: last.saved
        }
        Image {
            id: latestImage
            anchors.fill: parent
            asynchronous: true
            cache: false
            source: last.video ? "" : last.latest
        }
        // Taken once, as this is made: the moment the video stopped.
        ShaderEffectSource {
            anchors.fill: parent
            visible: !!last.video
            sourceItem: last.video
            live: false
        }
    }
    MultiEffect {
        anchors.fill: parent
        source: pictures
        visible: last.hasPicture
        saturation: -1
        brightness: -0.25
    }
    Kirigami.Icon {
        anchors.centerIn: parent
        visible: !last.hasPicture
        width: Kirigami.Units.iconSizes.large; height: width
        source: "camera-video"
        color: "white"
        isMask: true
        opacity: 0.5
    }

    Rectangle {
        anchors { left: parent.left; bottom: parent.bottom; margins: Kirigami.Units.largeSpacing }
        width: Math.min(row.implicitWidth + Kirigami.Units.largeSpacing * 2, parent.width - Kirigami.Units.largeSpacing * 2)
        height: row.implicitHeight + Kirigami.Units.smallSpacing * 2
        radius: height / 2
        color: Qt.rgba(0, 0, 0, 0.6)
        RowLayout {
            id: row
            anchors { fill: parent; leftMargin: Kirigami.Units.largeSpacing; rightMargin: Kirigami.Units.largeSpacing }
            spacing: Kirigami.Units.smallSpacing
            Kirigami.Icon {
                source: last.reconnecting ? "network-disconnect" : "network-connect"
                color: "white"
                isMask: true
                implicitWidth: Kirigami.Units.iconSizes.small; implicitHeight: implicitWidth
            }
            Controls.Label {
                Layout.fillWidth: true
                elide: Text.ElideRight
                color: "white"
                text: last.reconnecting
                    ? (last.time > 0 ? qsTr("Reconnecting… · last seen %1").arg(App.time(last.time)) : qsTr("Reconnecting…"))
                    : (last.time > 0 ? qsTr("Connecting… · %1").arg(App.ago(last.time)) : qsTr("Connecting…"))
            }
        }
    }
}
