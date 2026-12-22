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
        text: qsTr("Only new alerts on the icon")
        description: qsTr("Those since you last looked at Perch, rather than all that wait for review")
        enabled: App.settings.taskBadge
        checked: App.settings.badgeNewOnly
        onToggled: App.settings.badgeNewOnly = checked
    }
    FormCard.FormDelegateSeparator {}
    FormCard.FormSwitchDelegate {
        text: qsTr("Playback controls for recordings")
        description: qsTr("In the window's preview, the Media Player widget and the lock screen. While a recording is open, the media keys control it unless something else is playing.")
        checked: App.settings.mediaControls
        onToggled: App.settings.mediaControls = checked
    }
    FormCard.FormDelegateSeparator {}
    FormCard.FormSwitchDelegate {
        text: qsTr("Playback controls for live cameras")
        description: qsTr("In the same places: pause the picture, and go to the next or previous camera. While a camera's page is open, the media keys may control it rather than your music, and the lock screen shows its name.")
        checked: App.settings.liveControls
        onToggled: App.settings.liveControls = checked
    }
}
