import QtQuick
import QtQuick.Layouts
import org.kde.kirigamiaddons.formcard as FormCard
import dev.johnmerchant.perch

// Settings: Perch's results in KRunner. A Snap can't add any: hidden there.
ColumnLayout {
    visible: App.client.env("SNAP") === ""
    spacing: 0

    FormCard.FormHeader { title: qsTr("Search") }
    FormCard.FormCard {
        FormCard.FormSwitchDelegate {
            text: qsTr("Show results in KRunner")
            description: qsTr("Type a camera's name, or “person yesterday”, in KRunner or the application launcher while Perch is running")
            checked: App.settings.krunner
            onToggled: App.settings.krunner = checked
        }
    }
}
