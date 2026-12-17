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
    property real dayStart: _midnight(initialTime > 0 ? initialTime : Date.now() / 1000)
    property real playStart: 0
    readonly property real window: 600 // seconds of recording per request

    property var motion: ({})   // camera → [{start_time, motion}]
    property var reviews: []     // every camera's
    function reviewsOf(cam) { return reviews.filter(r => r.camera === cam) }
    readonly property var shownReviews: all ? reviews : reviewsOf(camera)

    /// The wall-clock time playing: the single video's, or the furthest
    /// along of the grid's (sampled, as Repeater items are not bindable).
    property real gridClock: 0
    readonly property real clock: all ? gridClock : video.wallClock
    readonly property bool playing: all ? gridPlaying : video.playing
    property bool gridPlaying: false
    Timer {
        interval: 250
        repeat: true
        running: page.all && page.playStart > 0
        onTriggered: {
            let t = 0, any = false
            for (let i = 0; i < tiles.count; i++) {
                const v = tiles.itemAt(i)
                if (!v) continue
                if (v.player.hasVideo && v.player.position > 0) t = Math.max(t, v.wallClock)
                any = any || v.playing
            }
            page.gridClock = t || page.playStart
            page.gridPlaying = any
        }
    }

    title: qsTr("History") + " · " + (all ? qsTr("All Cameras") : App.cameraName(camera))
    padding: 0

    function _midnight(ts) { const d = new Date(ts * 1000); d.setHours(0, 0, 0, 0); return d.getTime() / 1000 }

    // Every camera's motion and reviews, for the stacked timelines.
    function load() {
        motion = ({}); reviews = []
        const range = { after: dayStart, before: dayStart + 86400 }
        const day = dayStart
        for (const cam of App.cameras) {
            App.get("/api/review/activity/motion" + App.query(Object.assign({ scale: 300, cameras: cam }, range)), (ok, data) => {
                if (!ok || !Array.isArray(data) || day !== page.dayStart) return
                const m = Object.assign({}, page.motion); m[cam] = data; page.motion = m
            })
        }
        App.get("/api/review" + App.query(Object.assign({ limit: 2000 }, range)), (ok, data) => {
            if (ok && Array.isArray(data) && day === page.dayStart) reviews = data
        })
    }
    /// Watch one camera alone from where the grid is (or from `time`).
    function focusCamera(cam, time) {
        const t = time || (playStart > 0 ? clock : 0)
        camera = cam
        if (t > 0) playFrom(t)
    }
    function togglePlay() {
        if (!all) { video.playing ? video.player.pause() : video.player.play(); return }
        const pause = gridPlaying
        for (let i = 0; i < tiles.count; i++) {
            const v = tiles.itemAt(i)
            if (v && v.sources.length) pause ? v.player.pause() : v.player.play()
        }
    }
    // The grid moves on to the next stretch once every camera is done
    // with this one (one with no recordings ends at once).
    function tileEnded() {
        if (playStart === 0 || playStart + window >= Date.now() / 1000 - 30) return
        for (let i = 0; i < tiles.count; i++) {
            const v = tiles.itemAt(i)
            if (v && v.player.mediaStatus !== MediaPlayer.EndOfMedia && v._error === "" && v.player.hasVideo)
                return
        }
        playFrom(playStart + window)
    }
    function playFrom(t) {
        const now = Date.now() / 1000
        playStart = Math.min(t, now - 30)
    }
    function jump(direction) {
        // Next or previous review segment from the playing position.
        const pos = playStart > 0 ? clock : dayStart
        const sorted = shownReviews.slice().sort((a, b) => a.start_time - b.start_time)
        const target = direction > 0 ? sorted.find(r => r.start_time > pos + 1)
                                     : sorted.reverse().find(r => r.start_time < pos - 6)
        if (target) playFrom(target.start_time - 5)
    }

    function pickDate() {
        datePicker.active = true
        datePicker.item.open()
    }

    onDayStartChanged: load()
    Connections {
        target: App
        function onCamerasChanged() { page.load() }
    }
    Component.onCompleted: {
        load()
        if (initialTime > 0) playFrom(initialTime - 5)
    }

    actions: [
        Kirigami.Action {
            icon.name: "go-previous"
            text: qsTr("Previous Day")
            displayHint: Kirigami.DisplayHint.IconOnly
            onTriggered: page.dayStart = page._midnight(page.dayStart - 43200)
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
            onTriggered: page.dayStart = page._midnight(page.dayStart + 129600)
        },
        Kirigami.Action {
            icon.name: "document-export"
            text: qsTr("Export…")
            enabled: page.playStart > 0 && !page.all
            onTriggered: applicationWindow().exportRange(page.camera, page.clock - 60, page.clock + 60)
        },
        Kirigami.Action {
            icon.name: "camera-web"
            text: qsTr("Live")
            onTriggered: page.all ? applicationWindow().go("live") : applicationWindow().openCamera(page.camera)
        }
    ]

    // No maximumDate: with one set, Kirigami Addons 1.16's calendar loops
    // forever trying to add months past it. Future days clamp to today.
    Loader {
        id: datePicker
        active: false
        sourceComponent: DateAndTime.DatePopup {
            value: new Date(page.dayStart * 1000)
            onAccepted: page.dayStart = page._midnight(Math.min(value.getTime() / 1000, Date.now() / 1000))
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
                    fallbackImage: page.playStart > 0 ? "" : App.media("/api/" + modelData + "/latest.webp?height=360")
                    sources: page.playStart > 0
                             ? App.recordingSources(modelData, page.playStart, Math.min(page.playStart + page.window, Date.now() / 1000))
                             : []
                    startTime: page.playStart
                    onFullscreenRequested: page.focusCamera(modelData)
                    Connections {
                        target: tile.player
                        function onMediaStatusChanged() {
                            if (tile.player.mediaStatus === MediaPlayer.EndOfMedia) page.tileEnded()
                        }
                    }
                    Controls.Label {
                        anchors { left: parent.left; top: parent.top; margins: Kirigami.Units.smallSpacing }
                        text: App.cameraName(tile.modelData)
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
                        text: qsTr("Watch %1 Alone").arg(App.cameraName(tile.modelData))
                        onClicked: page.focusCamera(tile.modelData)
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
                     ? App.recordingSources(page.camera, page.playStart, Math.min(page.playStart + page.window, Date.now() / 1000))
                     : []
            startTime: page.playStart
            onFullscreenRequested: applicationWindow().fullscreen(sources, false, page.playStart, player.position)
            Connections {
                target: video.player
                function onMediaStatusChanged() {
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
                        model: keys.map(k => k === "" ? qsTr("All Cameras") : App.cameraName(k))
                        currentIndex: keys.indexOf(page.camera)
                        onActivated: index => page.focusCamera(keys[index])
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
                                    text: App.cameraName(row.modelData)
                                    elide: Text.ElideRight
                                    font.bold: row.modelData === page.camera
                                    TapHandler { onTapped: page.focusCamera(row.modelData) }
                                    HoverHandler { cursorShape: Qt.PointingHandCursor }
                                }
                                Timeline {
                                    Layout.fillWidth: true
                                    // One camera: the full-height line with its hours.
                                    axis: App.cameras.length === 1
                                    Layout.preferredHeight: axis ? implicitHeight : Kirigami.Units.gridUnit * 2
                                    highlighted: !page.all && row.modelData === page.camera && App.cameras.length > 1
                                    dayStart: page.dayStart
                                    motion: page.motion[row.modelData] || []
                                    reviews: page.reviewsOf(row.modelData)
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
