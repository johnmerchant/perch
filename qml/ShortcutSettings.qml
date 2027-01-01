import QtQuick
import QtQuick.Layouts
import org.kde.kirigamiaddons.formcard as FormCard
import dev.johnmerchant.perch

ColumnLayout {
    id: section
    Layout.fillWidth: true
    spacing: 0
    readonly property string service: App.window?.shortcuts.service ?? ""

    FormCard.FormHeader { title: qsTr("Global Shortcuts") }
    FormCard.FormCard {
        FormCard.FormSwitchDelegate {
            text: qsTr("Keys that work in any window")
            description: qsTr("To show or hide Perch, show a camera in a corner of the screen, and pause notifications. None has a key until you choose one.")
            checked: App.settings.globalShortcuts
            onToggled: App.settings.globalShortcuts = checked
        }
        FormCard.FormDelegateSeparator { visible: section.service !== "" && (section.service !== "plasma" || App.systemSettingsAvailable) }
        FormCard.FormButtonDelegate {
            visible: section.service === "plasma" && App.systemSettingsAvailable
            icon.name: "preferences-desktop-keyboard-shortcut"
            text: qsTr("Choose Keys…")
            description: qsTr("In System Settings, under Perch")
            onClicked: Qt.openUrlExternally("systemsettings://kcm_keys")
        }
        FormCard.FormTextDelegate {
            visible: section.service === "portal" || section.service === "none"
            icon.name: section.service === "none" ? "data-warning" : "preferences-desktop-keyboard-shortcut"
            text: section.service === "none" ? qsTr("Not available on this desktop") : qsTr("Your desktop asks which keys to use")
            description: section.service === "none" ? qsTr("Your desktop can still run “perch --tray popup CAMERA” from a key of its own.")
                : qsTr("Change them later in its keyboard settings.")
        }
    }
}
