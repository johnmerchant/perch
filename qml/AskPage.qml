pragma ComponentBehavior: Bound

import QtQuick
import QtQuick.Controls as Controls
import QtQuick.Layouts
import org.kde.kirigami as Kirigami
import dev.johnmerchant.perch

// Ask Frigate's generative AI about the cameras. Frigate runs the
// conversation: it calls its own tools (search, camera status, recaps, a
// VLM watch) and streams the answer back as newline-delimited JSON. The
// whole conversation, its system prompt and tool calls included, comes back
// with each turn and is sent again with the next, as Frigate's web UI does.
Kirigami.Page {
    id: page

    /// A conversation row's loader: the row (a `Row` from Rust) for the
    /// component it loads.
    component RowLoader: Loader {
        property var row
    }
    title: qsTr("Ask")
    padding: 0

    // The conversation lives in App, so it survives leaving the page; Rust
    // runs it (FrigateChat).
    readonly property FrigateChat chat: App.chat
    readonly property bool busy: chat.busy

    function ask(text: string): void { chat.ask(text) }
    Connections {
        target: page.chat
        function onAnswered(): void { watchList.send(); Qt.callLater(list.positionViewAtEnd) }
    }

    // ---- VLM watch -----------------------------------------------------------------

    /// The current VLM watch ({active, camera, condition, ...}), or null.
    readonly property var watch: watchList.ok && watchList.result.active ? watchList.result : null
    FrigateRequest { id: watchList; path: "/api/vlm/monitor" }
    FrigateRequest {
        id: unwatch
        method: "DELETE"; path: "/api/vlm/monitor"
        onFinished: watchList.send()
    }
    Timer {
        interval: 10000; repeat: true; triggeredOnStart: true
        running: page.visible && App.chatAvailable
        onTriggered: watchList.send()
    }
    Connections {
        target: App.client
        function onWatchTriggered(): void { watchList.send() }
    }

    actions: [
        Kirigami.Action {
            icon.name: "list-add"
            text: qsTr("New Conversation")
            enabled: !page.chat.empty
            onTriggered: page.chat.clear()
        }
    ]

    // ---- The page ------------------------------------------------------------------

    Kirigami.PlaceholderMessage {
        anchors.centerIn: parent
        width: parent.width - Kirigami.Units.gridUnit * 8
        visible: !App.chatAvailable
        icon.name: "dialog-messages"
        text: qsTr("Frigate has no chat model")
        explanation: qsTr("Give a generative AI provider the \"chat\" role in Frigate's configuration to ask about your cameras here.")
        helpfulAction: Kirigami.Action {
            icon.name: "help-contents"
            text: qsTr("Frigate's GenAI Documentation")
            onTriggered: Qt.openUrlExternally("https://docs.frigate.video/configuration/genai/")
        }
    }

    ColumnLayout {
        anchors.fill: parent
        spacing: 0
        visible: App.chatAvailable

        Kirigami.InlineMessage {
            Layout.fillWidth: true
            Layout.margins: Kirigami.Units.smallSpacing
            visible: !!page.watch
            type: Kirigami.MessageType.Information
            icon.name: "view-visible"
            text: page.watch
                ? qsTr("Watching %1 for: %2").arg(App.client.cameraName(page.watch.camera)).arg(page.watch.condition)
                  + (page.watch.last_reasoning ? "\n" + page.watch.last_reasoning : "")
                : ""
            actions: Kirigami.Action {
                icon.name: "process-stop"
                text: qsTr("Stop Watching")
                onTriggered: unwatch.send()
            }
        }

        ListView {
            id: list
            Layout.fillWidth: true
            Layout.fillHeight: true
            clip: true
            spacing: Kirigami.Units.largeSpacing
            topMargin: Kirigami.Units.largeSpacing
            bottomMargin: Kirigami.Units.largeSpacing
            model: page.chat.rows
            // Follow the answer as it streams in, unless scrolled up.
            property bool following: true
            onMovementEnded: following = atYEnd
            onContentHeightChanged: if (following) Qt.callLater(positionViewAtEnd)
            Controls.ScrollBar.vertical: Controls.ScrollBar {}

            delegate: RowLoader {
                required property var modelData
                width: ListView.view.width
                sourceComponent: modelData.kind === "user" ? userRow
                               : modelData.kind === "tools" ? toolsRow
                               : modelData.kind === "thinking" ? thinkingRow
                               : modelData.kind === "waiting" ? waitingRow
                               : answerRow
                row: modelData
            }

            Kirigami.PlaceholderMessage {
                anchors.centerIn: parent
                width: parent.width - Kirigami.Units.gridUnit * 6
                visible: list.count === 0
                icon.name: "dialog-messages"
                text: qsTr("Ask about your cameras")
                explanation: qsTr("Frigate's AI can search what was seen, recap a period, report camera status, or watch a camera for something.")
            }
        }

        // Starting points, as in Frigate's web UI.
        Flow {
            Layout.fillWidth: true
            Layout.leftMargin: Kirigami.Units.largeSpacing
            Layout.rightMargin: Kirigami.Units.largeSpacing
            Layout.bottomMargin: Kirigami.Units.smallSpacing
            spacing: Kirigami.Units.smallSpacing
            visible: page.chat.empty
            Repeater {
                // A watch needs a camera and a condition: that one is put
                // in the box to finish, the others are asked straight away.
                model: [
                    { label: qsTr("Recent events"), prompt: qsTr("Show me the recent events from the last hour"), edit: false },
                    { label: qsTr("Camera status"), prompt: qsTr("What is the status of my cameras?"), edit: false },
                    { label: qsTr("What happened while I was away?"), prompt: qsTr("What happened while I was away? Summarise the last 8 hours."), edit: false },
                    { label: qsTr("Watch a camera"), prompt: qsTr("Watch the %1 camera and tell me when ").arg(App.client.cameraName(App.cameras[0] || "")), edit: true }
                ]
                Controls.Button {
                    required property var modelData
                    text: modelData.label
                    onClicked: {
                        if (modelData.edit) {
                            input.text = modelData.prompt
                            input.cursorPosition = input.length
                            input.forceActiveFocus()
                        } else {
                            page.ask(modelData.prompt)
                        }
                    }
                }
            }
        }

        Kirigami.InlineMessage {
            Layout.fillWidth: true
            Layout.margins: Kirigami.Units.smallSpacing
            visible: page.chat.error !== ""
            type: Kirigami.MessageType.Error
            text: page.chat.error
            showCloseButton: true

        }

        Kirigami.Separator { Layout.fillWidth: true }

        // The attached tracked object, from "Ask About This".
        RowLayout {
            Layout.fillWidth: true
            Layout.leftMargin: Kirigami.Units.largeSpacing
            Layout.rightMargin: Kirigami.Units.largeSpacing
            Layout.topMargin: Kirigami.Units.smallSpacing
            visible: page.chat.attachment !== ""
            Image {
                Layout.preferredHeight: Kirigami.Units.gridUnit * 2
                Layout.preferredWidth: Kirigami.Units.gridUnit * 2
                fillMode: Image.PreserveAspectCrop
                source: App.client.image(page.chat.attachment !== "" ? "/api/events/" + page.chat.attachment + "/thumbnail.webp" : "")
            }
            Controls.Label {
                Layout.fillWidth: true
                text: qsTr("Asking about this tracked object")
                elide: Text.ElideRight
            }
            Controls.ToolButton {
                icon.name: "edit-delete-remove"
                text: qsTr("Remove")
                display: Controls.AbstractButton.IconOnly
                onClicked: page.chat.attachment = ""
                Controls.ToolTip.text: text
                Controls.ToolTip.visible: hovered
            }
        }

        RowLayout {
            Layout.fillWidth: true
            Layout.margins: Kirigami.Units.smallSpacing
            Controls.ScrollView {
                Layout.fillWidth: true
                Layout.maximumHeight: Kirigami.Units.gridUnit * 8
                Controls.TextArea {
                    id: input
                    placeholderText: qsTr("Ask about your cameras…")
                    wrapMode: TextEdit.Wrap
                    // Enter sends; Shift+Enter is a new line.
                    Keys.onReturnPressed: event => {
                        if (event.modifiers & Qt.ShiftModifier) { event.accepted = false; return }
                        page.ask(text); text = ""
                    }
                    Keys.onEnterPressed: event => Keys.returnPressed(event)
                }
            }
            Controls.Button {
                icon.name: page.busy ? "process-stop" : "document-send"
                text: page.busy ? qsTr("Stop") : qsTr("Send")
                enabled: page.busy || input.text.trim() !== ""
                onClicked: {
                    if (page.busy) page.chat.stop()
                    else { page.ask(input.text); input.text = "" }
                }
            }
        }
    }
    Component.onCompleted: if (App.chatAvailable) input.forceActiveFocus()

    // ---- Rows ------------------------------------------------------------------------

    Component {
        id: userRow
        Item {
            id: u
            readonly property var row: (parent as RowLoader).row
            implicitHeight: bubble.implicitHeight
            Rectangle {
                id: bubble
                anchors.right: parent.right
                anchors.rightMargin: Kirigami.Units.largeSpacing
                width: Math.min(parent.width * 0.8, userText.implicitWidth + Kirigami.Units.largeSpacing * 2
                                + (thumb.visible ? thumb.width + Kirigami.Units.smallSpacing : 0))
                implicitHeight: Math.max(userText.implicitHeight, thumb.visible ? thumb.height : 0) + Kirigami.Units.largeSpacing * 2
                radius: Kirigami.Units.cornerRadius * 2
                color: Qt.alpha(Kirigami.Theme.highlightColor, 0.25)
                Image {
                    id: thumb
                    visible: u.row.attached !== ""
                    anchors { left: parent.left; top: parent.top; margins: Kirigami.Units.largeSpacing }
                    width: Kirigami.Units.gridUnit * 2.5; height: width
                    fillMode: Image.PreserveAspectCrop
                    source: visible ? App.client.image("/api/events/" + u.row.attached + "/thumbnail.webp") : ""
                    MouseArea { anchors.fill: parent; cursorShape: Qt.PointingHandCursor; onClicked: App.window.openEventId(u.row.attached) }
                }
                Kirigami.SelectableLabel {
                    id: userText
                    anchors {
                        left: thumb.visible ? thumb.right : parent.left; right: parent.right; top: parent.top
                        margins: Kirigami.Units.largeSpacing
                    }
                    text: u.row.text
                    wrapMode: Text.Wrap
                }
            }
        }
    }

    Component {
        id: answerRow
        Kirigami.SelectableLabel {
            leftPadding: Kirigami.Units.largeSpacing
            rightPadding: Kirigami.Units.largeSpacing * 3
            text: (parent as RowLoader).row.text
            textFormat: Text.MarkdownText
            wrapMode: Text.Wrap
            onLinkActivated: link => Qt.openUrlExternally(link)
        }
    }

    Component {
        id: thinkingRow
        Controls.Label {
            leftPadding: Kirigami.Units.largeSpacing
            rightPadding: Kirigami.Units.largeSpacing * 3
            text: qsTr("Thinking…") + "\n" + (parent as RowLoader).row.text.slice(-400)
            wrapMode: Text.Wrap
            opacity: 0.6
            font: Kirigami.Theme.smallFont
        }
    }

    Component {
        id: waitingRow
        RowLayout {
            Controls.BusyIndicator { Layout.leftMargin: Kirigami.Units.largeSpacing; running: true; implicitHeight: Kirigami.Units.gridUnit * 1.5; implicitWidth: implicitHeight }
            Controls.Label { text: qsTr("Asking Frigate…"); opacity: 0.7 }
        }
    }

    // The tools Frigate called, and the tracked objects they found.
    Component {
        id: toolsRow
        ColumnLayout {
            id: tools
            readonly property var row: (parent as RowLoader).row
            spacing: Kirigami.Units.smallSpacing
            Controls.Label {
                Layout.leftMargin: Kirigami.Units.largeSpacing
                text: qsTr("Used: %1").arg(tools.row.names.map(n => n.replace(/_/g, " ")).join(", "))
                opacity: 0.6
                font: Kirigami.Theme.smallFont
            }
            Flow {
                Layout.fillWidth: true
                Layout.leftMargin: Kirigami.Units.largeSpacing
                Layout.rightMargin: Kirigami.Units.largeSpacing
                spacing: Kirigami.Units.smallSpacing
                visible: tools.row.found.length > 0
                Repeater {
                    model: tools.row.found.slice(0, 12)
                    Controls.ItemDelegate {
                        id: found
                        required property string modelData
                        padding: 0
                        width: Kirigami.Units.gridUnit * 6
                        height: width * 9 / 16
                        onClicked: App.window.openEventId(modelData)
                        Controls.ToolTip.text: qsTr("Open this tracked object")
                        Controls.ToolTip.visible: hovered
                        contentItem: Rectangle {
                            color: "black"
                            radius: Kirigami.Units.cornerRadius
                            clip: true
                            Image {
                                anchors.fill: parent
                                fillMode: Image.PreserveAspectCrop
                                asynchronous: true
                                source: App.client.image("/api/events/" + found.modelData + "/thumbnail.webp")
                            }
                        }
                    }
                }
            }
        }
    }
}
