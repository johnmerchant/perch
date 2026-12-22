pragma ComponentBehavior: Bound

import QtQuick
import QtQuick.Layouts
import org.kde.kirigamiaddons.formcard as FormCard
import dev.johnmerchant.perch

// Which cameras Plasma's lock screen may show (src/lock.rs); none, unless
// turned on here.
ColumnLayout {
    id: section
    visible: App.client.lockScreenAvailable()
    spacing: 0

    FormCard.FormHeader { title: qsTr("Lock Screen") }
    FormCard.FormCard {
        FormCard.FormSwitchDelegate {
            text: qsTr("Show cameras on the lock screen")
            description: qsTr("Anyone at the computer can see them, without the password. Pictures only, taken every 10 seconds.")
            checked: App.settings.lockScreen
            onToggled: App.settings.lockScreen = checked
        }
        Repeater {
            model: App.settings.lockScreen ? App.cameras : []
            FormCard.FormCheckDelegate {
                required property string modelData
                text: App.client.cameraName(modelData)
                checked: App.client.onLockScreen(App.settings.lockScreenCameras, modelData)
                onToggled: App.settings.lockScreenCameras = App.client.withOnLockScreen(App.settings.lockScreenCameras, modelData, checked)
            }
        }
        FormCard.FormDelegateSeparator { visible: App.settings.lockScreen }
        FormCard.FormButtonDelegate {
            visible: App.settings.lockScreen
            icon.name: "preferences-desktop-user-password"
            text: qsTr("Screen Locking…")
            description: qsTr("In System Settings: under Configure Appearance, choose the wallpaper type Perch Cameras")
            onClicked: Qt.openUrlExternally("systemsettings://kcm_screenlocker")
        }
    }
}
