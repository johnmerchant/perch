import QtCore

// Perch's settings, as a type of its own so tools and the QML compiler know
// each one (App.settings). Stored by QSettings in perchrc.
Settings {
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
