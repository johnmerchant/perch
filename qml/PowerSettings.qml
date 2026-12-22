import QtQuick
import QtQuick.Layouts
import org.kde.kirigamiaddons.formcard as FormCard
import dev.johnmerchant.perch

// Settings: when the camera grid shows snapshots to save power or data.
ColumnLayout {
    spacing: 0

    FormCard.FormHeader { title: qsTr("Save Power and Data") }
    FormCard.FormCard {
        FormCard.FormSwitchDelegate {
            text: qsTr("Snapshots on battery")
            description: qsTr("In place of live video in the camera grid, on battery power or in Power Saver mode")
            checked: App.settings.saveOnBattery
            onToggled: App.settings.saveOnBattery = checked
        }
        FormCard.FormDelegateSeparator {}
        FormCard.FormSwitchDelegate {
            text: qsTr("Snapshots on metered networks")
            description: qsTr("In place of live video in the camera grid, on a connection marked as metered, such as a phone's hotspot")
            checked: App.settings.saveOnMetered
            onToggled: App.settings.saveOnMetered = checked
        }
        FormCard.FormDelegateSeparator { visible: interval.visible }
        FormCard.FormSpinBoxDelegate {
            id: interval
            visible: App.settings.saveOnBattery || App.settings.saveOnMetered
            label: qsTr("Then refresh snapshots at most every (seconds)")
            from: 1; to: 300
            value: App.settings.savingInterval
            onValueChanged: App.settings.savingInterval = value
        }
    }
}
