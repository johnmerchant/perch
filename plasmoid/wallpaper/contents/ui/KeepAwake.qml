import QtQuick
import org.kde.plasma.workspace.dbus as DBus

Item {
    id: awake
    property bool wanted: false

    readonly property int changeScreenSettings: 4
    property var _cookie: null
    property bool _asking: false

    onWantedChanged: update()
    Component.onDestruction: if (_cookie !== null) call("ReleaseInhibition", "(u)", [new DBus.uint32(_cookie)])

    function call(member, signature, args) {
        return DBus.SessionBus.asyncCall({
            service: "org.kde.Solid.PowerManagement.PolicyAgent",
            path: "/org/kde/Solid/PowerManagement/PolicyAgent",
            iface: "org.kde.Solid.PowerManagement.PolicyAgent",
            member: member, signature: signature, arguments: args
        })
    }
    function update() {
        if (_asking) return
        if (wanted && _cookie === null) {
            _asking = true
            const reply = call("AddInhibition", "(uss)", [new DBus.uint32(changeScreenSettings), new DBus.string("Perch"), new DBus.string(i18n("Showing cameras"))])
            reply.finished.connect(() => {
                _asking = false
                if (!reply.isError) _cookie = Number(reply.value)
                reply.destroy()
                const changedItsMind = !wanted
                if (changedItsMind) update()
            })
        } else if (!wanted && _cookie !== null) {
            const cookie = _cookie
            _cookie = null
            call("ReleaseInhibition", "(u)", [new DBus.uint32(cookie)])
        }
    }
}
