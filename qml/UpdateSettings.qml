import QtQuick
import org.kde.kirigamiaddons.formcard as FormCard
import dev.johnmerchant.perch

// Whether to look for a newer Perch. A package's updates are its system's.
FormCard.FormCard {
    id: card
    readonly property bool packaged: App.updates.packaged()

    FormCard.FormSwitchDelegate {
        text: qsTr("Tell me when there is a newer Perch")
        description: card.packaged ? qsTr("This copy came in a package, so it is updated along with your other software")
            : qsTr("Asks GitHub once a day for the latest release")
        enabled: !card.packaged
        checked: App.settings.updateCheck && !card.packaged
        onToggled: App.settings.updateCheck = checked
    }
    FormCard.FormDelegateSeparator { visible: newer.visible }
    FormCard.FormButtonDelegate {
        id: newer
        visible: App.settings.updateCheck && App.updates.available !== ""
        icon.name: "update-none"
        text: qsTr("Perch %1 is available").arg(App.updates.available)
        description: qsTr("What's new, and how to get it")
        onClicked: Qt.openUrlExternally(App.updates.page())
    }
}
