pragma ComponentBehavior: Bound

import QtQuick
import QtQuick.Dialogs
import QtQuick.Layouts
import org.kde.kirigami as Kirigami
import org.kde.kirigamiaddons.formcard as FormCard
import dev.johnmerchant.perch

// Writing one rule for acting on alerts: when, and what to do.
FormCard.FormCardPage {
    id: page
    /// The rule to change, by its place in the setting; -1 for a new one.
    property int key: -1
    title: key < 0 ? qsTr("New Rule") : qsTr("Edit Rule")

    AlertRule {
        id: rule
        Component.onCompleted: rule.load(App.settings.alertRules, page.key)
    }
    readonly property list<string> cameras: Array.from(rule.choices(App.client.cameras, rule.camera))
    readonly property list<string> labels: Array.from(rule.choices(App.client.labels, rule.label))
    readonly property list<string> zones: Array.from(rule.choices(App.client.zonesFor(rule.camera), rule.zone))
    readonly property bool runs: rule.action === "run"

    FormCard.FormHeader { title: qsTr("When") }
    FormCard.FormCard {
        FormCard.FormComboBoxDelegate {
            id: severity
            text: qsTr("Kind")
            model: [qsTr("Alerts"), qsTr("Detections"), qsTr("Alerts and detections")]
            currentIndex: ["alert", "detection", ""].indexOf(rule.severity)
            onActivated: rule.severity = ["alert", "detection", ""][severity.currentIndex]
        }
        FormCard.FormDelegateSeparator {}
        FormCard.FormComboBoxDelegate {
            id: camera
            text: qsTr("Camera")
            model: [qsTr("Any camera")].concat(Array.from(App.client.cameraNames(page.cameras)))
            currentIndex: page.cameras.indexOf(rule.camera) + 1
            onActivated: rule.camera = ["", ...page.cameras][camera.currentIndex]
        }
        FormCard.FormDelegateSeparator {}
        FormCard.FormComboBoxDelegate {
            id: label
            text: qsTr("Object")
            model: [qsTr("Any object")].concat(Array.from(App.client.labelNames(page.labels)))
            currentIndex: page.labels.indexOf(rule.label) + 1
            onActivated: rule.label = ["", ...page.labels][label.currentIndex]
        }
        FormCard.FormDelegateSeparator {}
        FormCard.FormComboBoxDelegate {
            id: zone
            text: qsTr("Zone")
            model: [qsTr("Any zone")].concat(Array.from(App.client.labelNames(page.zones)))
            currentIndex: page.zones.indexOf(rule.zone) + 1
            onActivated: rule.zone = ["", ...page.zones][zone.currentIndex]
        }
        FormCard.FormDelegateSeparator {}
        FormCard.FormTextFieldDelegate {
            id: from
            label: qsTr("From")
            placeholderText: qsTr("22:00, or empty for any time")
            text: rule.from
            onTextChanged: rule.from = from.text
        }
        FormCard.FormTextFieldDelegate {
            id: to
            label: qsTr("To")
            placeholderText: "06:00"
            text: rule.to
            onTextChanged: rule.to = to.text
        }
    }

    FormCard.FormHeader { title: qsTr("Do") }
    FormCard.FormCard {
        FormCard.FormComboBoxDelegate {
            id: action
            text: qsTr("Action")
            model: [qsTr("Pause media players"), qsTr("Run a program")]
            currentIndex: page.runs ? 1 : 0
            onActivated: rule.action = ["pause", "run"][action.currentIndex]
        }
        FormCard.FormTextDelegate {
            visible: page.runs && !App.actions.canRun
            icon.name: "data-warning"
            text: qsTr("Not available here")
            description: qsTr("Programs can't be run from inside a Flatpak or Snap. Perch's other packages can.")
        }
        FormCard.FormTextFieldDelegate {
            id: program
            visible: page.runs && App.actions.canRun
            label: qsTr("Program")
            placeholderText: qsTr("A name, or a full path")
            text: rule.program
            onTextChanged: rule.program = program.text
        }
        FormCard.FormButtonDelegate {
            visible: program.visible
            icon.name: "document-open"
            text: qsTr("Choose…")
            onClicked: programDialog.open()
        }
        FormCard.FormTextAreaDelegate {
            id: args
            visible: program.visible
            label: qsTr("Arguments, one a line")
            text: rule.arguments
            onTextChanged: rule.arguments = args.text
        }
        FormCard.FormSectionText {
            visible: program.visible
            text: qsTr("Given to the program as they are, without a shell. It finds what was seen in its environment: PERCH_CAMERA, PERCH_OBJECTS, PERCH_ZONES, PERCH_SEVERITY, PERCH_START, PERCH_ID, PERCH_TITLE and PERCH_SUMMARY.")
        }
        FormCard.FormSpinBoxDelegate {
            id: timeout
            visible: program.visible
            label: qsTr("Stop it after (seconds)")
            from: 1; to: 3600
            value: rule.timeout
            onValueChanged: rule.timeout = timeout.value
        }
        FormCard.FormSpinBoxDelegate {
            id: every
            label: qsTr("At most once in (seconds)")
            from: 0; to: 86400
            value: rule.every
            onValueChanged: rule.every = every.value
        }
        FormCard.FormTextFieldDelegate {
            id: name
            label: qsTr("Name")
            placeholderText: qsTr("Optional")
            text: rule.name
            onTextChanged: rule.name = name.text
        }
    }

    Kirigami.InlineMessage {
        Layout.fillWidth: true
        Layout.margins: Kirigami.Units.largeSpacing
        visible: rule.problem !== ""
        type: Kirigami.MessageType.Error
        text: rule.problem
    }
    FormCard.FormCard {
        Layout.topMargin: Kirigami.Units.largeSpacing
        FormCard.FormButtonDelegate {
            icon.name: "media-playback-start"
            text: qsTr("Test")
            description: App.actions.last !== "" ? App.actions.last : qsTr("Do it now, with a made-up alert")
            onClicked: if (rule.check()) App.actions.test(rule.json())
        }
        FormCard.FormDelegateSeparator {}
        FormCard.FormButtonDelegate {
            icon.name: "document-save"
            text: qsTr("Save")
            onClicked: if (rule.check()) {
                App.settings.alertRules = rule.savedIn(App.settings.alertRules)
                App.window.pageStack.pop()
            }
        }
    }

    FileDialog {
        id: programDialog
        title: qsTr("Choose a Program")
        onAccepted: rule.program = rule.localPath(programDialog.selectedFile.toString())
    }
}
