import org.kde.kirigamiaddons.formcard as FormCard
import dev.johnmerchant.perch

// What Perch shows on its icon in the task manager.
FormCard.FormCard {
    FormCard.FormSwitchDelegate {
        text: qsTr("Alerts to review on the icon")
        description: qsTr("Their number, unless badges are off in System Settings")
        checked: App.settings.taskBadge
        onToggled: App.settings.taskBadge = checked
    }
    FormCard.FormDelegateSeparator {}
    FormCard.FormSwitchDelegate {
        text: qsTr("Playback controls for recordings")
        description: qsTr("In the window's preview, the Media Player widget and the lock screen. While a recording is open, the media keys control it unless something else is playing.")
        checked: App.settings.mediaControls
        onToggled: App.settings.mediaControls = checked
    }
}
