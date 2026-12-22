pragma ComponentBehavior: Bound

import QtQuick
import QtQuick.Window
import QtQuick.Controls as Controls
import QtQuick.Layouts
import QtMultimedia
import QtQuick.Effects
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
    property alias player: media
    property alias muted: audio.muted
    property url fallbackImage
    /// Said instead of the player's error when a recording can't be
    /// opened (as where a camera recorded nothing).
    property string unavailableText
    property real playbackRate: 1
    /// The picture's true shape (width over height), where the stream's own
    /// may be squashed; 0 to use the stream's.
    property real aspect: 0
    /// Digital zoom: the picture is shown as `point * zoom + (panX, panY)`.
    property real zoom: 1
    property real panX: 0
    property real panY: 0
    /// Picture adjustments, each -1 to 1 (MultiEffect's).
    property real brightness: 0
    property real contrast: 0
    property real saturation: 0
    readonly property bool adjusted: brightness !== 0 || contrast !== 0 || saturation !== 0
    /// Where to start (seconds), once the video plays; -1 for the start.
    property real startPosition: -1

    /// A recording's subject and camera, for the desktop's own playback
    /// controls (RecordingPlayer); without a subject it has none.
    property string recordingOf: ""
    property string recordingCamera: ""
    /// Playing or paused: not finished, failed or yet to load.
    readonly property bool opened: media.playbackState !== MediaPlayer.StoppedState
    /// In the tray. A recording pauses there, where nobody can stop it.
    readonly property bool windowHidden: Window.visibility === Window.Hidden
    onWindowHiddenChanged: if (windowHidden && !live && playing) media.pause()
    Loader {
        active: !view.live && view.recordingOf !== "" && App.settings.mediaControls
        // Here and not in a file of its own: Qt 6.8 takes no two
        // types that name each other.
        sourceComponent: RecordingPlayer {
            id: controls
            open: view.opened && !view.windowHidden
            playing: view.playing
            title: view.recordingOf
            subtitle: App.whereAndWhen(App.client.cameraName(view.recordingCamera), view.startTime)
            position: media.position / 1000
            length: media.duration / 1000
            rate: view.playbackRate
            onPlay: media.play()
            onPause: media.pause()
            onSeek: view.seekTo(controls.target)
            onRaise: App.window.showMain()
        }
    }

    readonly property bool playing: media.playbackState === MediaPlayer.PlayingState
    readonly property bool hasVideo: media.hasVideo
    /// Can be seen: shown, in a window that is neither minimized nor hidden.
    readonly property bool seen: visible && Window.visibility !== Window.Minimized && Window.visibility !== Window.Hidden
    readonly property real wallClock: startTime + media.position / 1000

    signal fullscreenRequested()
    /// Double-clicked while zoomed in.
    signal zoomResetRequested()

    color: "black"
    clip: zoom > 1

    property int _index: 0
    property string _error: ""
    property bool _unplayable: false // needs a codec this system lacks

    function reload(): void {
        _index = 0
        _error = ""
        _open()
    }
    function _open(): void {
        media.stop()
        // Through "" so that the same URL opens again (a live retry).
        media.source = ""
        media.source = sources.length > _index ? sources[_index] : ""
        media.playbackRate = playbackRate
        // A live stream plays only while it can be seen.
        if (media.source.toString() !== "" && autoPlay && (seen || !live))
            media.play()
    }
    function seekTo(seconds: real): void { media.position = Math.max(0, seconds * 1000) }
    function seekBy(seconds: real): void { media.position = Math.max(0, Math.min(media.duration, media.position + seconds * 1000)) }

    onSourcesChanged: reload()
    // Out of sight (hidden, or its window minimized or closed to the
    // tray), a live stream pauses: stopping it would hold up the window,
    // and Perch's stream bridge lets go of a paused stream soon after.
    // Seen again, it opens afresh at the live edge.
    onSeenChanged: if (live) { if (seen) reload(); else media.pause() }
    Component.onDestruction: media.stop()

    MediaPlayer {
        id: media
        videoOutput: output
        audioOutput: AudioOutput { id: audio; muted: App.settings.muted }
        onErrorOccurred: (error, message) => {
            if (view._index + 1 < view.sources.length) {
                view._index++
                view._open()
            } else if (view.live) {
                view._unplayable = App.client.liveUnplayable(media.source)
                view._error = view._unplayable
                    ? qsTr("This camera's video can't be played here.") + " " + App.codecHelp
                    : App.client.liveProblem(media.source) !== ""
                        ? qsTr("Reconnecting… %1").arg(App.client.liveProblem(media.source))
                        : qsTr("Reconnecting…")
                retry.restart()
            } else {
                view._error = view.unavailableText || message || qsTr("This video could not be played.")
            }
        }
        // A seek before playback has begun is lost: wait for it to move.
        onPositionChanged: if (view.startPosition >= 0 && media.seekable && media.position > 0) {
            const to = view.startPosition * 1000
            view.startPosition = -1
            media.position = to
        }
        onMediaStatusChanged: {
            if (mediaStatus === MediaPlayer.EndOfMedia && view.live)
                retry.restart()
            if (mediaStatus === MediaPlayer.BufferedMedia || mediaStatus === MediaPlayer.LoadedMedia) {
                view._error = ""
                retry.interval = 2000
            }
        }
    }
    // Kept across sources (set again on each in _open).
    Binding { target: media; property: "playbackRate"; value: view.playbackRate }
    // A live stream tries again, keeping its message until video comes:
    // after 2 seconds, then waiting twice as long each time up to half a
    // minute, so a camera that stays unreachable is not asked every moment.
    Timer {
        id: retry
        interval: 2000
        onTriggered: {
            view._index = 0
            view._open()
            interval = Math.min(interval * 2, 30000)
        }
    }

    // The picture, zoomed and adjusted.
    Item {
        anchors.fill: parent
        transform: [
            Scale { xScale: view.zoom; yScale: view.zoom },
            Translate { x: view.panX; y: view.panY }
        ]

        Image {
            anchors.fill: parent
            fillMode: Image.PreserveAspectFit
            visible: !media.hasVideo && view.fallbackImage.toString() !== ""
            source: visible ? view.fallbackImage : ""
            cache: false
            asynchronous: true
        }

        VideoOutput {
            id: output
            anchors.centerIn: parent
            // Its own copies: these are worked out again as the window closes,
            // when `view` is already gone.
            property real aspect: view.aspect
            readonly property real roomWidth: parent?.width ?? 0
            readonly property real roomHeight: parent?.height ?? 0
            width: aspect > 0 ? Math.min(roomWidth, roomHeight * aspect) : roomWidth
            height: aspect > 0 ? width / aspect : roomHeight
            fillMode: aspect > 0 ? VideoOutput.Stretch : VideoOutput.PreserveAspectFit
            visible: !view.adjusted
        }
        MultiEffect {
            anchors.fill: output
            source: view.adjusted ? output : null
            visible: view.adjusted
            brightness: view.brightness
            contrast: view.contrast
            saturation: view.saturation
        }
    }

    Controls.BusyIndicator {
        anchors.centerIn: parent
        running: view._error === "" && view.sources.length > 0
                 && (media.mediaStatus === MediaPlayer.LoadingMedia
                     || media.mediaStatus === MediaPlayer.StalledMedia
                     || (media.mediaStatus === MediaPlayer.BufferingMedia && !media.hasVideo))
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
        onDoubleTapped: view.zoom > 1 ? view.zoomResetRequested() : view.fullscreenRequested()
        onTapped: if (!view.live) (view.playing ? media.pause() : media.play())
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
                onClicked: view.playing ? media.pause() : media.play()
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
                to: Math.max(1, media.duration)
                enabled: media.seekable
                value: pressed ? value : media.position
                onMoved: media.position = value
            }
            Item { Layout.fillWidth: true; visible: view.live }
            Controls.Label {
                visible: !view.live
                text: view.startTime > 0 ? App.time(view.wallClock)
                    : Qt.formatTime(new Date(media.position), "m:ss") + " / " + Qt.formatTime(new Date(media.duration), "m:ss")
                font.features: { "tnum": 1 }
            }
            Controls.ToolButton {
                visible: !view.live
                text: view.playbackRate + "×"
                onClicked: view.playbackRate = view.playbackRate >= 8 ? 1 : view.playbackRate * 2
                Controls.ToolTip.text: qsTr("Playback speed"); Controls.ToolTip.visible: hovered
            }
            Controls.ToolButton {
                visible: media.hasAudio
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
