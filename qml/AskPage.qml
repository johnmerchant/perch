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
    title: qsTr("Ask")
    padding: 0

    // The conversation lives in App, so it survives leaving the page.
    readonly property var chain: streamChain.length ? streamChain : App.chat
    property var streamChain: []
    property string streamText: ""
    property string streamReasoning: ""
    property int streamId: -1
    readonly property bool busy: streamId >= 0
    property string error: ""

    /// The current VLM watch, from /api/vlm/monitor ({active, camera, condition, ...}).
    property var watch: null

    // ---- Sending ---------------------------------------------------------------

    function ask(text) {
        text = text.trim()
        if (text === "" || busy)
            return
        if (App.chatAttachment !== "") {
            // Frigate's own convention: the model fetches the object itself.
            text = "[attached_event:" + App.chatAttachment + "]\n\n" + text
            App.chatAttachment = ""
        }
        submit(App.chat.concat([{ role: "user", content: text }]))
    }

    function submit(messages) {
        error = ""
        streamText = ""
        streamReasoning = ""
        streamChain = messages
        let chain = messages
        let failed = false
        streamId = App.stream("POST", "/api/chat/completion", { messages: wire(messages), stream: true }, chunk => {
            if (chunk.type === "content") page.streamText += chunk.delta || ""
            else if (chunk.type === "reasoning") page.streamReasoning += chunk.delta || ""
            else if (chunk.type === "messages" && Array.isArray(chunk.messages)) { chain = chunk.messages; page.streamChain = chain }
            else if (chunk.type === "error") { failed = true; page.error = chunk.error || chunk.message || qsTr("Frigate could not answer.") }
        }, (ok, data, status) => {
            streamId = -1
            if (!ok) {
                failed = true
                error = status === 0 ? String(data || qsTr("Stopped."))
                      : (data && (data.error || data.message)) || qsTr("Frigate answered HTTP %1.").arg(status)
            }
            const last = chain[chain.length - 1]
            if (!failed && last && last.role === "assistant")
                App.chat = chain
            else if (!failed && streamText !== "")
                App.chat = chain.concat([{ role: "assistant", content: streamText }])
            streamChain = []
            streamText = ""
            streamReasoning = ""
            watchPoll.restart()
            Qt.callLater(list.positionViewAtEnd)
        })
    }

    // Only what Frigate's request takes.
    function wire(messages) {
        return messages.map(m => {
            const w = { role: m.role, content: m.content === undefined ? null : m.content }
            if (m.tool_call_id) w.tool_call_id = m.tool_call_id
            if (m.name) w.name = m.name
            if (m.tool_calls) w.tool_calls = m.tool_calls
            return w
        })
    }

    function stop() { if (busy) App.cancel(streamId) }

    function newConversation() {
        stop()
        App.chat = []
        error = ""
    }

    // ---- What to show ------------------------------------------------------------

    // The tracked objects a tool call found: search_objects answers with a
    // list of them, find_similar_objects with {anchor, results}.
    function foundObjects(toolCalls, responses) {
        const ids = []
        for (const tc of toolCalls || []) {
            const name = tc.function ? tc.function.name : tc.name
            const response = responses[tc.id]
            if (!response)
                continue
            let parsed
            try { parsed = JSON.parse(response) } catch (e) { continue }
            const items = name === "search_objects" ? parsed
                        : name === "find_similar_objects" ? (parsed && parsed.results) : null
            for (const it of Array.isArray(items) ? items : [])
                if (it && typeof it.id === "string" && ids.indexOf(it.id) < 0)
                    ids.push(it.id)
        }
        return ids
    }

    function toolNames(toolCalls) {
        return (toolCalls || []).map(tc => (tc.function ? tc.function.name : tc.name) || "").filter(n => n)
    }

    // The conversation as rows: what was asked, the tools Frigate used and
    // what they found, and the answers. System and tool messages stay out.
    readonly property var rows: {
        const responses = {}
        for (const m of chain)
            if (m.role === "tool" && m.tool_call_id)
                responses[m.tool_call_id] = typeof m.content === "string" ? m.content : JSON.stringify(m.content)
        const out = []
        for (const m of chain) {
            if (m.role === "user") {
                const text = typeof m.content === "string" ? m.content : ""
                const match = text.match(/^\[attached_event:([^\]]+)\]\n\n/)
                out.push({ kind: "user", text: match ? text.substring(match[0].length) : text, attached: match ? match[1] : "" })
            } else if (m.role === "assistant") {
                if (m.tool_calls && m.tool_calls.length)
                    out.push({ kind: "tools", names: toolNames(m.tool_calls), found: foundObjects(m.tool_calls, responses) })
                if (typeof m.content === "string" && m.content.trim() !== "")
                    out.push({ kind: "answer", text: m.content })
            }
        }
        if (busy) {
            if (streamReasoning !== "" && streamText === "")
                out.push({ kind: "thinking", text: streamReasoning })
            out.push({ kind: streamText !== "" ? "answer" : "waiting", text: streamText })
        }
        return out
    }

    // ---- VLM watch -----------------------------------------------------------------

    function refreshWatch() {
        if (!App.chatAvailable) return
        App.get("/api/vlm/monitor", (ok, data) => { page.watch = ok && data && data.active ? data : null })
    }
    Timer {
        id: watchPoll
        interval: 10000; repeat: true; triggeredOnStart: true
        running: page.visible && App.chatAvailable
        onTriggered: page.refreshWatch()
    }
    Connections {
        target: App
        function onWatchTriggered() { page.refreshWatch() }
    }

    actions: [
        Kirigami.Action {
            icon.name: "list-add"
            text: qsTr("New Conversation")
            enabled: App.chat.length > 0 || page.busy
            onTriggered: page.newConversation()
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
                ? qsTr("Watching %1 for: %2").arg(App.cameraName(page.watch.camera)).arg(page.watch.condition)
                  + (page.watch.last_reasoning ? "\n" + page.watch.last_reasoning : "")
                : ""
            actions: Kirigami.Action {
                icon.name: "process-stop"
                text: qsTr("Stop Watching")
                onTriggered: App.send("DELETE", "/api/vlm/monitor", null, () => page.refreshWatch())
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
            model: page.rows
            // Follow the answer as it streams in, unless scrolled up.
            property bool following: true
            onMovementEnded: following = atYEnd
            onContentHeightChanged: if (following) Qt.callLater(positionViewAtEnd)
            Controls.ScrollBar.vertical: Controls.ScrollBar {}

            delegate: Loader {
                required property var modelData
                width: ListView.view.width
                sourceComponent: modelData.kind === "user" ? userRow
                               : modelData.kind === "tools" ? toolsRow
                               : modelData.kind === "thinking" ? thinkingRow
                               : modelData.kind === "waiting" ? waitingRow
                               : answerRow
                property var row: modelData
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
            visible: App.chat.length === 0 && !page.busy
            Repeater {
                // A watch needs a camera and a condition: that one is put
                // in the box to finish, the others are asked straight away.
                model: [
                    { label: qsTr("Recent events"), prompt: qsTr("Show me the recent events from the last hour"), edit: false },
                    { label: qsTr("Camera status"), prompt: qsTr("What is the status of my cameras?"), edit: false },
                    { label: qsTr("What happened while I was away?"), prompt: qsTr("What happened while I was away? Summarise the last 8 hours."), edit: false },
                    { label: qsTr("Watch a camera"), prompt: qsTr("Watch the %1 camera and tell me when ").arg(App.cameraName(App.cameras[0] || "")), edit: true }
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
            visible: page.error !== ""
            type: Kirigami.MessageType.Error
            text: page.error
            showCloseButton: true
            onVisibleChanged: if (!visible) page.error = ""
        }

        Kirigami.Separator { Layout.fillWidth: true }

        // The attached tracked object, from "Ask About This".
        RowLayout {
            Layout.fillWidth: true
            Layout.leftMargin: Kirigami.Units.largeSpacing
            Layout.rightMargin: Kirigami.Units.largeSpacing
            Layout.topMargin: Kirigami.Units.smallSpacing
            visible: App.chatAttachment !== ""
            Image {
                Layout.preferredHeight: Kirigami.Units.gridUnit * 2
                Layout.preferredWidth: Kirigami.Units.gridUnit * 2
                fillMode: Image.PreserveAspectCrop
                source: App.chatAttachment !== "" ? App.image("/api/events/" + App.chatAttachment + "/thumbnail.webp") : ""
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
                onClicked: App.chatAttachment = ""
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
                    if (page.busy) page.stop()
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
            readonly property var row: parent.row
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
                    source: visible ? App.image("/api/events/" + u.row.attached + "/thumbnail.webp") : ""
                    MouseArea { anchors.fill: parent; cursorShape: Qt.PointingHandCursor; onClicked: applicationWindow().openEventId(u.row.attached) }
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
            text: parent.row.text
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
            text: qsTr("Thinking…") + "\n" + parent.row.text.slice(-400)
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
            readonly property var row: parent.row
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
                        required property string modelData
                        padding: 0
                        width: Kirigami.Units.gridUnit * 6
                        height: width * 9 / 16
                        onClicked: applicationWindow().openEventId(modelData)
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
                                source: App.image("/api/events/" + modelData + "/thumbnail.webp")
                            }
                        }
                    }
                }
            }
        }
    }
}
