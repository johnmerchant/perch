// The chosen cameras, from the running Perch: what the desktop widget and
// the wallpaper show. All of it stops while it cannot be seen: covered by a
// maximized window, hidden, or behind the lock screen.
import QtQuick
import QtQuick.Layouts
import org.kde.kirigami as Kirigami
import org.kde.plasma.components as PlasmaComponents3

Item {
    id: board

    /// The cameras chosen, by name; with none, the first `unchosen`.
    property var names: []
    property int unchosen: 1
    property bool live: false
    property int interval: 10
    property bool showNames: true
    property bool snapshotsOnBattery: true
    property bool clickable: false
    property alias spacing: wall.spacing

    readonly property alias aspect: wall.aspect
    readonly property var cameras: {
        if (!app.connected || !app.status.cameras) return []
        const chosen = Array.from(names)
        return chosen.length > 0 ? app.status.cameras.filter(c => chosen.indexOf(c.name) >= 0)
                                 : app.status.cameras.slice(0, unchosen)
    }

    readonly property bool seen: visible && !!Window.window && Window.window.visible
        && !(cover.item && cover.item.covered) && !(lock.item && lock.item.locked)
    /// Video needs both watches: without them it might play unseen.
    readonly property bool playing: live && !!cover.item && !!lock.item
        && !(snapshotsOnBattery && app.status && app.status.onBattery === true)

    Loader { id: cover; source: "CoverWatch.qml" }
    Loader { id: lock; source: "LockWatch.qml" }

    PerchApp { id: app; ask: "cameras" }

    // Pictures and video come straight from the app, so it is asked again
    // only to find it, to follow the battery, and now and then for changes.
    Timer {
        interval: board.cameras.length === 0 ? 30000 : board.live && board.snapshotsOnBattery ? 60000 : 300000
        running: board.seen
        repeat: true
        triggeredOnStart: true
        onTriggered: app.refresh()
    }
    Timer { id: askSoon; interval: 15000; onTriggered: if (board.seen) app.refresh() }

    CameraWall {
        id: wall
        anchors.fill: parent
        cameras: board.cameras
        live: board.playing
        active: board.seen
        interval: board.interval
        showNames: board.showNames
        clickable: board.clickable
        onOpened: camera => app.command("camera", camera)
        onLost: if (!askSoon.running) askSoon.start()
    }

    ColumnLayout {
        anchors.centerIn: parent
        width: parent.width - Kirigami.Units.gridUnit
        visible: board.cameras.length === 0 && !!app.status
        spacing: Kirigami.Units.smallSpacing

        Kirigami.Icon {
            Layout.alignment: Qt.AlignHCenter
            Layout.preferredWidth: Math.min(Kirigami.Units.iconSizes.large, board.height / 2)
            Layout.preferredHeight: Layout.preferredWidth
            source: "dev.johnmerchant.Perch"
        }
        PlasmaComponents3.Label {
            Layout.fillWidth: true
            visible: board.height > Kirigami.Units.gridUnit * 5
            horizontalAlignment: Text.AlignHCenter
            wrapMode: Text.Wrap
            text: !app.running ? i18n("Perch is not running")
                : !app.connected ? i18n("Perch is not connected to Frigate")
                : i18n("Frigate has no such camera")
        }
        PlasmaComponents3.Button {
            Layout.alignment: Qt.AlignHCenter
            visible: board.clickable && !app.running && board.height > Kirigami.Units.gridUnit * 8
            icon.name: "dev.johnmerchant.Perch"
            text: i18n("Start Perch")
            onClicked: { app.start(); askSoon.start() }
        }
    }
}
