pragma ComponentBehavior: Bound

import QtQuick
import QtQuick.Layouts
import org.kde.kirigamiaddons.formcard as FormCard
import dev.johnmerchant.perch

ColumnLayout {
    id: section
    Layout.fillWidth: true
    spacing: 0

    readonly property list<string> corners: ["top-left", "top-right", "bottom-left", "bottom-right"]
    readonly property list<string> sizes: ["small", "medium", "large"]

    readonly property bool layerShellWouldHelp: Qt.platform.pluginName === "wayland" && App.client.desktopKeepsPopupsOnTop()
    readonly property Component layerPopup: layerShellWouldHelp ? Qt.createComponent("LivePopupLayer.qml") : null
    readonly property bool layerShellMissing: layerPopup !== null && layerPopup.status === Component.Error

    FormCard.FormHeader { title: qsTr("Live Pop-up") }
    FormCard.FormCard {
        FormCard.FormSwitchDelegate {
            text: qsTr("Show a camera when it sees something")
            description: qsTr("A small live view in a corner of the screen, without sound, while it is there. Pausing notifications pauses this too.")
            checked: App.settings.livePopup
            onToggled: App.settings.livePopup = checked
        }
        FormCard.FormDelegateSeparator { visible: section.layerShellMissing }
        FormCard.FormTextDelegate {
            visible: section.layerShellMissing
            icon.name: "data-warning"
            text: qsTr("May not stay in its corner, or on top")
            description: qsTr("Install layer-shell-qt (qml6-module-org-kde-layershell on Debian and Ubuntu, layer-shell-qt6-imports on openSUSE), then restart Perch.")
        }
        FormCard.FormDelegateSeparator {}
        FormCard.FormComboBoxDelegate {
            text: qsTr("Corner")
            model: [qsTr("Top left"), qsTr("Top right"), qsTr("Bottom left"), qsTr("Bottom right")]
            currentIndex: section.corners.indexOf(App.settings.livePopupCorner)
            onActivated: App.settings.livePopupCorner = section.corners[currentIndex]
        }
        FormCard.FormDelegateSeparator {}
        FormCard.FormComboBoxDelegate {
            text: qsTr("Size")
            model: [qsTr("Small"), qsTr("Medium"), qsTr("Large")]
            currentIndex: section.sizes.indexOf(App.settings.livePopupSize)
            onActivated: App.settings.livePopupSize = section.sizes[currentIndex]
        }
        FormCard.FormDelegateSeparator { visible: App.settings.livePopup }
        FormCard.FormSpinBoxDelegate {
            visible: App.settings.livePopup
            label: qsTr("Stay after they leave (seconds)")
            from: 1; to: 60
            value: App.settings.livePopupLinger
            onValueChanged: App.settings.livePopupLinger = value
        }
        FormCard.FormDelegateSeparator { visible: App.settings.livePopup }
        FormCard.FormSpinBoxDelegate {
            visible: App.settings.livePopup
            label: qsTr("Stay at most (seconds)")
            from: 10; to: 600
            stepSize: 10
            value: App.settings.livePopupLongest
            onValueChanged: App.settings.livePopupLongest = value
        }
        FormCard.FormDelegateSeparator { visible: App.settings.livePopup }
        FormCard.FormSwitchDelegate {
            visible: App.settings.livePopup
            text: qsTr("Instead of a notification")
            description: qsTr("An alert shown live is not notified about as well. It is still in the tray's list, and any alert the pop-up doesn't show is notified as usual.")
            checked: App.settings.livePopupInstead
            onToggled: App.settings.livePopupInstead = checked
        }
    }

    FormCard.FormHeader { visible: App.settings.livePopup; title: qsTr("Pop up for These Objects") }
    FormCard.FormCard {
        visible: App.settings.livePopup
        Repeater {
            model: App.labels
            FormCard.FormCheckDelegate {
                required property string modelData
                text: App.client.labelName(modelData)
                checked: App.client.isCameraMuted(App.settings.livePopupLabels, modelData)
                onToggled: App.settings.livePopupLabels = App.client.withCameraMuted(App.settings.livePopupLabels, modelData, checked)
            }
        }
    }
    FormCard.FormHeader { visible: App.settings.livePopup; title: qsTr("Pop up for These Cameras") }
    FormCard.FormCard {
        visible: App.settings.livePopup
        Repeater {
            model: App.cameras
            FormCard.FormCheckDelegate {
                required property string modelData
                text: App.client.cameraName(modelData)
                checked: !App.client.isCameraMuted(App.settings.livePopupCamerasOff, modelData)
                onToggled: App.settings.livePopupCamerasOff = App.client.withCameraMuted(App.settings.livePopupCamerasOff, modelData, !checked)
            }
        }
    }
}
