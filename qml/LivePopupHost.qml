import QtQuick
import dev.johnmerchant.perch

Item {
    id: host
    property bool paused: false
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
                const ownerThatNeverHides = App.client
                host.window = file.createObject(ownerThatNeverHides, { popup: host.popup }) as LivePopupWindow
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
