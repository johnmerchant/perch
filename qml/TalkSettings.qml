import QtQuick.Layouts
import org.kde.kirigamiaddons.formcard as FormCard
import dev.johnmerchant.perch

// Settings: speaking through cameras.
ColumnLayout {
    spacing: 0

    FormCard.FormHeader { title: qsTr("Two-Way Talk") }
    FormCard.FormCard {
        FormCard.FormSwitchDelegate {
            text: qsTr("Speak through cameras")
            description: qsTr("Cameras with a speaker get a button on their page: hold it, or Space, to talk. The microphone is open only while it is held.")
            checked: App.settings.twoWayTalk
            onToggled: App.settings.twoWayTalk = checked
        }
    }
}
