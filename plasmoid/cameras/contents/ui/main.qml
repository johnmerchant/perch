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
        readonly property bool inHorizontalPanel: Plasmoid.formFactor === PlasmaCore.Types.Horizontal
        readonly property bool inVerticalPanel: Plasmoid.formFactor === PlasmaCore.Types.Vertical
        readonly property int count: Math.max(1, cameras.length)

        Layout.minimumWidth: inHorizontalPanel ? height * aspect * count : inVerticalPanel ? 0 : Kirigami.Units.gridUnit * 6
        Layout.minimumHeight: inVerticalPanel ? width / aspect * count : inHorizontalPanel ? 0 : Kirigami.Units.gridUnit * 4
        Layout.maximumWidth: inHorizontalPanel ? Layout.minimumWidth : -1
        Layout.maximumHeight: inVerticalPanel ? Layout.minimumHeight : -1
        Layout.preferredWidth: inHorizontalPanel ? Layout.minimumWidth : Kirigami.Units.gridUnit * 20
        Layout.preferredHeight: inVerticalPanel ? Layout.minimumHeight : Kirigami.Units.gridUnit * 20 / aspect

        clickable: true
        names: Plasmoid.configuration.cameras
        live: Plasmoid.configuration.live
        interval: Plasmoid.configuration.interval
        showNames: Plasmoid.configuration.showNames
        snapshotsOnBattery: Plasmoid.configuration.snapshotsOnBattery
    }
}
