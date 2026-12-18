import QtQuick
import QtQuick.Controls as Controls
import QtQuick.Layouts
import QtMultimedia
import org.kde.kirigami as Kirigami
import dev.johnmerchant.perch

// Video with the usual controls. `sources` are tried in order until one
// plays (HLS first, then an MP4); `live` streams reconnect when they drop.
// `startTime` (Unix seconds) turns the position into a wall-clock time.
Rectangle {
    id: view

    property var sources: []
    property bool live: false
    property real startTime: 0
    property bool autoPlay: true
    property bool controlsVisible: true
    property alias player: player
    property alias muted: audio.muted
    property string fallbackImage: ""

    readonly property bool playing: player.playbackState === MediaPlayer.PlayingState
    readonly property bool hasVideo: player.hasVideo
    readonly property real wallClock: startTime + player.position / 1000

    signal fullscreenRequested()

    color: "black"

    property int _index: 0
    property string _error: ""
    property bool _unplayable: false // needs a codec this system lacks

    function reload() {
        _index = 0
        _error = ""
        _open()
    }
    function _open() {
        player.stop()
        // Through "" so that the same URL opens again (a live retry).
        player.source = ""
        player.source = sources.length > _index ? sources[_index] : ""
        if (player.source != "" && autoPlay)
            player.play()
    }
    function seekTo(seconds) { player.position = Math.max(0, seconds * 1000) }
    function seekBy(seconds) { player.position = Math.max(0, Math.min(player.duration, player.position + seconds * 1000)) }

    onSourcesChanged: reload()
    Component.onDestruction: player.stop()

    MediaPlayer {
        id: player
        videoOutput: output
        audioOutput: AudioOutput { id: audio; muted: App.settings.muted }
        onErrorOccurred: (error, message) => {
            if (view._index + 1 < view.sources.length) {
                view._index++
                view._open()
            } else if (view.live) {
                view._unplayable = App.client.liveUnplayable(player.source)
                view._error = view._unplayable
                    ? qsTr("This camera's video can't be played here.") + " " + App.codecHelp
                    : qsTr("Reconnecting…")
                retry.restart()
            } else {
                view._error = message || qsTr("This video could not be played.")
            }
        }
        onMediaStatusChanged: {
            if (mediaStatus === MediaPlayer.EndOfMedia && view.live)
                retry.restart()
            if (mediaStatus === MediaPlayer.BufferedMedia || mediaStatus === MediaPlayer.LoadedMedia)
                view._error = ""
        }
    }
    // A live stream tries again, keeping its message until video comes.
    Timer { id: retry; interval: 2000; onTriggered: { view._index = 0; view._open() } }

    Image {
        anchors.fill: parent
        fillMode: Image.PreserveAspectFit
        visible: !player.hasVideo && view.fallbackImage !== ""
        source: visible ? view.fallbackImage : ""
        cache: false
        asynchronous: true
    }

    VideoOutput {
        id: output
        anchors.fill: parent
        fillMode: VideoOutput.PreserveAspectFit
    }

    Controls.BusyIndicator {
        anchors.centerIn: parent
        running: view._error === "" && view.sources.length > 0
                 && (player.mediaStatus === MediaPlayer.LoadingMedia
                     || player.mediaStatus === MediaPlayer.StalledMedia
                     || (player.mediaStatus === MediaPlayer.BufferingMedia && !player.hasVideo))
    }

    // Keeps the message readable over the snapshot shown meanwhile.
    Rectangle {
        anchors.fill: parent
        visible: view._error !== ""
        color: Qt.rgba(0, 0, 0, 0.6)
    }
    Kirigami.PlaceholderMessage {
        anchors.centerIn: parent
        width: parent.width - Kirigami.Units.gridUnit * 4
        visible: view._error !== ""
        icon.name: view._unplayable ? "data-warning" : view.live ? "network-disconnect" : "emblem-error"
        text: view._error
        helpfulAction: view.live ? null : retryAction
        Kirigami.Theme.colorSet: Kirigami.Theme.Complementary
        Kirigami.Theme.inherit: false
    }
    Kirigami.Action { id: retryAction; icon.name: "view-refresh"; text: qsTr("Try Again"); onTriggered: view.reload() }

    // Controls: shown while the pointer is over the video.
    HoverHandler { id: hover }
    TapHandler {
        acceptedButtons: Qt.LeftButton
        onDoubleTapped: view.fullscreenRequested()
        onTapped: if (!view.live) (view.playing ? player.pause() : player.play())
    }

    Rectangle {
        id: bar
        anchors { left: parent.left; right: parent.right; bottom: parent.bottom }
        height: controls.implicitHeight + Kirigami.Units.smallSpacing * 2
        visible: view.controlsVisible && view.sources.length > 0
        opacity: hover.hovered || !view.playing ? 1 : 0
        Behavior on opacity { NumberAnimation { duration: Kirigami.Units.shortDuration } }
        gradient: Gradient {
            GradientStop { position: 0; color: "transparent" }
            GradientStop { position: 1; color: Qt.rgba(0, 0, 0, 0.7) }
        }
        Kirigami.Theme.colorSet: Kirigami.Theme.Complementary
        Kirigami.Theme.inherit: false

        RowLayout {
            id: controls
            anchors { fill: parent; margins: Kirigami.Units.smallSpacing }

            Controls.ToolButton {
                visible: !view.live
                icon.name: view.playing ? "media-playback-pause" : "media-playback-start"
                text: view.playing ? qsTr("Pause") : qsTr("Play")
                display: Controls.AbstractButton.IconOnly
                onClicked: view.playing ? player.pause() : player.play()
                Controls.ToolTip.text: text; Controls.ToolTip.visible: hovered
            }
            Controls.ToolButton {
                visible: !view.live
                icon.name: "media-seek-backward"
                text: qsTr("Back 10 seconds")
                display: Controls.AbstractButton.IconOnly
                onClicked: view.seekBy(-10)
                Controls.ToolTip.text: text; Controls.ToolTip.visible: hovered
            }
            Controls.ToolButton {
                visible: !view.live
                icon.name: "media-seek-forward"
                text: qsTr("Forward 10 seconds")
                display: Controls.AbstractButton.IconOnly
                onClicked: view.seekBy(10)
                Controls.ToolTip.text: text; Controls.ToolTip.visible: hovered
            }
            Controls.Label {
                visible: view.live
                text: "● " + qsTr("Live")
                color: Kirigami.Theme.negativeTextColor
                font.bold: true
                leftPadding: Kirigami.Units.smallSpacing
            }
            Controls.Slider {
                id: seek
                Layout.fillWidth: true
                visible: !view.live
                from: 0
                to: Math.max(1, player.duration)
                enabled: player.seekable
                value: pressed ? value : player.position
                onMoved: player.position = value
            }
            Item { Layout.fillWidth: true; visible: view.live }
            Controls.Label {
                visible: !view.live
                text: view.startTime > 0 ? App.time(view.wallClock)
                    : Qt.formatTime(new Date(player.position), "m:ss") + " / " + Qt.formatTime(new Date(player.duration), "m:ss")
                font.features: { "tnum": 1 }
            }
            Controls.ToolButton {
                visible: !view.live
                text: player.playbackRate === 1 ? "1×" : player.playbackRate + "×"
                onClicked: player.playbackRate = player.playbackRate >= 8 ? 1 : player.playbackRate * 2
                Controls.ToolTip.text: qsTr("Playback speed"); Controls.ToolTip.visible: hovered
            }
            Controls.ToolButton {
                visible: player.hasAudio
                icon.name: audio.muted ? "audio-volume-muted" : "audio-volume-high"
                text: audio.muted ? qsTr("Unmute") : qsTr("Mute")
                display: Controls.AbstractButton.IconOnly
                onClicked: { audio.muted = !audio.muted; App.settings.muted = audio.muted }
                Controls.ToolTip.text: text; Controls.ToolTip.visible: hovered
            }
            Controls.ToolButton {
                icon.name: "view-fullscreen"
                text: qsTr("Full Screen")
                display: Controls.AbstractButton.IconOnly
                onClicked: view.fullscreenRequested()
                Controls.ToolTip.text: text; Controls.ToolTip.visible: hovered
            }
        }
    }
}
