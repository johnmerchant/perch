// The wallpaper on the desktop: a wall of cameras, for a screen kept as a
// display.
import QtQuick

CameraBoard {
    id: desktop
    property var configuration: null

    unchosen: 9
    spacing: 0
    names: configuration ? configuration.cameras : []
    live: !!configuration && configuration.live
    interval: configuration ? configuration.interval : 10
    showNames: !!configuration && configuration.showNames
    snapshotsOnBattery: !configuration || configuration.snapshotsOnBattery

    Loader {
        active: !!desktop.configuration && desktop.configuration.keepAwake
        source: "KeepAwake.qml"
        onLoaded: item.wanted = Qt.binding(() => desktop.seen && desktop.cameras.length > 0)
    }
}
