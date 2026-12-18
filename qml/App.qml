pragma Singleton

import QtQuick
import QtCore
import QtMultimedia
import dev.johnmerchant.perch

// What pages share: the settings and the connection to Frigate. What Perch
// makes of Frigate (cameras, labels, camera state, review counts, names and
// paths) is worked out in Rust, by `client`; these are shortcuts to it.
// See docs/qml.md.
QtObject {
    id: app

    readonly property Settings settings: Settings {
        property string serverUrl: ""
        property string username: ""
        // Live view
        property bool gridVideo: false
        property int snapshotInterval: 5
        // "auto": the sub-stream in the grid, the main stream on its own;
        // or "main" or "sub" everywhere. (Replaces streamQuality, which
        // defaulted to "main".)
        property string liveStream: "auto"
        property bool muted: true
        // Notifications
        property bool notifyAlerts: true
        property bool notifyDetections: false
        property bool notifyConnection: true
        property string mutedCameras: "" // comma-separated
        // Tray and window
        property bool showTray: true
        property bool closeToTray: true
        property bool startHidden: false
        property bool showMenubar: true
    }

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
    readonly property list<string> cameras: client.cameras
    readonly property list<string> labels: client.labels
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
            : dateTime(ts)
    }
    function bytes(mb: real): string {
        return mb >= 1024 * 1024 ? qsTr("%1 TB").arg((mb / 1024 / 1024).toFixed(1))
            : mb >= 1024 ? qsTr("%1 GB").arg((mb / 1024).toFixed(1))
            : qsTr("%1 MB").arg(Math.round(mb))
    }
}
