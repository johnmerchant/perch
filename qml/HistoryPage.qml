pragma ComponentBehavior: Bound

import QtQuick
import QtQuick.Controls as Controls
import QtQuick.Layouts
import QtMultimedia
import org.kde.kirigami as Kirigami
import org.kde.kirigamiaddons.dateandtime as DateAndTime
import dev.johnmerchant.perch

// A day's recordings, with a timeline for every camera: one camera playing,
// or all of them side by side at the same moment ("" for all).
Kirigami.Page {
    id: page
    property string camera: App.cameras.length > 1 ? "" : (App.cameras[0] || "")
    readonly property bool all: camera === "" && App.cameras.length > 1
    /// Play from this moment when the page opens (Unix seconds), or 0.
    property real initialTime: 0
    property real dayStart: App.client.localMidnight(initialTime > 0 ? initialTime : Date.now() / 1000)
    property real playStart: 0
    readonly property real window: 600 // seconds of recording per request

    // Every camera's reviews that day; each timeline asks for its motion.
    readonly property var reviews: reviewList.ok ? reviewList.result : []
    readonly property var shownReviews: all ? reviews : App.client.filterBy(reviews, "camera", camera)
    FrigateRequest {
        id: reviewList
        auto: true
        path: "/api/review" + App.client.query({ limit: 2000, after: page.dayStart, before: page.dayStart + 86400 })
    }

    /// The wall-clock time playing: the single video's, or the furthest
    /// along of the grid's (sampled, as Repeater items are not bindable).
    readonly property real clock: all ? gridPlayback.clock : video.wallClock
    readonly property bool playing: all ? gridPlayback.playing : video.playing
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

    title: qsTr("History") + " · " + (all ? qsTr("All Cameras") : App.client.cameraName(camera))
    padding: 0

    /// Watch one camera alone from where the grid is (or from `time`).
    function focusCamera(cam: string, time: real): void {
        const t = time || (playStart > 0 ? clock : 0)
        camera = cam
        if (t > 0) playFrom(t)
    }
    function togglePlay(): void {
        if (!all) { video.playing ? video.player.pause() : video.player.play(); return }
        gridPlay(!gridPlayback.playing)
    }
    // The grid moves on to the next stretch once every camera is done
    // with this one (one with no recordings ends at once).
    function tileEnded(): void {
        if (playStart === 0 || playStart + window >= Date.now() / 1000 - 30 || !gridPlayback.done) return
        playFrom(playStart + window)
    }
    function playFrom(t: real): void {
        playStart = Math.min(t, Date.now() / 1000 - 30)
    }
    /// Play the next (1) or previous (-1) review item from where it is.
    function jump(direction: int): void {
        const start = App.client.nextReviewStart(shownReviews, playStart > 0 ? clock : dayStart, direction)
        if (start >= 0) playFrom(start - 5)
    }

    function pickDate(): void {
        datePicker.active = true
        const popup = datePicker.item as DateAndTime.DatePopup
        popup.open()
    }

    function reload(): void { reviewList.send() }
    Component.onCompleted: if (initialTime > 0) playFrom(initialTime - 5)

    actions: [
        Kirigami.Action {
            icon.name: "go-previous"
            text: qsTr("Previous Day")
            displayHint: Kirigami.DisplayHint.IconOnly
            onTriggered: page.dayStart = App.client.localMidnight(page.dayStart - 43200)
        },
        Kirigami.Action {
            icon.name: "view-calendar-day"
            text: Qt.formatDate(new Date(page.dayStart * 1000), Locale.ShortFormat)
            onTriggered: page.pickDate()
        },
        Kirigami.Action {
            icon.name: "go-next"
            text: qsTr("Next Day")
            displayHint: Kirigami.DisplayHint.IconOnly
            enabled: page.dayStart + 86400 < Date.now() / 1000
            onTriggered: page.dayStart = App.client.localMidnight(page.dayStart + 129600)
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
            value: new Date(page.dayStart * 1000)
            onAccepted: page.dayStart = App.client.localMidnight(Math.min(value.getTime() / 1000, Date.now() / 1000))
        }
    }

    ColumnLayout {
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
                        anchors { left: parent.left; top: parent.top; margins: Kirigami.Units.smallSpacing }
                        text: App.client.cameraName(tile.modelData)
                        color: "white"
                        font.bold: true
                        style: Text.Outline
                        styleColor: "#80000000"
                    }
                    Controls.ToolButton {
                        anchors { right: parent.right; top: parent.top }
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
            sources: page.playStart > 0 && !page.all
                     ? App.client.recordingSources(page.camera, page.playStart, Math.min(page.playStart + page.window, Date.now() / 1000))
                     : []
            startTime: page.playStart
            onFullscreenRequested: App.window.fullscreen(sources, false, page.playStart, player.position)
            Connections {
                target: video.player
                function onMediaStatusChanged(): void {
                    // Carry on into the next stretch of recording.
                    if (video.player.mediaStatus === 6 /* EndOfMedia */ && page.playStart > 0
                            && page.playStart + page.window < Date.now() / 1000 - 30)
                        page.playFrom(page.playStart + page.window)
                }
            }
            Kirigami.PlaceholderMessage {
                anchors.centerIn: parent
                visible: page.playStart === 0 && !page.all
                width: parent.width - Kirigami.Units.gridUnit * 4
                icon.name: "view-history"
                text: qsTr("Pick a moment on the timeline")
                explanation: qsTr("Coloured marks are alerts and detections; grey bars are motion.")
                Kirigami.Theme.colorSet: Kirigami.Theme.Complementary
                Kirigami.Theme.inherit: false
            }
        }

        Controls.ToolBar {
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
                        Controls.ToolTip.text: text
                        Controls.ToolTip.visible: hovered
                    }
                    Controls.ToolButton {
                        icon.name: "media-skip-backward"
                        text: qsTr("Previous event")
                        onClicked: page.jump(-1)
                    }
                    Controls.ToolButton {
                        icon.name: "media-skip-forward"
                        text: qsTr("Next event")
                        onClicked: page.jump(1)
                    }
                    Item { Layout.fillWidth: true }
                    Controls.Label {
                        visible: page.playStart > 0
                        text: App.dateTime(page.clock)
                        font.features: { "tnum": 1 }
                    }
                }
                // A line per camera, the hours under the last. Picking a
                // moment on one camera's line watches that camera from
                // there, unless all are playing together.
                Controls.ScrollView {
                    Layout.fillWidth: true
                    Layout.preferredHeight: Math.min(rows.implicitHeight, page.height * 0.4)
                    contentWidth: availableWidth
                    ColumnLayout {
                        id: rows
                        width: parent.width
                        spacing: 2
                        Repeater {
                            model: App.cameras
                            RowLayout {
                                id: row
                                required property string modelData
                                required property int index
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
                                    // One camera: the full-height line with its hours.
                                    axis: App.cameras.length === 1
                                    Layout.preferredHeight: axis ? implicitHeight : Kirigami.Units.gridUnit * 2
                                    highlighted: !page.all && row.modelData === page.camera && App.cameras.length > 1
                                    dayStart: page.dayStart
                                    motion: motionList.ok ? motionList.result : []
                                    reviews: App.client.filterBy(page.reviews, "camera", row.modelData)
                                    FrigateRequest {
                                        id: motionList
                                        auto: true
                                        path: "/api/review/activity/motion" + App.client.query({
                                            scale: 300, cameras: row.modelData, after: page.dayStart, before: page.dayStart + 86400 })
                                    }
                                    position: page.playStart > 0 ? page.clock : 0
                                    onPicked: time => page.all ? page.playFrom(time) : page.focusCamera(row.modelData, time)
                                }
                            }
                        }
                        // The hours, under every camera's line.
                        RowLayout {
                            visible: App.cameras.length > 1
                            Layout.fillWidth: true
                            spacing: Kirigami.Units.smallSpacing
                            Item { Layout.preferredWidth: Kirigami.Units.gridUnit * 7 }
                            Timeline {
                                Layout.fillWidth: true
                                Layout.preferredHeight: Kirigami.Units.gridUnit
                                background: false
                                dayStart: page.dayStart
                                position: page.playStart > 0 ? page.clock : 0
                                onPicked: time => page.all ? page.playFrom(time) : page.focusCamera(page.camera, time)
                            }
                        }
                    }
                }
            }
        }
    }
}
