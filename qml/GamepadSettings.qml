import QtQuick.Layouts
import org.kde.kirigamiaddons.formcard as FormCard
import dev.johnmerchant.perch

// Settings: moving PTZ cameras with a gamepad.
ColumnLayout {
    spacing: 0

    FormCard.FormHeader { title: qsTr("Gamepad") }
    FormCard.FormCard {
        FormCard.FormSwitchDelegate {
            text: qsTr("Move PTZ cameras with a gamepad")
            description: qsTr("On a camera's page: the left stick pans and tilts, the triggers or the right stick zoom, the face buttons go to the first four presets, the shoulder buttons to the previous and next, and Start stops")
            checked: App.settings.gamepadPtz
            onToggled: App.settings.gamepadPtz = checked
        }
        FormCard.FormDelegateSeparator { visible: App.settings.gamepadPtz }
        FormCard.FormSwitchDelegate {
            visible: App.settings.gamepadPtz
            text: qsTr("Invert pan")
            checked: App.settings.gamepadInvertPan
            onToggled: App.settings.gamepadInvertPan = checked
        }
        FormCard.FormDelegateSeparator { visible: App.settings.gamepadPtz }
        FormCard.FormSwitchDelegate {
            visible: App.settings.gamepadPtz
            text: qsTr("Invert tilt")
            checked: App.settings.gamepadInvertTilt
            onToggled: App.settings.gamepadInvertTilt = checked
        }
        FormCard.FormDelegateSeparator { visible: App.settings.gamepadPtz }
        FormCard.FormSpinBoxDelegate {
            visible: App.settings.gamepadPtz
            label: qsTr("Dead zone (% of a stick's travel)")
            from: 5; to: 90
            value: App.settings.gamepadDeadZone
            onValueChanged: App.settings.gamepadDeadZone = value
        }
    }
}
