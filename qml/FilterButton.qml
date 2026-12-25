pragma ComponentBehavior: Bound

import QtQuick
import QtQuick.Controls as Controls
import QtQuick.Layouts
import org.kde.kirigami as Kirigami

Controls.ToolButton {
    id: button
    required property int count
    required property Component filters
    signal cleared()

    icon.name: "view-filter"
    text: count > 0 ? qsTr("Filter (%1)").arg(count) : qsTr("Filter")
    checked: count > 0
    Accessible.description: count > 0 ? qsTr("Some filters are on") : ""
    onClicked: popup.visible ? popup.close() : popup.open()

    Controls.Popup {
        id: popup
        x: button.width - width
        y: button.height
        width: Kirigami.Units.gridUnit * 16
        margins: Kirigami.Units.smallSpacing
        padding: Kirigami.Units.largeSpacing
        focus: true
        closePolicy: Controls.Popup.CloseOnEscape | Controls.Popup.CloseOnPressOutsideParent
        contentItem: ColumnLayout {
            spacing: Kirigami.Units.largeSpacing
            Loader {
                Layout.fillWidth: true
                active: popup.visible
                sourceComponent: button.filters
            }
            Controls.Button {
                Layout.alignment: Qt.AlignRight
                icon.name: "edit-clear-all"
                text: qsTr("Clear Filters")
                enabled: button.count > 0
                onClicked: button.cleared()
            }
        }
    }
}
