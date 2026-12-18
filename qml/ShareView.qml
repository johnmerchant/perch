pragma ComponentBehavior: Bound

import QtQuick
import QtQuick.Controls as Controls
import org.kde.kirigami as Kirigami
import org.kde.purpose as Purpose

// The targets KDE's Purpose offers for a file, as Kirigami rows. Only
// ShareDialog loads this, and only when Purpose is installed.
Purpose.AlternativesView {
    id: view
    pluginType: "Export"
    delegate: Controls.ItemDelegate {
        id: target
        // Not "display": ItemDelegate has one of its own.
        required property var model
        required property int index
        width: ListView.view.width
        onClicked: view.createJob(index)
        Accessible.name: model.display
        contentItem: Row {
            spacing: Kirigami.Units.largeSpacing
            Kirigami.Icon {
                anchors.verticalCenter: parent.verticalCenter
                width: Kirigami.Units.iconSizes.medium; height: width
                source: target.model.decoration
            }
            Controls.Label {
                anchors.verticalCenter: parent.verticalCenter
                text: target.model.display
            }
        }
    }
}
