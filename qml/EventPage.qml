import QtQuick
import QtQuick.Controls as Controls
import QtQuick.Layouts
import org.kde.kirigami as Kirigami
import org.kde.kirigamiaddons.formcard as FormCard
import dev.johnmerchant.perch

// One tracked object: its snapshot or clip, details and actions.
Kirigami.Page {
    id: page
    required property var event
    padding: 0
    title: App.labelName(event.label) + " · " + App.cameraName(event.camera)

    property bool showClip: false
    readonly property var data_: event.data || {}
    readonly property real score: data_.top_score || event.top_score || data_.score || 0
    readonly property string subLabel: Array.isArray(event.sub_label) ? (event.sub_label[0] || "") : (event.sub_label || "")

    // Refresh: list results can be abbreviated.
    Component.onCompleted: App.get("/api/events/" + event.id, (ok, data) => { if (ok && data && data.id) page.event = data })

    actions: [
        Kirigami.Action {
            icon.name: page.showClip ? "view-preview" : "media-playback-start"
            text: page.showClip ? qsTr("Snapshot") : qsTr("Play Clip")
            enabled: page.event.has_clip
            onTriggered: page.showClip = !page.showClip
        },
        Kirigami.Action {
            icon.name: "view-history"
            text: qsTr("Show in History")
            onTriggered: applicationWindow().openHistory(page.event.camera, page.event.start_time)
        },
        Kirigami.Action {
            icon.name: "document-save"
            text: qsTr("Save Snapshot…")
            enabled: page.event.has_snapshot
            onTriggered: applicationWindow().saveFile("/api/events/" + page.event.id + "/snapshot.jpg?bbox=1",
                page.event.camera + "-" + page.event.label + "-" + page.event.id + ".jpg")
        },
        Kirigami.Action {
            icon.name: "document-save"
            text: qsTr("Save Clip…")
            enabled: page.event.has_clip
            onTriggered: applicationWindow().saveFile("/api/events/" + page.event.id + "/clip.mp4",
                page.event.camera + "-" + page.event.label + "-" + page.event.id + ".mp4")
        },
        Kirigami.Action {
            icon.name: "starred-symbolic"
            text: qsTr("Keep Forever")
            enabled: !page.event.retain_indefinitely
            displayHint: Kirigami.DisplayHint.AlwaysHide
            onTriggered: App.send("POST", "/api/events/" + page.event.id + "/retain", null, ok => {
                if (ok) page.event = Object.assign({}, page.event, { retain_indefinitely: true })
            })
        },
        Kirigami.Action {
            icon.name: "tag"
            text: qsTr("Set Sub-label…")
            displayHint: Kirigami.DisplayHint.AlwaysHide
            onTriggered: subLabelDialog.open()
        },
        Kirigami.Action {
            icon.name: "edit-delete"
            text: qsTr("Delete…")
            displayHint: Kirigami.DisplayHint.AlwaysHide
            onTriggered: deleteDialog.open()
        }
    ]

    Kirigami.PromptDialog {
        id: deleteDialog
        title: qsTr("Delete this tracked object?")
        subtitle: qsTr("Its snapshot and clip are deleted from Frigate.")
        standardButtons: Kirigami.Dialog.Cancel
        customFooterActions: Kirigami.Action {
            text: qsTr("Delete"); icon.name: "edit-delete"
            onTriggered: App.send("DELETE", "/api/events/", { event_ids: [page.event.id] }, ok => {
                deleteDialog.close()
                if (ok) applicationWindow().pageStack.pop()
                else App.showError(qsTr("Could not delete the tracked object."))
            })
        }
    }

    Kirigami.PromptDialog {
        id: subLabelDialog
        title: qsTr("Sub-label")
        standardButtons: Kirigami.Dialog.Ok | Kirigami.Dialog.Cancel
        Controls.TextField { id: subLabelField; text: page.subLabel; placeholderText: qsTr("e.g. a name") }
        onAccepted: App.send("POST", "/api/events/" + page.event.id + "/sub_label",
                             { subLabel: subLabelField.text, camera: page.event.camera }, ok => {
            if (ok) page.event = Object.assign({}, page.event, { sub_label: subLabelField.text })
            else App.showError(qsTr("Could not set the sub-label."))
        })
    }

    RowLayout {
        anchors.fill: parent
        spacing: 0

        Rectangle {
            Layout.fillWidth: true
            Layout.fillHeight: true
            color: "black"
            Image {
                anchors.fill: parent
                visible: !page.showClip
                fillMode: Image.PreserveAspectFit
                asynchronous: true
                source: page.event.has_snapshot ? App.image("/api/events/" + page.event.id + "/snapshot.jpg?bbox=1")
                                                : App.image("/api/events/" + page.event.id + "/thumbnail.webp")
            }
            Loader {
                anchors.fill: parent
                active: page.showClip
                sourceComponent: VideoView {
                    sources: [App.media("/api/events/" + page.event.id + "/clip.mp4")]
                    onFullscreenRequested: applicationWindow().fullscreen(sources, false, 0, player.position)
                }
            }
        }

        Kirigami.Separator { Layout.fillHeight: true }

        Controls.ScrollView {
            id: details
            Layout.preferredWidth: Kirigami.Units.gridUnit * 18
            Layout.fillHeight: true
            visible: page.width > Kirigami.Units.gridUnit * 36
            Controls.ScrollBar.horizontal.policy: Controls.ScrollBar.AlwaysOff
            ColumnLayout {
                width: details.availableWidth
                spacing: 0
                FormCard.FormHeader { title: qsTr("Details") }
                FormCard.FormCard {
                    FormCard.FormTextDelegate { text: qsTr("Object"); description: App.labelName(page.event.label) }
                    FormCard.FormDelegateSeparator { visible: page.subLabel !== "" }
                    FormCard.FormTextDelegate { visible: page.subLabel !== ""; text: qsTr("Sub-label"); description: page.subLabel }
                    FormCard.FormDelegateSeparator {}
                    FormCard.FormTextDelegate { text: qsTr("Score"); description: Math.round(page.score * 100) + "%" }
                    FormCard.FormDelegateSeparator {}
                    FormCard.FormTextDelegate { text: qsTr("Camera"); description: App.cameraName(page.event.camera) }
                    FormCard.FormDelegateSeparator {}
                    FormCard.FormTextDelegate { text: qsTr("Seen"); description: App.dateTime(page.event.start_time) }
                    FormCard.FormDelegateSeparator {}
                    FormCard.FormTextDelegate {
                        text: qsTr("Duration")
                        description: page.event.end_time ? App.duration(page.event.end_time - page.event.start_time) : qsTr("ongoing")
                    }
                    FormCard.FormDelegateSeparator { visible: (page.event.zones || []).length > 0 }
                    FormCard.FormTextDelegate {
                        visible: (page.event.zones || []).length > 0
                        text: qsTr("Zones"); description: (page.event.zones || []).map(App.labelName).join(", ")
                    }
                    FormCard.FormDelegateSeparator { visible: !!page.data_.description }
                    // Generative AI descriptions come as Markdown.
                    FormCard.FormTextDelegate {
                        visible: !!page.data_.description
                        text: qsTr("Description")
                    }
                    FormCard.FormSectionText {
                        visible: !!page.data_.description
                        text: page.data_.description || ""
                        textFormat: Text.MarkdownText
                        opacity: 0.8
                    }
                    FormCard.FormDelegateSeparator { visible: !!page.event.retain_indefinitely }
                    FormCard.FormTextDelegate {
                        visible: !!page.event.retain_indefinitely
                        icon.name: "starred-symbolic"; text: qsTr("Kept forever")
                    }
                }
            }
        }
    }
}
