pragma ComponentBehavior: Bound

import QtQuick
import QtQuick.Controls as Controls
import QtQuick.Layouts
import QtMultimedia
import org.kde.kirigami as Kirigami
import org.kde.kirigamiaddons.dateandtime as DateAndTime
import dev.johnmerchant.perch

// Recordings on a timeline, a lane for every camera: one camera playing,
// or all of them side by side at the same moment ("" for all). The
// timeline zooms from a day to minutes and pans across days; review items
// are cards on their camera's lane, and scrubbing a lane previews it.
Kirigami.Page {
    id: page
    property string camera: App.cameras.length > 1 ? "" : (App.cameras[0] || "")
    readonly property bool all: camera === "" && App.cameras.length > 1
    /// Play from this moment when the page opens (Unix seconds), or 0.
    property real initialTime: 0
    property real playStart: 0
    readonly property real window: 600 // seconds of recording per request
    /// The lanes: "small" (coloured spans), "medium" or "large" (cards).
    property string laneSize: App.settings.historyLanes
    readonly property real laneHeight: Kirigami.Units.gridUnit * (laneSize === "small" ? 1.6 : laneSize === "large" ? 6 : 3.5)
    property alias timelineView: tl

    /// What is shown and where (Rust): the window, ticks, cards, filters,
    /// the scrub preview and quiet stretches.
    TimelineView {
        id: tl
        laneWidth: axis.width
        cardWidth: page.laneSize === "small" ? 4 : (page.laneHeight - Kirigami.Units.smallSpacing) * 1.6
        version: App.client.version
        onSpanChanged: App.settings.historyZoom = tl.span
        onSkipToChanged: if (tl.skipTo > 0) page.playFrom(tl.skipTo, false)
    }

    // Every camera's review items over the days the window touches.
    FrigateRequest {
        id: reviewList
        auto: true
        path: "/api/review" + App.client.query({ limit: 2000, after: tl.rangeStart, before: tl.rangeEnd })
        onFinished: tl.setReviews(reviewList.ok ? reviewList.result : [])
    }
    // The frame being fetched for the scrub preview: shown once it is in.
    Image {
        visible: false
        source: tl.previewLoading
        asynchronous: true
        onStatusChanged: if (status === Image.Ready || status === Image.Error) tl.previewLoaded(status === Image.Ready)
    }

    /// The wall-clock time playing: the single video's, or the furthest
    /// along of the grid's (sampled, as Repeater items are not bindable).
    readonly property real clock: all ? gridPlayback.clock : video.wallClock
    readonly property bool playing: all ? gridPlayback.playing : video.playing
    onClockChanged: tl.follow(playStart > 0 ? clock : 0)
    /// The grid's tiles report here (Rust); it keeps the grid's clock and
    /// says when every camera is done with the stretch.
    GridPlayback {
        id: gridPlayback
        // Later, not inside the tile's report: moving on changes its sources.
        onDoneChanged: if (done) Qt.callLater(page.tileEnded)
    }
    onPlayStartChanged: gridPlayback.reset(playStart, tiles.count)
    /// The grid pauses and plays together: each tile follows this.
    signal gridPlay(bool play)

    // The desktop's own playback controls (see VideoView), here for
    // one camera or all, stretch after stretch.
    RecordingPlayer {
        id: recording
        /// The time playing, to 5 seconds: what it shows is looked up again
        /// only as this changes.
        readonly property real moment: Math.floor(page.clock / 5) * 5
        readonly property string shown: tl.happeningAt(moment, page.all ? "" : page.camera)
        /// Played to the end, with no more recorded yet.
        readonly property bool finished: !page.all && video.player.mediaStatus === MediaPlayer.EndOfMedia
                                         && page.playStart + page.window >= Date.now() / 1000 - 30
        open: App.settings.mediaControls && page.playStart > 0 && !finished && page.Window.visibility !== Window.Hidden
        playing: page.playing
        title: shown !== "" ? qsTr("%1 detected").arg(shown) : qsTr("Recording")
        subtitle: App.whereAndWhen(page.all ? qsTr("All Cameras") : App.client.cameraName(page.camera), moment)
        position: page.clock - page.playStart
        length: Math.min(page.window, Date.now() / 1000 - page.playStart)
        rate: App.settings.historySpeed
        canSkip: true
        onPlay: if (!page.playing) page.togglePlay()
        onPause: if (page.playing) page.togglePlay()
        onSkip: page.jump(recording.direction)
        onSeek: page.all ? page.playFrom(page.playStart + recording.target, false) : video.seekTo(recording.target)
        onRaise: App.window.showMain()
    }

    // Skip ahead over stretches where nothing shown happens.
    Timer {
        interval: 1000
        repeat: true
        running: App.settings.historySkipQuiet && page.playing
        onTriggered: tl.checkQuiet(page.clock, page.all ? "" : page.camera)
    }

    title: qsTr("History") + " · " + (all ? qsTr("All Cameras") : App.client.cameraName(camera))
    readonly property string windowTitle: title + " · " + App.day(tl.dayStart)
    padding: 0

    /// Watch one camera alone from where the grid is (or from `time`).
    function focusCamera(cam: string, time: real): void {
        const t = time || (playStart > 0 ? clock : 0)
        camera = cam
        if (t > 0) playFrom(t, true)
    }
    function togglePlay(): void {
        if (!all) { video.playing ? video.player.pause() : video.player.play(); return }
        gridPlay(!gridPlayback.playing)
    }
    // The grid moves on to the next stretch once every camera is done
    // with this one (one with no recordings ends at once).
    function tileEnded(): void {
        if (playStart === 0 || playStart + window >= Date.now() / 1000 - 30 || !gridPlayback.done) return
        playFrom(playStart + window, false)
    }
    /// Play from `t` (no later than just recorded), moving the timeline
    /// to `show` it; otherwise it pages along only if the playhead was in
    /// view.
    function playFrom(t: real, show: bool): void {
        playStart = show ? tl.reveal(t) : Math.min(t, Date.now() / 1000 - 30)
    }
    /// Play the next (1) or previous (-1) review item shown.
    function jump(direction: int): void {
        const start = tl.nextEvent(playStart > 0 ? clock : tl.start, direction, all ? "" : camera)
        if (start >= 0) playFrom(start - 5, true)
    }

    function pickDate(): void {
        datePicker.active = true
        const popup = datePicker.item as DateAndTime.DatePopup
        popup.open()
    }

    function reload(): void { reviewList.send() }
    Component.onCompleted: {
        tl.open(initialTime > 0 ? initialTime : Date.now() / 1000, App.settings.historyZoom)
        if (initialTime > 0) playFrom(initialTime - 5, true)
    }

    // Keys, while this page is in front.
    Shortcut { enabled: page.isCurrentPage; sequence: "Space"; onActivated: page.togglePlay() }
    Shortcut { enabled: page.isCurrentPage; sequence: ","; onActivated: page.jump(-1) }
    Shortcut { enabled: page.isCurrentPage; sequence: "."; onActivated: page.jump(1) }
    Shortcut { enabled: page.isCurrentPage; sequences: ["+", "="]; onActivated: tl.zoomBy(0.5) }
    Shortcut { enabled: page.isCurrentPage; sequence: "-"; onActivated: tl.zoomBy(2) }

    actions: [
        Kirigami.Action {
            icon.name: "go-previous"
            text: qsTr("Previous Day")
            displayHint: Kirigami.DisplayHint.IconOnly
            onTriggered: tl.shiftDays(-1)
        },
        Kirigami.Action {
            icon.name: "view-calendar-day"
            text: Qt.formatDate(new Date(tl.dayStart * 1000), Locale.ShortFormat)
            onTriggered: page.pickDate()
        },
        Kirigami.Action {
            icon.name: "go-next"
            text: qsTr("Next Day")
            displayHint: Kirigami.DisplayHint.IconOnly
            enabled: tl.dayStart + 86400 < Date.now() / 1000
            onTriggered: tl.shiftDays(1)
        },
        Kirigami.Action {
            icon.name: "document-export"
            text: qsTr("Export…")
            enabled: page.playStart > 0 && !page.all
            onTriggered: App.window.exportRange(page.camera, page.clock - 60, page.clock + 60)
        },
        Kirigami.Action {
            icon.name: "camera-web"
            text: qsTr("Live")
            onTriggered: page.all ? App.window.go("live") : App.window.openCamera(page.camera)
        }
    ]

    // No maximumDate: with one set, Kirigami Addons 1.16's calendar loops
    // forever trying to add months past it. Future days clamp to today.
    Loader {
        id: datePicker
        active: false
        sourceComponent: DateAndTime.DatePopup {
            value: new Date(tl.dayStart * 1000)
            onAccepted: tl.goToDay(App.client.localMidnight(value.getTime() / 1000))
        }
    }

    ColumnLayout {
        id: body
        anchors.fill: parent
        spacing: 0

        // All cameras at the same moment, muted; double-click one to watch
        // it alone.
        GridLayout {
            id: grid
            visible: page.all
            Layout.fillWidth: true
            Layout.fillHeight: true
            columns: Math.ceil(Math.sqrt(Math.max(1, App.cameras.length)))
            columnSpacing: 2
            rowSpacing: 2
            Repeater {
                id: tiles
                model: page.all ? App.cameras : []
                VideoView {
                    id: tile
                    required property string modelData
                    Layout.fillWidth: true
                    Layout.fillHeight: true
                    Layout.preferredWidth: 1
                    Layout.preferredHeight: 1
                    controlsVisible: false
                    muted: true
                    shape: App.client.cameraAspect(modelData)
                    unavailableText: qsTr("No recording here")
                    playbackRate: App.settings.historySpeed
                    fallbackImage: page.playStart > 0 ? "" : App.client.mediaUrl("/api/" + modelData + "/latest.webp?height=360")
                    sources: page.playStart > 0
                             ? App.client.recordingSources(modelData, page.playStart, Math.min(page.playStart + page.window, Date.now() / 1000))
                             : []
                    startTime: page.playStart
                    onFullscreenRequested: page.focusCamera(modelData, 0)
                    // What the grid needs to know, as it changes.
                    readonly property bool _showing: player.hasVideo && player.position > 0
                    readonly property bool _ended: player.mediaStatus === MediaPlayer.EndOfMedia
                    readonly property bool _idle: _error !== "" || !player.hasVideo
                    onWallClockChanged: gridPlayback.report(modelData, wallClock, _showing, playing, _ended, _idle)
                    on_ShowingChanged: gridPlayback.report(modelData, wallClock, _showing, playing, _ended, _idle)
                    onPlayingChanged: gridPlayback.report(modelData, wallClock, _showing, playing, _ended, _idle)
                    on_EndedChanged: gridPlayback.report(modelData, wallClock, _showing, playing, _ended, _idle)
                    on_IdleChanged: gridPlayback.report(modelData, wallClock, _showing, playing, _ended, _idle)
                    Connections {
                        target: page
                        function onGridPlay(play: bool): void {
                            if (tile.sources.length) play ? tile.player.play() : tile.player.pause()
                        }
                    }
                    Controls.Label {
                        anchors { left: tile.picture.left; top: tile.picture.top; margins: Kirigami.Units.smallSpacing }
                        text: App.client.cameraName(tile.modelData)
                        color: "white"
                        font.bold: true
                        style: Text.Outline
                        styleColor: "#80000000"
                    }
                    Controls.ToolButton {
                        anchors { right: tile.picture.right; top: tile.picture.top }
                        icon.name: "zoom-in"
                        icon.color: "white"
                        display: Controls.AbstractButton.IconOnly
                        text: qsTr("Watch %1 Alone").arg(App.client.cameraName(tile.modelData))
                        onClicked: page.focusCamera(tile.modelData, 0)
                        Controls.ToolTip.text: text
                        Controls.ToolTip.visible: hovered
                    }
                }
            }
        }

        VideoView {
            id: video
            visible: !page.all
            Layout.fillWidth: true
            Layout.fillHeight: true
            unavailableText: qsTr("No recording here")
            sources: page.playStart > 0 && !page.all
                     ? App.client.recordingSources(page.camera, page.playStart, Math.min(page.playStart + page.window, Date.now() / 1000))
                     : []
            startTime: page.playStart
            shape: App.client.cameraAspect(page.camera)
            onFullscreenRequested: App.window.fullscreen(sources, false, page.playStart, player.position, recording.title, page.camera)
            // The speed is remembered; the video's own button changes it too.
            onPlaybackRateChanged: App.settings.historySpeed = playbackRate
            Binding { target: video; property: "playbackRate"; value: App.settings.historySpeed }
            Connections {
                target: video.player
                function onMediaStatusChanged(): void {
                    // Carry on into the next stretch of recording.
                    if (video.player.mediaStatus === 6 /* EndOfMedia */ && page.playStart > 0
                            && page.playStart + page.window < Date.now() / 1000 - 30)
                        page.playFrom(page.playStart + page.window, false)
                }
            }
            Kirigami.PlaceholderMessage {
                anchors.centerIn: parent
                visible: page.playStart === 0 && !page.all
                width: parent.width - Kirigami.Units.gridUnit * 4
                icon.name: "view-history"
                text: qsTr("Pick a moment on the timeline")
                explanation: qsTr("Cards are alerts (red) and detections (orange); grey bars are motion. Hover a lane to preview it, scroll to move along it, and Ctrl+scroll to zoom.")
            }
        }

        Controls.ToolBar {
            id: footerBar
            Layout.fillWidth: true
            position: Controls.ToolBar.Footer
            contentItem: ColumnLayout {
                RowLayout {
                    // "All Cameras" first, when there is more than one.
                    Controls.ComboBox {
                        readonly property var keys: App.cameras.length > 1 ? [""].concat(App.cameras) : App.cameras
                        model: keys.map(k => k === "" ? qsTr("All Cameras") : App.client.cameraName(k))
                        currentIndex: keys.indexOf(page.camera)
                        onActivated: index => page.focusCamera(keys[index], 0)
                    }
                    Controls.ToolButton {
                        visible: page.all
                        enabled: page.playStart > 0
                        icon.name: page.playing ? "media-playback-pause" : "media-playback-start"
                        text: page.playing ? qsTr("Pause") : qsTr("Play")
                        display: Controls.AbstractButton.IconOnly
                        onClicked: page.togglePlay()
                        Controls.ToolTip.text: text + " " + qsTr("(Space)")
                        Controls.ToolTip.visible: hovered
                    }
                    Controls.ToolButton {
                        icon.name: "media-skip-backward"
                        text: qsTr("Previous event")
                        onClicked: page.jump(-1)
                        Controls.ToolTip.text: qsTr("Play the previous alert or detection shown (,)")
                        Controls.ToolTip.visible: hovered
                    }
                    Controls.ToolButton {
                        icon.name: "media-skip-forward"
                        text: qsTr("Next event")
                        onClicked: page.jump(1)
                        Controls.ToolTip.text: qsTr("Play the next alert or detection shown (.)")
                        Controls.ToolTip.visible: hovered
                    }
                    Controls.ToolButton {
                        icon.name: "speedometer"
                        text: qsTr("%1×").arg(App.settings.historySpeed)
                        onClicked: speedMenu.popup()
                        Controls.ToolTip.text: qsTr("Playback speed")
                        Controls.ToolTip.visible: hovered
                        Controls.Menu {
                            id: speedMenu
                            Controls.MenuItem { text: "0.5×"; icon.name: App.settings.historySpeed === 0.5 ? "checkmark" : ""; onTriggered: App.settings.historySpeed = 0.5 }
                            Controls.MenuItem { text: "1×"; icon.name: App.settings.historySpeed === 1 ? "checkmark" : ""; onTriggered: App.settings.historySpeed = 1 }
                            Controls.MenuItem { text: "2×"; icon.name: App.settings.historySpeed === 2 ? "checkmark" : ""; onTriggered: App.settings.historySpeed = 2 }
                            Controls.MenuItem { text: "4×"; icon.name: App.settings.historySpeed === 4 ? "checkmark" : ""; onTriggered: App.settings.historySpeed = 4 }
                            Controls.MenuItem { text: "8×"; icon.name: App.settings.historySpeed === 8 ? "checkmark" : ""; onTriggered: App.settings.historySpeed = 8 }
                        }
                    }
                    Controls.ToolButton {
                        icon.name: "media-seek-forward"
                        text: qsTr("Skip Quiet")
                        checkable: true
                        checked: App.settings.historySkipQuiet
                        onToggled: App.settings.historySkipQuiet = checked
                        Controls.ToolTip.text: qsTr("While playing, skip ahead over stretches with no motion, alerts or detections shown")
                        Controls.ToolTip.visible: hovered
                    }
                    Item { Layout.fillWidth: true }
                    Controls.Label {
                        visible: page.playStart > 0
                        text: App.dateTime(page.clock)
                        font.features: { "tnum": 1 }
                    }
                }
                RowLayout {
                    // Zoom: the window's width.
                    Controls.ToolButton {
                        text: qsTr("1 h")
                        down: pressed || Math.abs(tl.span - 3600) < 1
                        onClicked: tl.zoomTo(3600)
                        Controls.ToolTip.text: qsTr("Show an hour. Ctrl+scroll or + and − zoom; scroll moves along.")
                        Controls.ToolTip.visible: hovered
                    }
                    Controls.ToolButton {
                        text: qsTr("4 h")
                        down: pressed || Math.abs(tl.span - 14400) < 1
                        onClicked: tl.zoomTo(14400)
                        Controls.ToolTip.text: qsTr("Show four hours. Ctrl+scroll or + and − zoom; scroll moves along.")
                        Controls.ToolTip.visible: hovered
                    }
                    Controls.ToolButton {
                        text: qsTr("8 h")
                        down: pressed || Math.abs(tl.span - 28800) < 1
                        onClicked: tl.zoomTo(28800)
                        Controls.ToolTip.text: qsTr("Show eight hours. Ctrl+scroll or + and − zoom; scroll moves along.")
                        Controls.ToolTip.visible: hovered
                    }
                    Controls.ToolButton {
                        text: qsTr("24 h")
                        down: pressed || tl.span >= 86400
                        onClicked: tl.zoomTo(86400)
                        Controls.ToolTip.text: qsTr("Show the whole day. Ctrl+scroll or + and − zoom; scroll moves along.")
                        Controls.ToolTip.visible: hovered
                    }
                    Kirigami.Separator { Layout.fillHeight: true }
                    // Lane size.
                    Controls.ToolButton {
                        text: qsTr("S")
                        down: pressed || page.laneSize === "small"
                        onClicked: { page.laneSize = "small"; App.settings.historyLanes = "small" }
                        Controls.ToolTip.text: qsTr("Small lanes: coloured spans")
                        Controls.ToolTip.visible: hovered
                    }
                    Controls.ToolButton {
                        text: qsTr("M")
                        down: pressed || page.laneSize === "medium"
                        onClicked: { page.laneSize = "medium"; App.settings.historyLanes = "medium" }
                        Controls.ToolTip.text: qsTr("Medium lanes: cards with thumbnails")
                        Controls.ToolTip.visible: hovered
                    }
                    Controls.ToolButton {
                        text: qsTr("L")
                        down: pressed || page.laneSize === "large"
                        onClicked: { page.laneSize = "large"; App.settings.historyLanes = "large" }
                        Controls.ToolTip.text: qsTr("Large lanes: bigger thumbnails")
                        Controls.ToolTip.visible: hovered
                    }
                    Kirigami.Separator { Layout.fillHeight: true }
                    // What is shown; the counts are for the window.
                    Kirigami.Chip {
                        text: qsTr("Alerts (%1)").arg(tl.alertCount)
                        icon.name: "data-warning"
                        icon.color: Kirigami.Theme.negativeTextColor
                        closable: false
                        checkable: true
                        checked: tl.showAlerts
                        onToggled: tl.showAlerts = checked
                    }
                    Kirigami.Chip {
                        text: qsTr("Detections (%1)").arg(tl.detectionCount)
                        icon.name: "view-visible"
                        icon.color: Kirigami.Theme.neutralTextColor
                        closable: false
                        checkable: true
                        checked: tl.showDetections
                        onToggled: tl.showDetections = checked
                    }
                    Kirigami.Chip {
                        text: qsTr("Motion")
                        icon.name: "games-difficult"
                        closable: false
                        checkable: true
                        checked: tl.showMotion
                        onToggled: tl.showMotion = checked
                    }
                    Item { Layout.fillWidth: true }
                }
                // A lane per camera, the times under the last. Picking a
                // moment on one camera's lane watches that camera from
                // there, unless all are playing together.
                Controls.ScrollView {
                    Layout.fillWidth: true
                    Layout.preferredHeight: Math.min(lanes.implicitHeight, page.height * 0.45)
                    contentWidth: availableWidth
                    Item {
                        id: lanes
                        width: parent.width
                        implicitHeight: rows.implicitHeight
                        readonly property real labelWidth: App.cameras.length > 1 ? Kirigami.Units.gridUnit * 7 + Kirigami.Units.smallSpacing : 0
                        ColumnLayout {
                            id: rows
                            width: parent.width
                            spacing: 2
                            Repeater {
                                model: App.cameras
                                RowLayout {
                                    id: row
                                    required property string modelData
                                    Layout.fillWidth: true
                                    spacing: Kirigami.Units.smallSpacing
                                    Controls.Label {
                                        Layout.preferredWidth: Kirigami.Units.gridUnit * 7
                                        Layout.alignment: Qt.AlignTop
                                        Layout.topMargin: Kirigami.Units.smallSpacing
                                        visible: App.cameras.length > 1
                                        text: App.client.cameraName(row.modelData)
                                        elide: Text.ElideRight
                                        font.bold: row.modelData === page.camera
                                        TapHandler { onTapped: page.focusCamera(row.modelData, 0) }
                                        HoverHandler { cursorShape: Qt.PointingHandCursor }
                                    }
                                    Timeline {
                                        Layout.fillWidth: true
                                        Layout.preferredHeight: page.laneHeight
                                        timeline: tl
                                        camera: row.modelData
                                        size: page.laneSize
                                        highlighted: !page.all && row.modelData === page.camera && App.cameras.length > 1
                                        onPicked: time => page.all ? page.playFrom(time, true) : page.focusCamera(row.modelData, time)
                                    }
                                }
                            }
                        }
                        // The ticks down the lanes, and the playhead.
                        TimelineAxis {
                            id: axis
                            x: lanes.labelWidth
                            width: lanes.width - x
                            height: lanes.height
                            timeline: tl
                            position: page.playStart > 0 ? page.clock : 0
                        }
                    }
                }
                // The times, under the lanes however they scroll.
                TimelineAxis {
                    Layout.fillWidth: true
                    Layout.leftMargin: lanes.labelWidth
                    Layout.preferredHeight: Kirigami.Units.gridUnit * 1.2
                    timeline: tl
                    labels: true
                }
            }
        }
    }

    // The recorded frame under the pointer while it scrubs a lane: over the
    // video just above the toolbar, beside the pointer, so it hides neither
    // the controls nor the lanes. Two pictures take turns: the last frame
    // stays until the next has loaded, so it never blanks or spins.
    Kirigami.ShadowedRectangle {
        id: scrubPreview
        property bool aFront: true
        readonly property Image front: aFront ? previewA : previewB
        readonly property url frame: tl.previewShown
        onFrameChanged: if (frame.toString() !== "") (aFront ? previewB : previewA).source = frame
        visible: tl.previewCamera !== "" && tl.previewTime > 0 && frame.toString() !== ""
                 && front.status === Image.Ready
        readonly property real shape: App.client.cameraAspect(tl.previewCamera) || 16 / 9
        width: Kirigami.Units.gridUnit * 12
        height: picture.height + caption.implicitHeight + Kirigami.Units.smallSpacing * 3
        x: Math.max(0, Math.min(body.width - width,
            axis.mapToItem(body, 0, 0).x + (tl.previewTime - tl.start) * tl.scale - width / 2))
        y: footerBar.y - height - Kirigami.Units.smallSpacing
        z: 1
        radius: Kirigami.Units.cornerRadius
        color: Kirigami.Theme.backgroundColor
        shadow.size: Kirigami.Units.largeSpacing
        shadow.color: Qt.rgba(0, 0, 0, 0.3)
        Rectangle {
            id: picture
            x: Kirigami.Units.smallSpacing; y: x
            width: parent.width - x * 2
            height: Math.min(width / scrubPreview.shape, width)
            color: "black"
            Image {
                id: previewA
                anchors.fill: parent
                fillMode: Image.PreserveAspectFit
                asynchronous: true
                visible: scrubPreview.aFront
                onStatusChanged: if (status === Image.Ready && !scrubPreview.aFront) scrubPreview.aFront = true
            }
            Image {
                id: previewB
                anchors.fill: parent
                fillMode: Image.PreserveAspectFit
                asynchronous: true
                visible: !scrubPreview.aFront
                onStatusChanged: if (status === Image.Ready && scrubPreview.aFront) scrubPreview.aFront = false
            }
        }
        Controls.Label {
            id: caption
            anchors { left: picture.left; right: picture.right; top: picture.bottom; topMargin: Kirigami.Units.smallSpacing }
            text: App.client.cameraName(tl.previewCamera) + " · " + App.time(tl.previewTime)
            elide: Text.ElideRight
            font: Kirigami.Theme.smallFont
        }
    }
}
