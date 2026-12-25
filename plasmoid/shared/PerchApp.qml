import QtQuick
import org.kde.plasma.plasma5support as P5Support

P5Support.DataSource {
    id: app

    readonly property string programPath: "@PERCH@".indexOf("@") === 0 ? "perch" : "@PERCH@"

    property string ask: ""
    property var status: null
    readonly property bool running: !!status && status.running === true
    readonly property bool connected: running && status.connected === true

    readonly property string _status: programPath + " --tray-status"

    function refresh() { connectSource(ask ? _status + " " + ask : _status) }

    function valid(arg) { return /^[A-Za-z0-9_.:-]{0,128}$/.test(arg) }

    function command(name, arg) {
        arg = arg === undefined ? "" : String(arg)
        if (!valid(arg)) return
        connectSource(programPath + " --tray " + name + (arg ? " " + arg : ""))
    }

    function start() { connectSource(programPath) }

    engine: "executable"
    connectedSources: []
    onNewData: (source, data) => {
        disconnectSource(source)
        if (source.indexOf(_status) !== 0) {
            if (source !== programPath) refreshSoon.restart()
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
