import QtQuick
import QtMultimedia
import org.kde.kirigami as Kirigami

Rectangle {
    id: preview

    property url source
    property bool live: false
    property bool active: true
    property real aspect: 0
    property real shape: aspect
    function heightFor(width: real): real {
        const mostWithRoomBelow = width * 0.8
        return Math.min(width / (shape > 0 ? shape : 16 / 9), mostWithRoomBelow)
    }
    property bool compact: false
    readonly property bool started: player.hasVideo && player.position > 0
    property url poster
    property bool badge: true

    signal failed()

    color: "black"
    radius: Kirigami.Units.cornerRadius
    clip: true

    MediaPlayer {
        id: player
        source: preview.active ? preview.source : ""
        videoOutput: output
        loops: preview.compact && !preview.live ? MediaPlayer.Infinite : 1
        audioOutput: AudioOutput { muted: true }
        onSourceChanged: if (source.toString() !== "") play()
        onMediaStatusChanged: if (preview.live && preview.active
                                  && (mediaStatus === MediaPlayer.EndOfMedia || mediaStatus === MediaPlayer.InvalidMedia))
                                  retryLive.restart()
        onErrorOccurred: if (preview.live && preview.active) { retryLive.restart(); preview.failed() }
    }
    Timer { id: retryLive; interval: 2000; onTriggered: { player.stop(); player.play() } }

    readonly property bool waiting: !(live ? started : player.hasVideo) || player.playbackState !== MediaPlayer.PlayingState
    Image {
        id: posterImage
        anchors.fill: parent
        fillMode: Image.PreserveAspectFit
        source: preview.poster
        retainWhileLoading: true
        visible: !preview.compact && (preview.live ? output.opacity < 1 : preview.waiting)
        asynchronous: true
    }
    Rectangle {
        id: dimsPictureNotLiveYet
        anchors.fill: parent
        radius: preview.radius
        visible: preview.live && posterImage.visible
        color: "black"
        opacity: 0.45
    }
    Rectangle {
        visible: preview.waiting && preview.live && preview.badge && !preview.compact
        anchors { left: parent.left; bottom: parent.bottom; margins: Kirigami.Units.smallSpacing }
        width: connecting.implicitWidth + Kirigami.Units.largeSpacing * 2
        height: connecting.implicitHeight + Kirigami.Units.smallSpacing
        radius: height / 2
        color: Qt.rgba(0, 0, 0, 0.6)
        Text { id: connecting; anchors.centerIn: parent; text: qsTr("Connecting…"); color: "white"; font: Kirigami.Theme.smallFont }
    }
    VideoOutput {
        id: output
        anchors.centerIn: parent
        property real aspectKeptAfterPreview: preview.aspect
        property bool fillingKeptAfterPreview: preview.compact
        readonly property real roomWidth: parent?.width ?? 0
        readonly property real roomHeight: parent?.height ?? 0
        width: aspectKeptAfterPreview > 0 ? (fillingKeptAfterPreview ? Math.max(roomWidth, roomHeight * aspectKeptAfterPreview) : Math.min(roomWidth, roomHeight * aspectKeptAfterPreview)) : roomWidth
        height: aspectKeptAfterPreview > 0 ? width / aspectKeptAfterPreview : roomHeight
        fillMode: aspectKeptAfterPreview > 0 ? VideoOutput.Stretch : fillingKeptAfterPreview ? VideoOutput.PreserveAspectCrop : VideoOutput.PreserveAspectFit
        opacity: preview.live && preview.waiting ? 0 : 1
        Behavior on opacity { enabled: preview.live; NumberAnimation { duration: Kirigami.Units.veryLongDuration; easing.type: Easing.InOutQuad } }
    }

    MouseArea {
        anchors.fill: parent
        enabled: !preview.live && !preview.compact
        cursorShape: Qt.PointingHandCursor
        onClicked: {
            if (player.playbackState === MediaPlayer.PlayingState) {
                player.pause()
            } else {
                if (player.mediaStatus === MediaPlayer.EndOfMedia) player.position = 0
                player.play()
            }
        }
    }
    Rectangle {
        anchors.centerIn: parent
        visible: !preview.live && !preview.compact && player.hasVideo && player.playbackState !== MediaPlayer.PlayingState
        width: Kirigami.Units.gridUnit * 2.5; height: width; radius: width / 2
        color: Qt.rgba(0, 0, 0, 0.5)
        Kirigami.Icon {
            anchors.centerIn: parent
            width: Kirigami.Units.iconSizes.medium; height: width
            source: player.mediaStatus === MediaPlayer.EndOfMedia ? "media-playlist-repeat" : "media-playback-start"
            color: "white"
            isMask: true
        }
    }
    Rectangle {
        visible: preview.live && preview.badge && !preview.waiting && !preview.compact
        anchors { top: parent.top; left: parent.left; margins: Kirigami.Units.smallSpacing }
        width: liveLabel.implicitWidth + Kirigami.Units.smallSpacing * 2
        height: liveLabel.implicitHeight + 2
        radius: 3
        color: Kirigami.Theme.negativeTextColor
        Text { id: liveLabel; anchors.centerIn: parent; text: qsTr("LIVE"); color: "white"; font.bold: true; font.pixelSize: Kirigami.Units.gridUnit * 0.55 }
    }
    Rectangle {
        id: clipProgress
        visible: !preview.live && player.duration > 0
        anchors { left: parent.left; bottom: parent.bottom }
        height: 3
        width: parent.width * player.position / Math.max(1, player.duration)
        color: Kirigami.Theme.highlightColor
    }
    Text {
        anchors.centerIn: parent
        visible: player.error !== MediaPlayer.NoError && !preview.live && !preview.compact && !player.hasVideo
        text: qsTr("Could not play")
        color: "white"
    }
}
