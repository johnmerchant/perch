pragma Singleton

import QtQuick
import QtMultimedia
import dev.johnmerchant.perch

// What pages share: the settings and the connection to Frigate. What Perch
// makes of Frigate (cameras, labels, camera state, review counts, names and
// paths) is worked out in Rust, by `client`; these are shortcuts to it.
// See docs/qml.md.
QtObject {
    id: app

    readonly property AppSettings settings: AppSettings {}

    /// The main window, for pages to navigate with (openCamera, share,
    /// saveFile and the like): typed, unlike Kirigami's App.window.
    property Main window

    readonly property FrigateClient client: FrigateClient {
        serverUrl: app.settings.serverUrl
        username: app.settings.username
        notifyAlerts: app.settings.notifyAlerts
        notifyDetections: app.settings.notifyDetections
        mutedCameras: app.settings.mutedCameras
        motionText: qsTr("Motion")
        onConnectedChanged: if (connected) app.remember()
        onErrorRaised: message => app.errorRaised(message)
    }

    /// The Live grid's groups and arrangement, and each camera's latest
    /// activity, status and picture adjustments.
    readonly property LiveWall live: LiveWall {
        configJson: app.client.configJson
        connected: app.client.connected
        stats: app.client.stats
        cameraState: app.client.cameraState
        recentReviews: app.client.recentReviews
        motionText: qsTr("Motion")
        group: app.settings.liveGroup
        columns: app.settings.liveColumns
        layout: app.settings.liveLayout
        onLayoutChanged: app.settings.liveLayout = app.live.layout
    }
    /// The last seconds of some cameras' video, kept on this computer.
    readonly property PreRoll preRoll: PreRoll {
        configJson: app.client.configJson
        cameras: app.settings.preRollCameras
        seconds: app.settings.preRollSeconds
        full: app.settings.preRollFull
        detections: app.settings.notifyDetections
        active: app.settings.preRoll && app.client.connected
        held: app.preRollSaver.saving
        onSaved: saveError === "" ? app.noticeRaised(qsTr("Saved %1").arg(app.client.fileName(savedTo)))
            : app.errorRaised(qsTr("Could not save: %1").arg(saveError))
    }
    /// Holds it off on battery or a metered network.
    readonly property PowerSaver preRollSaver: PowerSaver {
        onPower: app.settings.preRoll && !app.settings.preRollAlways
        onMetered: app.settings.preRoll && !app.settings.preRollAlways
    }
    /// Holds back the grid's live video on battery or a metered network.
    readonly property PowerSaver saver: PowerSaver {
        onPower: app.settings.saveOnBattery
        onMetered: app.settings.saveOnMetered
    }
    /// What the grid shows now: live video, and otherwise how often the
    /// snapshots refresh.
    readonly property bool gridVideo: settings.gridVideo && !saver.saving
    readonly property int snapshotInterval: saver.saving ? Math.max(settings.snapshotInterval, settings.savingInterval) : settings.snapshotInterval
    /// Why there are snapshots where the user chose video, or "".
    readonly property string videoHeld: !settings.gridVideo || !saver.saving ? ""
        : saver.reason === "battery" ? qsTr("On battery")
        : saver.reason === "powersaver" ? qsTr("Power Saver mode")
        : qsTr("Metered network")

    /// A camera in a window of its own: `createObject(App.client, { camera })`
    /// (owned by the client, so the garbage collector leaves it).
    readonly property Component cameraWindow: Component { CameraWindow {} }

    /// Runs the user's rules for acting on alerts, while turned on.
    readonly property AlertActions actions: AlertActions {
        rules: app.settings.alertRules
        active: app.settings.alertActions
    }
    /// Saves clips of alerts to a folder here, while turned on.
    readonly property LocalCopies copies: LocalCopies {
        active: app.settings.localCopies
        folder: app.settings.copiesFolder
        detections: app.settings.copiesDetections
        skipCameras: app.settings.copiesSkipCameras
        skipLabels: app.settings.copiesSkipLabels
        days: app.settings.copiesDays
        limitGb: app.settings.copiesLimitGb
        spareMetered: app.settings.copiesSpareMetered
    }

    /// Whether there is a newer Perch: asked at the start, then daily (each
    /// hour it sees whether a day has passed).
    readonly property UpdateCheck updates: UpdateCheck {}
    readonly property Timer updateTimer: Timer {
        interval: 3600000
        repeat: true
        triggeredOnStart: true
        running: app.settings.updateCheck
        onTriggered: app.updates.check()
    }

    /// The video codecs this system's FFmpeg decodes. Fedora's and
    /// openSUSE's own builds leave H.264 and H.265 out.
    property mediaFormat videoFormat
    property list<int> videoDecoders
    Component.onCompleted: {
        videoDecoders = videoFormat.supportedVideoCodecs(MediaFormat.Decode)
        client.setVideoCodecs(decodesH264, decodesH265)
    }
    readonly property bool decodesH264: videoDecoders.includes(MediaFormat.VideoCodec.H264)
    readonly property bool decodesH265: videoDecoders.includes(MediaFormat.VideoCodec.H265)
    /// What to tell the user when a codec is missing, or "".
    readonly property string codecHelp: decodesH264 && decodesH265 ? ""
        : qsTr("This system can't play %1 video. Install the full FFmpeg (from RPM Fusion on Fedora, or Packman on openSUSE), or use Perch's Flatpak.")
            .arg(!decodesH264 && !decodesH265 ? qsTr("H.264 or H.265") : !decodesH264 ? "H.264" : "H.265")

    /// Keep the server and user that connected, for next time.
    function remember(): void {
        settings.serverUrl = client.serverUrl
        settings.username = client.username
    }

    /// Something failed, or happened, that the user should know about.
    signal errorRaised(string message)
    signal noticeRaised(string message)

    readonly property bool connected: client.connected
    // As JS arrays: tools see a QStringList as opaque.
    readonly property list<string> cameras: Array.from(client.cameras)
    readonly property list<string> labels: Array.from(client.labels)
    readonly property list<string> liveGroups: Array.from(live.groups)
    readonly property list<string> liveCameras: Array.from(live.members)
    readonly property bool chatAvailable: client.chatAvailable
    readonly property bool descriptionsAvailable: client.descriptionsAvailable
    readonly property bool semanticSearch: client.semanticSearch
    readonly property int unreviewedAlerts: client.unreviewedAlerts
    readonly property int unreviewedDetections: client.unreviewedDetections

    /// KDE's Purpose framework (the Share menu) is installed: Perch runs
    /// without it, minus sharing.
    readonly property bool shareAvailable: {
        try {
            Qt.createQmlObject("import org.kde.purpose; import QtQml; QtObject {}", app).destroy()
            return true
        } catch (e) {
            return false
        }
    }
    /// The Ask conversation, and the tracked object to ask about next.
    readonly property FrigateChat chat: FrigateChat {}

    // ---- Formatting ---------------------------------------------------------
    // In the user's language and locale, so here rather than in Rust.

    function time(ts: real): string {
        return Qt.formatTime(new Date(ts * 1000), Qt.locale().timeFormat(Locale.ShortFormat))
    }
    function dateTime(ts: real): string {
        return new Date(ts * 1000).toLocaleString(Qt.locale(), Locale.ShortFormat)
    }
    function day(ts: real): string {
        const days = client.daysAgo(ts)
        return days === 0 ? qsTr("Today") : days === 1 ? qsTr("Yesterday")
            : new Date(ts * 1000).toLocaleDateString(Qt.locale(), Locale.LongFormat)
    }
    function duration(seconds: real): string {
        const s = Math.round(seconds)
        return seconds < 0 || isNaN(seconds) ? qsTr("ongoing")
            : s < 60 ? qsTr("%1 s").arg(s)
            : s < 3600 ? qsTr("%1 min %2 s").arg(Math.floor(s / 60)).arg(s % 60)
            : qsTr("%1 h %2 min").arg(Math.floor(s / 3600)).arg(Math.floor(s % 3600 / 60))
    }
    function ago(ts: real): string {
        const s = Date.now() / 1000 - ts
        return s < 60 ? qsTr("just now")
            : s < 3600 ? qsTr("%1 min ago").arg(Math.floor(s / 60))
            : s < 86400 ? qsTr("%1 h ago").arg(Math.floor(s / 3600))
            : s < 2592000 ? qsTr("%1 d ago").arg(Math.floor(s / 86400))
            : dateTime(ts)
    }
    /// "Front Door · 14:05", with the date when it isn't today.
    function whereAndWhen(where: string, ts: real): string {
        return ts <= 0 ? where : where + " · " + (client.daysAgo(ts) === 0 ? time(ts) : dateTime(ts))
    }
    function bytes(mb: real): string {
        return mb >= 1024 * 1024 ? qsTr("%1 TB").arg((mb / 1024 / 1024).toFixed(1))
            : mb >= 1024 ? qsTr("%1 GB").arg((mb / 1024).toFixed(1))
            : qsTr("%1 MB").arg(Math.round(mb))
    }
}
