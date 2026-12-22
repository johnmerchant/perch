import QtQuick
import dev.johnmerchant.perch

// Opens and closes the live pop-up's window, as LivePopup says. The window,
// and with it its player, exists only while it is shown; LayerShellQt is
// loaded with the first one on Wayland, and where it is missing the plain
// window does.
Item {
    id: host
    property bool paused: false
    /// About the review item `popup.offered`: see LivePopup.
    signal notify()
    signal taken()
    readonly property LivePopup popup: LivePopup {
        connected: App.connected
        watching: App.settings.livePopup && App.connected && !host.paused
        camerasOff: App.settings.livePopupCamerasOff
        labels: App.settings.livePopupLabels
        linger: App.settings.livePopupLinger
        longest: App.settings.livePopupLongest
        instead: App.settings.livePopupInstead
        onNotify: host.notify()
        onTaken: host.taken()
        onCameraChanged: {
            if (camera === "") {
                host.window?.destroy()
                host.window = null
            } else if (host.window === null) {
                let file = Qt.createComponent(Qt.platform.pluginName === "wayland" ? "LivePopupLayer.qml" : "LivePopupWindow.qml")
                if (file.status === Component.Error)
                    file = Qt.createComponent("LivePopupWindow.qml")
                // Owned by the client, not by this item: a child window of
                // the main one would hide with it.
                host.window = file.createObject(App.client, { popup: host.popup }) as LivePopupWindow
            }
        }
    }
    property LivePopupWindow window: null

    Timer {
        interval: 1000
        repeat: true
        running: host.popup.ticking
        onTriggered: host.popup.tick()
    }
}
