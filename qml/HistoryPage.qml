import QtQuick
import QtQuick.Controls as Controls
import QtQuick.Layouts
import org.kde.kirigami as Kirigami
import org.kde.kirigamiaddons.dateandtime as DateAndTime
import dev.johnmerchant.perch

// A camera's recordings for a day, on a timeline.
Kirigami.Page {
    id: page
    property string camera: App.cameras.length ? App.cameras[0] : ""
    /// Play from this moment when the page opens (Unix seconds), or 0.
    property real initialTime: 0
    property real dayStart: _midnight(initialTime > 0 ? initialTime : Date.now() / 1000)
    property real playStart: 0
    readonly property real window: 600 // seconds of recording per request

    property var motion: []
    property var reviews: []

    title: qsTr("History") + " · " + App.cameraName(camera)
    padding: 0

    function _midnight(ts) { const d = new Date(ts * 1000); d.setHours(0, 0, 0, 0); return d.getTime() / 1000 }

    function load() {
        motion = []; reviews = []
        if (!camera) return
        const range = { cameras: camera, after: dayStart, before: dayStart + 86400 }
        App.get("/api/review/activity/motion" + App.query(Object.assign({ scale: 300 }, range)), (ok, data) => {
            if (ok && Array.isArray(data)) motion = data
        })
        App.get("/api/review" + App.query(Object.assign({ limit: 1000 }, range)), (ok, data) => {
            if (ok && Array.isArray(data)) reviews = data
        })
    }
    function playFrom(t) {
        const now = Date.now() / 1000
        playStart = Math.min(t, now - 30)
    }
    function jump(direction) {
        // Next or previous review segment from the playing position.
        const pos = video.player.playbackState !== 0 ? video.wallClock : (playStart || dayStart)
        const sorted = reviews.slice().sort((a, b) => a.start_time - b.start_time)
        const target = direction > 0 ? sorted.find(r => r.start_time > pos + 1)
                                     : sorted.reverse().find(r => r.start_time < pos - 6)
        if (target) playFrom(target.start_time - 5)
    }

    function pickDate() {
        datePicker.active = true
        datePicker.item.open()
    }

    onCameraChanged: load()
    onDayStartChanged: load()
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
            enabled: page.playStart > 0
            onTriggered: applicationWindow().exportRange(page.camera, video.wallClock - 60, video.wallClock + 60)
        },
        Kirigami.Action {
            icon.name: "camera-web"
            text: qsTr("Live")
            onTriggered: applicationWindow().openCamera(page.camera)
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

        VideoView {
            id: video
            Layout.fillWidth: true
            Layout.fillHeight: true
            sources: page.playStart > 0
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
                visible: page.playStart === 0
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
                    Controls.ComboBox {
                        model: App.cameras.map(App.cameraName)
                        currentIndex: App.cameras.indexOf(page.camera)
                        onActivated: index => { page.camera = App.cameras[index]; page.playStart = 0 }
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
                        text: App.dateTime(video.wallClock)
                        font.features: { "tnum": 1 }
                    }
                }
                Timeline {
                    Layout.fillWidth: true
                    dayStart: page.dayStart
                    motion: page.motion
                    reviews: page.reviews
                    position: page.playStart > 0 ? video.wallClock : 0
                    onPicked: time => page.playFrom(time)
                }
            }
        }
    }
}
