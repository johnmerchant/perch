pragma ComponentBehavior: Bound

import QtQuick
import QtQuick.Controls as Controls
import QtQuick.Layouts
import org.kde.kirigamiaddons.dateandtime as DateAndTime

// Pick one day, or any: for filters. `day` is that day's local midnight in
// Unix seconds, or 0 for any day.
RowLayout {
    id: button
    property real day: 0
    spacing: 0

    Controls.ToolButton {
        icon.name: "view-calendar-day"
        text: button.day > 0 ? Qt.formatDate(new Date(button.day * 1000), Locale.ShortFormat) : qsTr("Any day")
        onClicked: { picker.active = true; (picker.item as DateAndTime.DatePopup).open() }
        Controls.ToolTip.text: qsTr("Show one day only")
        Controls.ToolTip.visible: hovered
    }
    Controls.ToolButton {
        visible: button.day > 0
        icon.name: "edit-clear"
        text: qsTr("Any day")
        display: Controls.AbstractButton.IconOnly
        onClicked: button.day = 0
        Controls.ToolTip.text: text
        Controls.ToolTip.visible: hovered
    }

    // Built on first use, and with no maximumDate: Kirigami Addons 1.16's
    // calendar loops forever with one (see HistoryPage).
    Loader {
        id: picker
        active: false
        sourceComponent: DateAndTime.DatePopup {
            parent: Controls.Overlay.overlay
            anchors.centerIn: parent
            value: button.day > 0 ? new Date(button.day * 1000) : new Date()
            onAccepted: {
                const d = new Date(Math.min(value.getTime(), Date.now()))
                d.setHours(0, 0, 0, 0)
                button.day = d.getTime() / 1000
            }
        }
    }
}
