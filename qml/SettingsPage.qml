pragma ComponentBehavior: Bound

import QtQuick
import QtQuick.Controls as Controls
import QtQuick.Dialogs
import QtQuick.Layouts
import org.kde.kirigami as Kirigami
import org.kde.kirigamiaddons.formcard as FormCard
import dev.johnmerchant.perch

FormCard.FormCardPage {
    id: page
    title: qsTr("Settings")
    property bool atEnd: false
    Binding {
        target: page.flickable
        property: "contentY"
        value: page.flickable.contentHeight - page.flickable.height
        when: page.atEnd
    }

    FormCard.FormHeader { title: qsTr("Server") }
    FormCard.FormCard {
        FormCard.FormTextDelegate {
            icon.name: App.client.away ? "network-wireless-hotspot" : "network-server"
            text: App.client.serverName
            description: (App.client.twoAddresses ? (App.client.away ? qsTr("Away from home, at %1") : qsTr("At home, at %1")) : "%1").arg(App.client.serverUrl)
                + "\n" + (App.client.username !== "" ? qsTr("Signed in as %1").arg(App.client.username) : qsTr("No login needed"))
        }
        FormCard.FormDelegateSeparator {}
        FormCard.FormButtonDelegate {
            icon.name: "document-edit"
            text: qsTr("Edit Server…")
            description: qsTr("Its addresses, login and HTTP headers")
            onClicked: App.window.showConnect()
        }
        FormCard.FormDelegateSeparator {}
        FormCard.FormButtonDelegate {
            icon.name: "list-add"
            text: qsTr("Add Server…")
            description: qsTr("Switch between servers from the foot of the sidebar")
            onClicked: {
                App.window.showConnect()
                const connect = App.window.pageStack.currentItem as ConnectPage
                connect.serverId = ""
            }
        }
        FormCard.FormDelegateSeparator {}
        FormCard.FormButtonDelegate {
            icon.name: "system-log-out"
            text: qsTr("Sign Out")
            description: qsTr("Also forgets the saved password")
            onClicked: { App.client.logout(true); App.window.showConnect() }
        }
    }

    FormCard.FormHeader { title: qsTr("Notifications") }
    FormCard.FormCard {
        FormCard.FormSwitchDelegate {
            text: qsTr("Alerts")
            description: qsTr("When Frigate raises an alert, such as a person in a zone that matters")
            checked: App.settings.notifyAlerts
            onToggled: App.settings.notifyAlerts = checked
        }
        FormCard.FormDelegateSeparator {}
        FormCard.FormSwitchDelegate {
            text: qsTr("Detections")
            description: qsTr("Every detection, not only alerts")
            checked: App.settings.notifyDetections
            onToggled: App.settings.notifyDetections = checked
        }
        FormCard.FormDelegateSeparator {}
        FormCard.FormSwitchDelegate {
            text: qsTr("Low storage")
            description: qsTr("When the space left for recordings falls below a limit")
            checked: App.settings.notifyLowStorage
            onToggled: App.settings.notifyLowStorage = checked
        }
        FormCard.FormSpinBoxDelegate {
            visible: App.settings.notifyLowStorage
            label: qsTr("Notify below (GB free)")
            from: 1; to: 100000
            value: App.settings.lowStorageGb
            onValueChanged: App.settings.lowStorageGb = value
        }
        FormCard.FormDelegateSeparator { visible: App.systemSettingsAvailable }
        FormCard.FormButtonDelegate {
            visible: App.systemSettingsAvailable
            icon.name: "preferences-desktop-notification"
            text: qsTr("Sounds and Popups…")
            description: qsTr("In System Settings")
            onClicked: Qt.openUrlExternally("systemsettings://kcm_notifications")
        }
    }

    FormCard.FormHeader { title: qsTr("Notify for These Cameras") }
    FormCard.FormCard {
        Repeater {
            model: App.cameras
            FormCard.FormCheckDelegate {
                required property string modelData
                text: App.client.cameraName(modelData)
                checked: !App.client.isCameraMuted(App.settings.mutedCameras, modelData)
                onToggled: App.settings.mutedCameras = App.client.withCameraMuted(App.settings.mutedCameras, modelData, !checked)
            }
        }
    }

    LivePopupSettings {}
    ShortcutSettings {}
    AlertActionsSettings {}
    LocalCopiesSettings {}
    HealthWatchSettings {}

    FormCard.FormHeader { title: qsTr("Live View") }
    FormCard.FormCard {
        FormCard.FormComboBoxDelegate {
            text: qsTr("Stream")
            description: qsTr("Automatic plays the sub-stream in the camera grid and the main stream when a camera is shown on its own. The sub-stream uses less bandwidth, where a camera has one.")
            model: [qsTr("Automatic"), qsTr("Main stream"), qsTr("Sub-stream")]
            currentIndex: ["auto", "main", "sub"].indexOf(App.settings.liveStream)
            onActivated: index => App.settings.liveStream = ["auto", "main", "sub"][index]
        }
        FormCard.FormDelegateSeparator { visible: App.codecHelp !== "" }
        FormCard.FormTextDelegate {
            visible: App.codecHelp !== ""
            icon.name: "data-warning"
            text: qsTr("Video codecs missing")
            description: App.codecHelp
        }
        FormCard.FormDelegateSeparator {}
        FormCard.FormSwitchDelegate {
            text: qsTr("Live video in the camera grid")
            description: qsTr("Otherwise snapshots, which are much lighter")
            checked: App.settings.gridVideo
            onToggled: App.settings.gridVideo = checked
        }
        FormCard.FormDelegateSeparator {}
        FormCard.FormSpinBoxDelegate {
            label: qsTr("Refresh snapshots every (seconds)")
            from: 1; to: 60
            value: App.settings.snapshotInterval
            onValueChanged: App.settings.snapshotInterval = value
        }
    }

    PowerSettings {}
    PreRollSettings {}
    GamepadSettings {}
    TalkSettings {}

    FormCard.FormHeader { title: qsTr("Object Colours") }
    FormCard.FormCard {
        FormCard.FormTextDelegate {
            text: qsTr("The colours of objects' paths in Movement")
            textItem.opacity: 0.7
        }
        Repeater {
            model: App.labels
            FormCard.AbstractFormDelegate {
                id: labelColour
                required property string modelData
                readonly property bool chosen: App.client.labelColourChosen(App.settings.labelColours, modelData)
                text: App.client.labelName(modelData)
                onClicked: {
                    colourDialog.label = labelColour.modelData
                    colourDialog.selectedColor = App.client.labelColour(App.settings.labelColours, labelColour.modelData)
                    colourDialog.open()
                }
                contentItem: RowLayout {
                    spacing: Kirigami.Units.largeSpacing
                    Rectangle {
                        implicitWidth: Kirigami.Units.iconSizes.smallMedium
                        implicitHeight: implicitWidth
                        radius: Kirigami.Units.cornerRadius
                        color: App.client.labelColour(App.settings.labelColours, labelColour.modelData)
                        border.color: Qt.alpha(Kirigami.Theme.textColor, 0.3)
                    }
                    Kirigami.Icon {
                        source: App.client.labelIcon(labelColour.modelData)
                        isMask: true
                        color: Kirigami.Theme.textColor
                        implicitWidth: Kirigami.Units.iconSizes.smallMedium
                        implicitHeight: implicitWidth
                    }
                    Controls.Label {
                        Layout.fillWidth: true
                        text: labelColour.text
                        elide: Text.ElideRight
                    }
                    Controls.ToolButton {
                        visible: labelColour.chosen
                        icon.name: "edit-undo"
                        text: qsTr("Reset")
                        display: Controls.AbstractButton.IconOnly
                        onClicked: App.settings.labelColours = App.client.withLabelColour(App.settings.labelColours, labelColour.modelData, "")
                        Controls.ToolTip.text: qsTr("Back to its own colour")
                        Controls.ToolTip.visible: hovered
                    }
                }
            }
        }
    }
    ColorDialog {
        id: colourDialog
        property string label
        title: qsTr("Colour for %1").arg(App.client.labelName(colourDialog.label))
        onAccepted: App.settings.labelColours = App.client.withLabelColour(App.settings.labelColours, colourDialog.label, colourDialog.selectedColor.toString())
    }

    FormCard.FormHeader { title: qsTr("System Tray and Startup") }
    FormCard.FormCard {
        FormCard.FormSwitchDelegate {
            text: qsTr("Show in the system tray")
            checked: App.settings.showTray
            onToggled: App.settings.showTray = checked
        }
        FormCard.FormDelegateSeparator {}
        FormCard.FormSwitchDelegate {
            text: qsTr("Keep running in the tray when the window is closed")
            enabled: App.settings.showTray
            checked: App.settings.closeToTray
            onToggled: App.settings.closeToTray = checked
        }
        FormCard.FormDelegateSeparator {}
        FormCard.FormSwitchDelegate {
            id: autostartSwitch
            text: qsTr("Start when I log in")
            description: qsTr("In the tray, ready to notify")
            checked: App.client.autostart()
            onToggled: if (!App.client.setAutostart(checked)) {
                checked = !checked
                App.errorRaised(qsTr("Could not change the login item."))
            }
        }
    }

    LockScreenSettings {}
    KRunnerSettings {}

    FormCard.FormHeader { title: qsTr("Task Manager") }
    TaskManagerSettings {}

    FormCard.FormHeader { title: qsTr("Updates") }
    UpdateSettings {}

    MotionPresets { id: presets; json: App.settings.motionPresets }
    FormCard.FormHeader { title: qsTr("Motion Search Regions") }
    FormCard.FormCard {
        FormCard.FormTextDelegate {
            visible: presets.count === 0
            icon.name: "select-rectangular"
            text: qsTr("No saved regions")
            description: qsTr("Save one from a camera's motion search, to search the same part of its picture again.")
        }
        Repeater {
            model: presets.rows
            FormCard.FormTextDelegate {
                id: presetRow
                required property int key
                required property string name
                required property string camera
                icon.name: "select-rectangular"
                text: presetRow.name
                description: App.client.cameraName(presetRow.camera)
                trailing: Controls.ToolButton {
                    icon.name: "edit-delete"
                    text: qsTr("Forget")
                    display: Controls.AbstractButton.IconOnly
                    onClicked: App.settings.motionPresets = presets.withoutPreset(presetRow.key)
                    Controls.ToolTip.text: text
                    Controls.ToolTip.visible: hovered
                }
            }
        }
    }
}
