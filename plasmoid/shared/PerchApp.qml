// The running Perch, as its Plasma parts talk to it. They hold no session:
// they ask the app with `perch --tray-status` and act through
// `perch --tray <command>`, which it answers only for its own user
// (src/instance.rs). Arguments are checked here and again in the app.
import QtQuick
import org.kde.plasma.plasma5support as P5Support

P5Support.DataSource {
    id: app

    // The app, as installed; packages put its absolute path here, since
    // plasmashell's PATH need not have it.
    readonly property string perch: "@PERCH@".indexOf("@") === 0 ? "perch" : "@PERCH@"

    /// What to ask for: "" or "expanded" for the tray's status, "cameras"
    /// for the cameras alone.
    property string ask: ""
    /// The last answer; null until the first.
    property var status: null
    readonly property bool running: !!status && status.running === true
    readonly property bool connected: running && status.connected === true

    readonly property string _status: perch + " --tray-status"

    function refresh() { connectSource(ask ? _status + " " + ask : _status) }

    function valid(arg) { return /^[A-Za-z0-9_.:-]{0,128}$/.test(arg) }

    function command(name, arg) {
        arg = arg === undefined ? "" : String(arg)
        if (!valid(arg)) return
        connectSource(perch + " --tray " + name + (arg ? " " + arg : ""))
    }

    function start() { connectSource(perch) }

    engine: "executable"
    connectedSources: []
    onNewData: (source, data) => {
        disconnectSource(source)
        if (source.indexOf(_status) !== 0) {
            if (source !== perch) refreshSoon.restart()
            return
        }
        try {
            status = JSON.parse(data.stdout)
        } catch (e) {
            status = { running: false }
        }
    }

    readonly property Timer _refreshSoon: Timer { id: refreshSoon; interval: 500; onTriggered: app.refresh() }
}
