import QtQuick
import QtQuick.Controls as Controls
import QtQuick.Layouts
import org.kde.kirigami as Kirigami
import dev.johnmerchant.perch

Item {
    id: last
    property string camera
    property bool reconnecting: false
    property Item video: null
    property bool held: false
    property real pictureWidth: width
    property real pictureHeight: height
    property real zoom: 1
    property real panX: 0
    property real panY: 0
    property real videoTime: 0
    property url latest

    property int taken: 0
    Component.onCompleted: takenChanged()
    property rect _pictureWithinVideo
    onTakenChanged: if (video) {
        _pictureWithinVideo = Qt.rect((video.width - pictureWidth) / 2, (video.height - pictureHeight) / 2, pictureWidth, pictureHeight)
        frameWhenVideoStopped.scheduleUpdate()
    }
    onCameraChanged: savedImage.opacity = latestImage.opacity = 0

    property int _asked: 0
    readonly property url saved: _asked >= 0 ? App.client.lastPicture(camera) : ""
    readonly property real savedTime: _asked >= 0 ? App.client.lastPictureTime(camera) : 0
    readonly property bool hasLatest: latestImage.opacity > 0
    readonly property bool hasPicture: !!video || hasLatest || savedImage.opacity > 0
    readonly property real time: video ? videoTime : hasLatest ? 0 : savedTime

    Timer {
        id: askingFetchesNewer
        interval: 2000
        repeat: true
        running: last.visible && !last.video && !last.hasLatest
        onTriggered: last._asked++
    }

    component PictureShownOnceReady: Image {
        anchors.fill: parent
        asynchronous: true
        retainWhileLoading: true
        cache: false
        opacity: 0
        onStatusChanged: if (status === Image.Ready) opacity = 1
        Behavior on opacity { NumberAnimation { duration: Kirigami.Units.longDuration } }
    }

    Rectangle { anchors.fill: parent; color: "black"; visible: !last.video }
    Item {
        anchors.fill: parent
        transform: [
            Scale { xScale: last.zoom; yScale: last.zoom },
            Translate { x: last.panX; y: last.panY }
        ]
        Item {
            anchors.centerIn: parent
            width: last.pictureWidth
            height: last.pictureHeight
            PictureShownOnceReady { id: savedImage; visible: !last.video; source: last.saved }
            PictureShownOnceReady { id: latestImage; visible: !last.video; source: last.video ? "" : last.latest }
            ShaderEffectSource {
                id: frameWhenVideoStopped
                anchors.fill: parent
                visible: !!last.video
                sourceItem: last.video
                sourceRect: last._pictureWithinVideo
                live: false
            }
        }
    }
    Rectangle {
        anchors.fill: parent
        color: "black"
        opacity: last.held ? 0 : 0.45
        Behavior on opacity { NumberAnimation { duration: Kirigami.Units.longDuration } }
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
                source: last.held ? "media-playback-pause" : last.reconnecting ? "network-disconnect" : "network-connect"
                color: "white"
                isMask: true
                implicitWidth: Kirigami.Units.iconSizes.small; implicitHeight: implicitWidth
            }
            Controls.Label {
                Layout.fillWidth: true
                elide: Text.ElideRight
                color: "white"
                text: last.held ? (last.time > 0 ? qsTr("Paused · %1").arg(App.time(last.time)) : qsTr("Paused"))
                    : last.reconnecting
                    ? (last.time > 0 ? qsTr("Reconnecting… · last seen %1").arg(App.time(last.time)) : qsTr("Reconnecting…"))
                    : (last.time > 0 ? qsTr("Connecting… · %1").arg(App.ago(last.time)) : qsTr("Connecting…"))
            }
        }
    }
}
