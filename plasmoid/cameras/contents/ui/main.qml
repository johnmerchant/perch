// Perch on the desktop or a panel: one camera or a few, as snapshots or
// live video; a click opens one in Perch. Everything it does is in
// CameraBoard (plasmoid/shared), which the wallpaper shows too.
import QtQuick
import QtQuick.Layouts
import org.kde.plasma.plasmoid
import org.kde.plasma.core as PlasmaCore
import org.kde.kirigami as Kirigami

PlasmoidItem {
    id: root

    Plasmoid.icon: "dev.johnmerchant.Perch"
    Plasmoid.backgroundHints: PlasmaCore.Types.DefaultBackground | PlasmaCore.Types.ConfigurableBackground
    preferredRepresentation: fullRepresentation

    fullRepresentation: CameraBoard {
        id: board
        readonly property bool horizontal: Plasmoid.formFactor === PlasmaCore.Types.Horizontal
        readonly property bool vertical: Plasmoid.formFactor === PlasmaCore.Types.Vertical
        readonly property int count: Math.max(1, cameras.length)

        // In a panel, side by side along it; elsewhere, as the user sizes it.
        Layout.minimumWidth: horizontal ? height * aspect * count : vertical ? 0 : Kirigami.Units.gridUnit * 6
        Layout.minimumHeight: vertical ? width / aspect * count : horizontal ? 0 : Kirigami.Units.gridUnit * 4
        Layout.maximumWidth: horizontal ? Layout.minimumWidth : -1
        Layout.maximumHeight: vertical ? Layout.minimumHeight : -1
        Layout.preferredWidth: horizontal ? Layout.minimumWidth : Kirigami.Units.gridUnit * 20
        Layout.preferredHeight: vertical ? Layout.minimumHeight : Kirigami.Units.gridUnit * 20 / aspect

        clickable: true
        names: Plasmoid.configuration.cameras
        live: Plasmoid.configuration.live
        interval: Plasmoid.configuration.interval
        showNames: Plasmoid.configuration.showNames
        snapshotsOnBattery: Plasmoid.configuration.snapshotsOnBattery
    }
}
