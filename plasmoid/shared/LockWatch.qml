import QtQuick
import org.kde.plasma.workspace.dbus as DBus

Item {
    id: watch
    property bool locked: false

    DBus.SignalWatcher {
        busType: DBus.BusType.Session
        service: "org.freedesktop.ScreenSaver"
        path: "/org/freedesktop/ScreenSaver"
        iface: "org.freedesktop.ScreenSaver"
        function dbusActiveChanged(active) { watch.locked = active }
    }
    Component.onCompleted: {
        const reply = DBus.SessionBus.asyncCall({
            service: "org.freedesktop.ScreenSaver", path: "/org/freedesktop/ScreenSaver",
            iface: "org.freedesktop.ScreenSaver", member: "GetActive"
        })
        reply.finished.connect(() => {
            if (!reply.isError) watch.locked = reply.value
            reply.destroy()
        })
    }
}
