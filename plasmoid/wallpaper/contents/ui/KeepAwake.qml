// Keeps the screens on while `wanted`, through Plasma's power management
// (as a video player does, but without holding off the lock screen). It
// has no such thing for one screen alone. It is let go when plasmashell
// exits, whatever happens here.
import QtQuick
import org.kde.plasma.workspace.dbus as DBus

Item {
    id: awake
    property bool wanted: false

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
            // 4: ChangeScreenSettings, which is dimming and turning off.
            const reply = call("AddInhibition", "(uss)", [new DBus.uint32(4), new DBus.string("Perch"), new DBus.string(i18n("Showing cameras"))])
            reply.finished.connect(() => {
                _asking = false
                if (!reply.isError) _cookie = Number(reply.value)
                reply.destroy()
                // Changed its mind meanwhile.
                if (!wanted) update()
            })
        } else if (!wanted && _cookie !== null) {
            const cookie = _cookie
            _cookie = null
            call("ReleaseInhibition", "(u)", [new DBus.uint32(cookie)])
        }
    }
}
