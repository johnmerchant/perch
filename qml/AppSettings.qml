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
    // History
    property real historySpeed: 1
    property bool historySkipQuiet: false
    property real historyZoom: 86400 // seconds shown
    property string historyLanes: "medium" // small, medium or large
    // The Live grid: the camera group shown ("" for all), columns (0 for
    // as many as fit), and the arrangement (see LiveWall.layout).
    property string liveGroup: ""
    property int liveColumns: 0
    property string liveLayout: ""
    // Explore's thumbnail size, in grid units
    property int exploreTileSize: 11
    // Notifications
    property bool notifyAlerts: true
    property bool notifyDetections: false
    property bool notifyConnection: true
    // The health watch (HealthWatchSettings.qml), with notifyConnection
    // and notifyCameraOffline as its first two checks.
    property bool healthWatch: true
    property bool notifyCameraOffline: true
    property bool watchCovered: false
    property bool watchMoved: false
    property string watchIgnored: "" // cameras, comma-separated
    property int watchMinutes: 2
    // Free space for recordings below lowStorageGb.
    property bool notifyLowStorage: false
    property int lowStorageGb: 50
    property string mutedCameras: "" // comma-separated
    // Tray and window
    property bool showTray: true
    property bool closeToTray: true
    property bool startHidden: false
    property bool showMenubar: true
    // The task manager: alerts to review on the icon, and playback controls
    // while a recording is open (MPRIS, so media keys too).
    property bool taskBadge: true
    property bool mediaControls: true
    // Cameras and tracked objects in KRunner's results
    property bool krunner: true
    // Motion search's saved regions: a JSON list of {name, camera, region},
    // read and written by MotionPresets.
    property string motionPresets: "[]"
    // Movement: colours chosen for labels, `label=#rrggbb` comma-separated
    property string labelColours: ""
    // PTZ with a gamepad; the dead zone in percent of a stick's travel
    property bool gamepadPtz: false
    property bool gamepadInvertPan: false
    property bool gamepadInvertTilt: false
    property int gamepadDeadZone: 30
}
