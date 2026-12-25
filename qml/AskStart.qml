import QtQuick
import QtQuick.Controls as Controls
import QtQuick.Layouts
import org.kde.kirigami as Kirigami
import dev.johnmerchant.perch

// An empty conversation: what Frigate's AI can do, and questions to start
// with, some of them about this Frigate's own cameras.
Flickable {
    id: start
    /// Where a question is put that needs finishing first.
    required property Controls.TextArea input
    readonly property int count: App.client.chatQuestions.length

    clip: true
    contentHeight: Math.max(height, column.implicitHeight + Kirigami.Units.gridUnit * 2)
    Controls.ScrollBar.vertical: Controls.ScrollBar {}

    component Question: Controls.Button {
        property string prompt: text
        Layout.alignment: Qt.AlignHCenter
        Layout.fillWidth: true
        Layout.maximumWidth: implicitWidth
        icon.name: "dialog-messages"
        onClicked: App.chat.ask(prompt)
    }

    ColumnLayout {
        id: column
        anchors.centerIn: parent
        width: Math.min(parent.width - Kirigami.Units.gridUnit * 2, Kirigami.Units.gridUnit * 30)
        spacing: Kirigami.Units.smallSpacing

        Kirigami.PlaceholderMessage {
            Layout.fillWidth: true
            Layout.bottomMargin: Kirigami.Units.largeSpacing
            icon.name: "dialog-messages"
            text: qsTr("Ask about your cameras")
            explanation: qsTr("Frigate's AI can search what was seen, recap a period, report camera status, or watch a camera for something.")
        }
        Repeater {
            model: start.count
            Question {
                required property int index
                readonly property string label: App.client.chatQuestions[index]?.label ?? ""
                readonly property string camera: App.client.chatQuestions[index]?.camera ?? ""
                text: label === "person" ? qsTr("Was anyone on %1 today?").arg(camera)
                    : qsTr("When was the last %1 on %2?").arg(label).arg(camera)
            }
        }
        Question {
            text: qsTr("What happened while I was away?")
            prompt: qsTr("What happened while I was away? Summarise the last 8 hours.")
        }
        Question {
            text: qsTr("What happened in the last hour?")
            prompt: qsTr("Show me the recent events from the last hour")
        }
        Question { text: qsTr("What is the status of my cameras?") }
        // A watch needs a condition: this one is put in the box to finish.
        Question {
            text: qsTr("Watch a camera…")
            icon.name: "view-visible"
            onClicked: {
                start.input.text = prompt
                start.input.cursorPosition = start.input.length
                start.input.forceActiveFocus()
            }
            prompt: qsTr("Watch the %1 camera and tell me when ").arg(App.client.cameraName(App.cameras[0] || ""))
        }
    }
}
