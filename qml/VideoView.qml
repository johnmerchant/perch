pragma ComponentBehavior: Bound

import QtQuick
import QtQuick.Window
import QtQuick.Controls as Controls
import QtQuick.Layouts
import QtMultimedia
import QtQuick.Effects
import org.kde.kirigami as Kirigami
import dev.johnmerchant.perch

Rectangle {
    id: view

    property var sources: []
    property bool live: false
    property real startTime: 0
    property bool autoPlay: true
    property bool controlsVisible: true
    property alias player: media
    property alias muted: audio.muted
    property bool hushed: false
    property url fallbackImage
    property string unavailableText
    property real playbackRate: 1
    property real aspect: 0
    property real shape: 0
    property string liveCamera
    property bool held: false
    onHeldChanged: {
        lastPicture.dropped = false
        held ? media.pause() : reload()
    }
    readonly property bool reconnecting: lastPicture.wanted && !held && (_flowed || _failuresInARow > 0)
    readonly property Item picture: frame
    property real zoom: 1
    property real panX: 0
    property real panY: 0
    property real brightness: 0
    property real contrast: 0
    property real saturation: 0
    readonly property bool adjusted: brightness !== 0 || contrast !== 0 || saturation !== 0
    property real startPosition: -1

    property string recordingOf: ""
    property string recordingCamera: ""
    readonly property bool opened: media.playbackState !== MediaPlayer.StoppedState
    readonly property bool windowHidden: Window.visibility === Window.Hidden
    onWindowHiddenChanged: if (windowHidden && !live && playing) media.pause()
    Loader {
        id: inlineAsQt68RejectsTypeCycles
        active: !view.live && view.recordingOf !== "" && App.settings.mediaControls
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
    property bool exposed: true
    Timer {
        id: exposurePollAsWaylandHidesMinimizing
        interval: 5000
        repeat: true
        running: view.live && !view.windowHidden
        onRunningChanged: if (!running) view.exposed = true
        onTriggered: view.exposed = App.live.windowExposed(view.Window.window)
    }
    readonly property bool seen: visible && exposed && Window.visibility !== Window.Minimized && Window.visibility !== Window.Hidden
    readonly property real wallClock: startTime + media.position / 1000

    signal fullscreenRequested()
    signal zoomResetRequested()

    color: Kirigami.Theme.backgroundColor
    clip: zoom > 1

    property int _index: 0
    property string _error: ""
    property bool _codecMissing: false
    property int _failuresInARow: 0
    property bool _stalledForLong: false
    property bool _sourceHasPlayed: false
    readonly property bool _flowing: live && media.hasVideo && playing && media.position > 0 && !_stalledForLong
    property bool _flowed: false
    property bool _sourcesYetToPlay: true
    property real _lastFlowedAtSeconds: 0
    on_FlowingChanged: {
        _lastFlowedAtSeconds = Date.now() / 1000
        const droppedInSight = _flowed && seen
        _flowed = _flowing || droppedInSight
        if (_flowing) _sourcesYetToPlay = false
    }
    Timer {
        interval: 2000
        running: view.live && media.mediaStatus === MediaPlayer.StalledMedia
        onTriggered: view._stalledForLong = true
    }

    function reload(): void {
        _index = 0
        _error = ""
        _open()
    }
    function _open(): void {
        const settingASourceWouldDownload = live && (!seen || held)
        if (settingASourceWouldDownload)
            return
        media.stop()
        _sourceHasPlayed = false
        const blankSoTheSameUrlReopens = ""
        media.source = blankSoTheSameUrlReopens
        media.source = sources.length > _index ? sources[_index] : ""
        media.playbackRate = playbackRate
        if (media.source.toString() !== "" && autoPlay)
            media.play()
    }
    function seekTo(seconds: real): void { media.position = Math.max(0, seconds * 1000) }
    function seekBy(seconds: real): void { media.position = Math.max(0, Math.min(media.duration, media.position + seconds * 1000)) }

    onSourcesChanged: {
        _flowed = false
        _sourcesYetToPlay = true
        lastPicture.dropped = false
        lastPicture.video = null
        held ? held = false : reload()
    }
    onSeenChanged: if (live) { if (seen) reload(); else media.pause() }
    Timer {
        id: closeAsPausedPlayersStillDownload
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
            const droppedLiveStream = view.live && view._sourceHasPlayed
            if (view._index + 1 < view.sources.length && !droppedLiveStream) {
                view._index++
                view._open()
            } else if (view.live) {
                view._failuresInARow++
                view._codecMissing = App.client.liveUnplayable(media.source)
                view._error = view._codecMissing
                    ? qsTr("This camera's video can't be played here.") + " " + App.codecHelp
                    : App.client.liveProblem(media.source) !== ""
                        ? qsTr("Reconnecting… %1").arg(App.client.liveProblem(media.source))
                        : qsTr("Reconnecting…")
                retry.restart()
            } else {
                view._error = view.unavailableText || message || qsTr("This video could not be played.")
            }
        }
        onPositionChanged: {
            const seekWouldBeKept = media.seekable && media.position > 0
            if (view.startPosition >= 0 && seekWouldBeKept) {
                const to = view.startPosition * 1000
                view.startPosition = -1
                media.position = to
            }
        }
        onMediaStatusChanged: {
            if (mediaStatus !== MediaPlayer.StalledMedia)
                view._stalledForLong = false
            if (mediaStatus === MediaPlayer.EndOfMedia && view.live)
                retry.restart()
            if (mediaStatus === MediaPlayer.BufferedMedia || mediaStatus === MediaPlayer.LoadedMedia) {
                view._sourceHasPlayed = true
                view._error = ""
                view._failuresInARow = 0
                retry.interval = retry.firstWaitMs
            }
        }
    }
    Binding { target: media; property: "playbackRate"; value: view.playbackRate }
    Timer {
        id: retry
        readonly property int firstWaitMs: 2000
        readonly property int longestWaitMs: 30000
        interval: firstWaitMs
        onTriggered: {
            view._index = 0
            view._open()
            interval = Math.min(interval * 2, longestWaitMs)
        }
    }

    Rectangle {
        id: frame
        property real aspectOutlivingView: view.aspect
        property real shapeOutlivingView: view.shape
        property bool yetToPlayOutlivingView: view.live && view._sourcesYetToPlay
        property bool unzoomedOutlivingView: view.zoom <= 1
        readonly property real roomWidth: parent?.width ?? 0
        readonly property real roomHeight: parent?.height ?? 0
        readonly property rect video: output?.sourceRect ?? Qt.rect(0, 0, 0, 0)
        readonly property real shape: aspectOutlivingView > 0 ? aspectOutlivingView
            : video.height > 0 && !(yetToPlayOutlivingView && shapeOutlivingView > 0) ? video.width / video.height
            : shapeOutlivingView
        readonly property bool fitted: shape > 0 && unzoomedOutlivingView
        anchors.centerIn: parent
        readonly property real pictureWidth: shape > 0 ? Math.min(roomWidth, roomHeight * shape) : roomWidth
        readonly property real pictureHeight: shape > 0 ? pictureWidth / shape : roomHeight
        width: fitted ? pictureWidth : roomWidth
        height: fitted ? pictureHeight : roomHeight
        visible: view.sources.length > 0 || view.fallbackImage.toString() !== ""
        color: "black"
    }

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
            property real aspectOutlivingView: view.aspect
            readonly property real roomWidth: parent?.width ?? 0
            readonly property real roomHeight: parent?.height ?? 0
            width: aspectOutlivingView > 0 ? Math.min(roomWidth, roomHeight * aspectOutlivingView) : roomWidth
            height: aspectOutlivingView > 0 ? width / aspectOutlivingView : roomHeight
            fillMode: aspectOutlivingView > 0 ? VideoOutput.Stretch : VideoOutput.PreserveAspectFit
            readonly property bool keepsLastFrameSinceQt69: "endOfStreamPolicy" in output
            Component.onCompleted: if (keepsLastFrameSinceQt69) output.endOfStreamPolicy = VideoOutput.KeepLastFrame
            visible: !view.adjusted && !(view.live && view._sourcesYetToPlay)
        }
        MultiEffect {
            id: effect
            anchors.fill: output
            source: view.adjusted ? output : null
            visible: view.adjusted && !(view.live && view._sourcesYetToPlay)
            brightness: view.brightness
            contrast: view.contrast
            saturation: view.saturation
        }
    }

    Loader {
        id: lastPicture
        readonly property bool wanted: view.live && view.liveCamera !== "" && (view.held || !view._flowing) && view.sources.length > 0
        property bool dropped: false
        property Item video: null
        property int taken: 0
        onWantedChanged: if (wanted) {
            dropped = view._flowed && !view.held
            const outputStillHasIt = output.keepsLastFrameSinceQt69 || view.held
            video = !view._flowed || !outputStillHasIt ? null : view.adjusted ? effect : output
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
            videoTime: view._lastFlowedAtSeconds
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

    Rectangle {
        id: messageBackdrop
        anchors.fill: frame
        visible: message.visible
        color: Qt.rgba(0, 0, 0, 0.6)
    }
    Kirigami.PlaceholderMessage {
        id: message
        anchors.centerIn: parent
        width: frame.width - Kirigami.Units.gridUnit * 4
        readonly property bool staysLost: view._failuresInARow > 2
        visible: view._error !== "" && (!lastPicture.wanted || view._codecMissing || staysLost)
        icon.name: view._codecMissing ? "data-warning" : view.live ? "network-disconnect" : "emblem-error"
        text: view._error
        helpfulAction: view.live ? null : retryAction
        Kirigami.Theme.colorSet: Kirigami.Theme.Complementary
        Kirigami.Theme.inherit: false
    }
    Kirigami.Action { id: retryAction; icon.name: "view-refresh"; text: qsTr("Try Again"); onTriggered: view.reload() }

    HoverHandler { id: hover }
    TapHandler {
        acceptedButtons: Qt.LeftButton
        onDoubleTapped: view.zoom > 1 ? view.zoomResetRequested() : view.fullscreenRequested()
        onTapped: if (!view.live) (view.playing ? media.pause() : media.play())
    }

    Loader {
        id: bar
        active: view.controlsVisible
        anchors { horizontalCenter: parent.horizontalCenter; bottom: frame.bottom }
        readonly property real roomForControls: Kirigami.Units.gridUnit * 24
        width: Math.min(parent.width, Math.max(frame.width, roomForControls))
        sourceComponent: Rectangle {
            implicitHeight: controls.implicitHeight + Kirigami.Units.smallSpacing * 2
            visible: view.sources.length > 0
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
}
