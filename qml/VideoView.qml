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
    /// Silent for now, whatever the user's mute says.
    property bool hushed: false
    property url fallbackImage
    /// Said instead of the player's error when a recording can't be
    /// opened (as where a camera recorded nothing).
    property string unavailableText
    property real playbackRate: 1
    /// The picture's true shape (width over height), where the stream's own
    /// may be squashed; 0 to use the stream's.
    property real aspect: 0
    /// The picture's shape until the video says (a camera's, from Frigate);
    /// 0 when not known.
    property real shape: 0
    /// A live view's camera, whose last picture is shown while the video
    /// connects.
    property string liveCamera
    /// Live video, paused by the user: its last picture stays.
    property bool held: false
    onHeldChanged: {
        lastPicture.dropped = false
        held ? media.pause() : reload()
    }
    /// Live video that was there, or should be, is not.
    readonly property bool reconnecting: lastPicture.wanted && !held && (_flowed || _failures > 0)
    /// Where the picture is, for what goes over it.
    readonly property Item picture: frame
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
            id: remote
            open: view.opened && !view.windowHidden
            playing: view.playing
            title: view.recordingOf
            subtitle: App.whereAndWhen(App.client.cameraName(view.recordingCamera), view.startTime)
            position: media.position / 1000
            length: media.duration / 1000
            rate: view.playbackRate
            onPlay: media.play()
            onPause: media.pause()
            onSeek: view.seekTo(remote.target)
            onRaise: App.window.showMain()
        }
    }

    readonly property bool playing: media.playbackState === MediaPlayer.PlayingState
    readonly property bool hasVideo: media.hasVideo
    /// The window is on screen. Wayland does not say "minimized", only that
    /// the window is no longer exposed, which QML cannot see: so a live
    /// view asks every few seconds.
    property bool exposed: true
    Timer {
        interval: 5000
        repeat: true
        running: view.live
        onTriggered: view.exposed = App.live.windowExposed(view.Window.window)
    }
    /// Can be seen: shown, in a window that is neither minimized nor hidden.
    readonly property bool seen: visible && exposed && Window.visibility !== Window.Minimized && Window.visibility !== Window.Hidden
    readonly property real wallClock: startTime + media.position / 1000

    signal fullscreenRequested()
    /// Double-clicked while zoomed in.
    signal zoomResetRequested()

    // Around the picture; only behind it is it black.
    color: Kirigami.Theme.backgroundColor
    clip: zoom > 1

    property int _index: 0
    property string _error: ""
    property bool _unplayable: false // needs a codec this system lacks
    property int _failures: 0 // in a row, of a live stream
    property bool _stalled: false // for more than a moment
    property bool _opened: false // this source has played
    /// Live video is moving.
    readonly property bool _flowing: live && media.hasVideo && playing && media.position > 0 && !_stalled
    property bool _flowed: false
    property bool _fresh: true // these sources have yet to play
    property real _lastSeen: 0 // when it last did (Unix seconds)
    on_FlowingChanged: {
        _lastSeen = Date.now() / 1000
        // Closed because nobody could see it is not dropped.
        _flowed = _flowing || (_flowed && seen)
        if (_flowing) _fresh = false
    }
    Timer {
        interval: 2000
        running: view.live && media.mediaStatus === MediaPlayer.StalledMedia
        onTriggered: view._stalled = true
    }

    function reload(): void {
        _index = 0
        _error = ""
        _open()
    }
    function _open(): void {
        // Setting a source opens it, playing or not: a live stream waits
        // until it can be seen.
        if (live && (!seen || held))
            return
        media.stop()
        _opened = false
        // Through "" so that the same URL opens again (a live retry).
        media.source = ""
        media.source = sources.length > _index ? sources[_index] : ""
        media.playbackRate = playbackRate
        if (media.source.toString() !== "" && autoPlay)
            media.play()
    }
    function seekTo(seconds: real): void { media.position = Math.max(0, seconds * 1000) }
    function seekBy(seconds: real): void { media.position = Math.max(0, Math.min(media.duration, media.position + seconds * 1000)) }

    // Another camera's, or stream: what was playing is not its last picture.
    onSourcesChanged: {
        _flowed = false
        _fresh = true
        lastPicture.dropped = false
        lastPicture.video = null
        held ? held = false : reload()
    }
    // Out of sight (hidden, or its window minimized or closed to the
    // tray), a live stream pauses at once: stopping it there would hold up
    // the window. A paused player still downloads until its buffers fill,
    // which takes a small stream a minute, so moments later it closes.
    // Seen again, it opens afresh at the live edge. So does one paused.
    onSeenChanged: if (live) { if (seen) reload(); else media.pause() }
    Timer {
        interval: 3000
        running: view.live && (!view.seen || view.held)
        onTriggered: { media.stop(); media.source = "" }
    }
    Component.onDestruction: media.stop()

    MediaPlayer {
        id: media
        videoOutput: output
        audioOutput: AudioOutput { id: audio; muted: App.settings.muted; volume: view.hushed ? 0 : 1 }
        onErrorOccurred: (error, message) => {
            // The next source is for one that never opened. A live stream
            // that drops comes back as it was, not as the camera's largest.
            if (view._index + 1 < view.sources.length && !(view.live && view._opened)) {
                view._index++
                view._open()
            } else if (view.live) {
                view._failures++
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
            if (mediaStatus !== MediaPlayer.StalledMedia)
                view._stalled = false
            if (mediaStatus === MediaPlayer.EndOfMedia && view.live)
                retry.restart()
            if (mediaStatus === MediaPlayer.BufferedMedia || mediaStatus === MediaPlayer.LoadedMedia) {
                view._opened = true
                view._error = ""
                view._failures = 0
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

    // Behind the picture, in its shape, while there is one to come.
    Rectangle {
        id: frame
        // Its own copies, as in the output below.
        property real told: view.aspect
        property real expected: view.shape
        property bool fresh: view.live && view._fresh
        property bool whole: view.zoom <= 1
        readonly property real roomWidth: parent?.width ?? 0
        readonly property real roomHeight: parent?.height ?? 0
        readonly property rect video: output?.sourceRect ?? Qt.rect(0, 0, 0, 0)
        readonly property real shape: told > 0 ? told
            : video.height > 0 && !(fresh && expected > 0) ? video.width / video.height
            : expected
        readonly property bool fitted: shape > 0 && whole
        anchors.centerIn: parent
        /// The picture's own size, before any zoom.
        readonly property real pictureWidth: shape > 0 ? Math.min(roomWidth, roomHeight * shape) : roomWidth
        readonly property real pictureHeight: shape > 0 ? pictureWidth / shape : roomHeight
        width: fitted ? pictureWidth : roomWidth
        height: fitted ? pictureHeight : roomHeight
        visible: view.sources.length > 0 || view.fallbackImage.toString() !== ""
        color: "black"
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
            // Since Qt 6.9; Debian 13 has 6.8. Without it, the picture saved
            // last stands in for the last frame.
            readonly property bool keepsLastFrame: "endOfStreamPolicy" in output
            Component.onCompleted: if (keepsLastFrame) output.endOfStreamPolicy = VideoOutput.KeepLastFrame
            visible: !view.adjusted && !(view.live && view._fresh)
        }
        MultiEffect {
            id: effect
            anchors.fill: output
            source: view.adjusted ? output : null
            visible: view.adjusted && !(view.live && view._fresh)
            brightness: view.brightness
            contrast: view.contrast
            saturation: view.saturation
        }
    }

    // Until live video comes, and when it drops: the last picture. The two
    // fade into each other.
    Loader {
        id: lastPicture
        readonly property bool wanted: view.live && view.liveCamera !== "" && (view.held || !view._flowing) && view.sources.length > 0
        // As the video stops: what it was. The video that ends this is not
        // the one it stands in for.
        property bool dropped: false
        property Item video: null
        property int taken: 0
        onWantedChanged: if (wanted) {
            dropped = view._flowed && !view.held
            // Paused, the output still has it, whatever the Qt.
            video = !view._flowed || !(output.keepsLastFrame || view.held) ? null : view.adjusted ? effect : output
            taken++
        }
        anchors.fill: frame
        active: wanted || opacity > 0
        opacity: wanted ? 1 : 0
        Behavior on opacity { NumberAnimation { duration: Kirigami.Units.veryLongDuration; easing.type: Easing.InOutQuad } }
        sourceComponent: LastPicture {
            camera: view.liveCamera
            reconnecting: lastPicture.dropped
            held: view.held
            video: lastPicture.video
            taken: lastPicture.taken
            pictureWidth: frame.pictureWidth
            pictureHeight: frame.pictureHeight
            zoom: view.zoom
            panX: view.panX
            panY: view.panY
            videoTime: view._lastSeen
            latest: view.fallbackImage
        }
    }
    Controls.BusyIndicator {
        anchors.centerIn: parent
        running: view._error === "" && !lastPicture.wanted && view.sources.length > 0
                 && (media.mediaStatus === MediaPlayer.LoadingMedia
                     || media.mediaStatus === MediaPlayer.StalledMedia
                     || (media.mediaStatus === MediaPlayer.BufferingMedia && !media.hasVideo))
    }

    // Keeps the message readable over the snapshot shown meanwhile.
    Rectangle {
        anchors.fill: frame
        visible: message.visible
        color: Qt.rgba(0, 0, 0, 0.6)
    }
    Kirigami.PlaceholderMessage {
        id: message
        anchors.centerIn: parent
        width: frame.width - Kirigami.Units.gridUnit * 4
        // A live view that lost its stream says why only if it stays lost.
        visible: view._error !== "" && (!lastPicture.wanted || view._unplayable || view._failures > 2)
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
        anchors { horizontalCenter: parent.horizontalCenter; bottom: frame.bottom }
        // Under a narrow picture, wide enough for the controls.
        width: Math.min(parent.width, Math.max(frame.width, Kirigami.Units.gridUnit * 24))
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
                visible: view.live && !lastPicture.active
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
            Controls.ToolButton {
                visible: view.live && view.liveCamera !== ""
                icon.name: view.held ? "media-playback-start" : "media-playback-pause"
                text: view.held ? qsTr("Play") : qsTr("Pause")
                display: Controls.AbstractButton.IconOnly
                onClicked: view.held = !view.held
                Controls.ToolTip.text: text; Controls.ToolTip.visible: hovered
            }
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
