// Whether the screen is locked. In a file of its own: loaded with a Loader,
// a Plasma without it (before 6.4) loses this alone.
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
        // Called by name, for the ActiveChanged signal.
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
