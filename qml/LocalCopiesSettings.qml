pragma ComponentBehavior: Bound

import QtQuick
import QtQuick.Dialogs
import QtQuick.Layouts
import org.kde.kirigamiaddons.formcard as FormCard
import dev.johnmerchant.perch

// Settings: clips of alerts, saved to a folder on this computer.
ColumnLayout {
    id: root
    spacing: 0
    readonly property bool on: App.settings.localCopies

    FormCard.FormHeader { title: qsTr("Local Copies") }
    FormCard.FormCard {
        FormCard.FormSwitchDelegate {
            text: qsTr("Save clips of alerts on this computer")
            description: qsTr("As each one ends, so they are here even if the server fails")
            checked: App.settings.localCopies
            onToggled: App.settings.localCopies = checked
        }
        FormCard.FormButtonDelegate {
            visible: root.on
            icon.name: App.settings.copiesFolder === "" ? "data-warning" : "folder"
            text: qsTr("Folder…")
            description: App.settings.copiesFolder === "" ? qsTr("Choose one to start") : App.copies.folderName
            onClicked: folderDialog.open()
        }
        FormCard.FormTextDelegate {
            visible: root.on && App.settings.copiesFolder !== ""
            icon.name: App.copies.error !== "" ? "data-warning" : "data-success"
            text: App.copies.count === 1 ? qsTr("1 clip, %1").arg(App.bytes(App.copies.megabytes))
                                         : qsTr("%1 clips, %2").arg(App.copies.count).arg(App.bytes(App.copies.megabytes))
            description: App.copies.error !== "" ? App.copies.error
                : App.copies.held ? qsTr("Waiting for a network that isn't metered")
                : App.copies.waiting > 0 ? qsTr("%1 waiting").arg(App.copies.waiting)
                : App.copies.last !== "" ? qsTr("Last saved: %1").arg(App.copies.last)
                : qsTr("Ready for the next alert")
        }
        FormCard.FormSwitchDelegate {
            visible: root.on
            text: qsTr("Detections too")
            checked: App.settings.copiesDetections
            onToggled: App.settings.copiesDetections = checked
        }
        FormCard.FormSwitchDelegate {
            visible: root.on
            text: qsTr("Wait on metered networks")
            checked: App.settings.copiesSpareMetered
            onToggled: App.settings.copiesSpareMetered = checked
        }
        FormCard.FormSpinBoxDelegate {
            visible: root.on
            label: qsTr("Days to keep them")
            from: 1; to: 3650
            value: App.settings.copiesDays
            onValueChanged: App.settings.copiesDays = value
        }
        FormCard.FormSpinBoxDelegate {
            visible: root.on
            label: qsTr("Use at most (GB)")
            from: 1; to: 10000
            value: App.settings.copiesLimitGb
            onValueChanged: App.settings.copiesLimitGb = value
        }
        FormCard.FormSectionText {
            visible: root.on
            text: qsTr("The oldest go first. Perch deletes only clips it saved itself, and stops while the disk is nearly full.")
        }
    }

    FormCard.FormHeader { visible: root.on; title: qsTr("Save Clips From") }
    FormCard.FormCard {
        visible: root.on
        Repeater {
            model: App.cameras
            FormCard.FormCheckDelegate {
                required property string modelData
                text: App.client.cameraName(modelData)
                checked: !App.client.isCameraMuted(App.settings.copiesSkipCameras, modelData)
                onToggled: App.settings.copiesSkipCameras = App.client.withCameraMuted(App.settings.copiesSkipCameras, modelData, !checked)
            }
        }
    }
    FormCard.FormHeader { visible: root.on; title: qsTr("Save Clips Of") }
    FormCard.FormCard {
        visible: root.on
        Repeater {
            model: App.labels
            FormCard.FormCheckDelegate {
                required property string modelData
                text: App.client.labelName(modelData)
                checked: !App.client.isCameraMuted(App.settings.copiesSkipLabels, modelData)
                onToggled: App.settings.copiesSkipLabels = App.client.withCameraMuted(App.settings.copiesSkipLabels, modelData, !checked)
            }
        }
    }

    FolderDialog {
        id: folderDialog
        title: qsTr("Save Clips In")
        onAccepted: App.settings.copiesFolder = App.copies.localPath(folderDialog.selectedFolder.toString())
    }
}
