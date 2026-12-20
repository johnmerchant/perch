pragma ComponentBehavior: Bound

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
    title: App.client.labelName(event.label) + " · " + App.client.cameraName(event.camera)

    property bool showClip: false
    readonly property var data_: event.data || {}
    readonly property real score: App.client.eventScore(event)
    readonly property string subLabel: App.client.subLabel(event)
    readonly property string plate: App.client.plate(event)

    // The whole event from Frigate, again after each change: list results
    // can be abbreviated.
    FrigateRequest {
        id: refresh
        auto: true
        path: "/api/events/" + page.event.id
        onFinished: if (refresh.ok && refresh.result.id) page.event = refresh.result
    }
    // Changes: each refreshes the event when it is done, or says why not.
    FrigateRequest {
        id: change
        property string failure
        property bool leave: false // go back once it is done
        onFinished: change.ok ? (change.leave ? App.window.pageStack.pop() : refresh.send())
                              : App.errorRaised(change.failure + (change.error ? " " + change.error : ""))
    }
    function act(method: string, path: string, body: var, failure: string): void {
        change.failure = failure
        change.leave = method === "DELETE"
        change.sendTo(method, path, body)
    }

    // Stop keeping it forever (a DELETE that leaves the page open).
    FrigateRequest {
        id: unkeep
        onFinished: unkeep.ok ? refresh.send() : App.errorRaised(qsTr("Could not change the tracked object.") + " " + unkeep.error)
    }
    // QML has no clipboard but a text editor's.
    TextEdit { id: clipboard; visible: false }

    // A new generative AI description (regenerated here or elsewhere).
    property bool regenerating: false
    Connections {
        target: App.client
        function onDescriptionUpdated(u: var): void {
            if (u.id === page.event.id) { page.regenerating = false; refresh.send() }
        }
    }
    function regenerate(source: string): void {
        regenerating = true
        regeneration.sendTo("PUT", "/api/events/" + event.id + "/description/regenerate" + App.client.query({ source: source, force: true }), undefined)
    }
    FrigateRequest {
        id: regeneration
        onFinished: if (!regeneration.ok) {
            page.regenerating = false
            App.errorRaised(regeneration.error || qsTr("Could not regenerate the description."))
        }
    }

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
            onTriggered: App.window.openHistory(page.event.camera, page.event.start_time)
        },
        Kirigami.Action {
            icon.name: "document-save"
            text: qsTr("Save Snapshot…")
            enabled: page.event.has_snapshot
            onTriggered: App.window.saveFile("/api/events/" + page.event.id + "/snapshot.jpg?bbox=1",
                page.event.camera + "-" + page.event.label + "-" + page.event.id + ".jpg")
        },
        Kirigami.Action {
            icon.name: "document-save"
            text: qsTr("Save Clip…")
            enabled: page.event.has_clip
            onTriggered: App.window.saveFile("/api/events/" + page.event.id + "/clip.mp4",
                page.event.camera + "-" + page.event.label + "-" + page.event.id + ".mp4")
        },
        Kirigami.Action {
            icon.name: "emblem-shared-symbolic"
            text: qsTr("Share")
            visible: App.shareAvailable
            Kirigami.Action {
                text: qsTr("Snapshot…")
                enabled: page.event.has_snapshot
                onTriggered: App.window.share("/api/events/" + page.event.id + "/snapshot.jpg?bbox=1",
                    page.event.camera + "-" + page.event.label + "-" + Qt.formatDateTime(new Date(page.event.start_time * 1000), "yyyyMMdd-HHmmss") + ".jpg",
                    "image/jpeg")
            }
            Kirigami.Action {
                text: qsTr("Clip…")
                enabled: page.event.has_clip
                onTriggered: App.window.share("/api/events/" + page.event.id + "/clip.mp4",
                    page.event.camera + "-" + page.event.label + "-" + Qt.formatDateTime(new Date(page.event.start_time * 1000), "yyyyMMdd-HHmmss") + ".mp4",
                    "video/mp4")
            }
        },
        Kirigami.Action {
            icon.name: "search"
            text: qsTr("Find Similar")
            visible: App.semanticSearch
            displayHint: Kirigami.DisplayHint.AlwaysHide
            onTriggered: App.window.go("explore", { similarTo: page.event.id, range: 4 })
        },
        Kirigami.Action {
            icon.name: "starred-symbolic"
            text: qsTr("Keep Forever")
            visible: !page.event.retain_indefinitely
            displayHint: Kirigami.DisplayHint.AlwaysHide
            onTriggered: page.act("POST", "/api/events/" + page.event.id + "/retain", undefined, qsTr("Could not keep the tracked object."))
        },
        Kirigami.Action {
            icon.name: "non-starred-symbolic"
            text: qsTr("Stop Keeping Forever")
            visible: !!page.event.retain_indefinitely
            displayHint: Kirigami.DisplayHint.AlwaysHide
            onTriggered: unkeep.sendTo("DELETE", "/api/events/" + page.event.id + "/retain", undefined)
        },
        Kirigami.Action {
            icon.name: "edit-copy"
            text: qsTr("Copy ID")
            displayHint: Kirigami.DisplayHint.AlwaysHide
            onTriggered: { clipboard.text = page.event.id; clipboard.selectAll(); clipboard.copy() }
        },
        Kirigami.Action {
            icon.name: "tag"
            text: qsTr("Set Sub-label…")
            displayHint: Kirigami.DisplayHint.AlwaysHide
            onTriggered: subLabelDialog.open()
        },
        Kirigami.Action {
            icon.name: "dialog-messages"
            text: qsTr("Ask About This")
            visible: App.chatAvailable
            onTriggered: App.window.askAbout(page.event.id)
        },
        Kirigami.Action {
            icon.name: "view-refresh"
            text: qsTr("Regenerate Description")
            visible: App.descriptionsAvailable
            enabled: !page.regenerating
            displayHint: Kirigami.DisplayHint.AlwaysHide
            Kirigami.Action {
                text: qsTr("From Thumbnails")
                onTriggered: page.regenerate("thumbnails")
            }
            Kirigami.Action {
                text: qsTr("From Snapshot")
                enabled: page.event.has_snapshot
                onTriggered: page.regenerate("snapshot")
            }
        },
        Kirigami.Action {
            icon.name: "document-edit"
            text: qsTr("Edit Description…")
            displayHint: Kirigami.DisplayHint.AlwaysHide
            onTriggered: descriptionDialog.open()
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
            onTriggered: {
                deleteDialog.close()
                page.act("DELETE", "/api/events/", { event_ids: [page.event.id] }, qsTr("Could not delete the tracked object."))
            }
        }
    }

    Kirigami.PromptDialog {
        id: descriptionDialog
        title: qsTr("Description")
        standardButtons: Kirigami.Dialog.Ok | Kirigami.Dialog.Cancel
        preferredWidth: Kirigami.Units.gridUnit * 28
        onOpened: descriptionField.text = page.data_.description || ""
        Controls.TextArea {
            id: descriptionField
            wrapMode: TextEdit.Wrap
            implicitHeight: Kirigami.Units.gridUnit * 10
        }
        onAccepted: page.act("POST", "/api/events/" + page.event.id + "/description",
                             { description: descriptionField.text }, qsTr("Could not save the description."))
    }

    Kirigami.PromptDialog {
        id: subLabelDialog
        title: qsTr("Sub-label")
        standardButtons: Kirigami.Dialog.Ok | Kirigami.Dialog.Cancel
        Controls.TextField { id: subLabelField; text: page.subLabel; placeholderText: qsTr("e.g. a name") }
        onAccepted: page.act("POST", "/api/events/" + page.event.id + "/sub_label",
                             { subLabel: subLabelField.text, camera: page.event.camera }, qsTr("Could not set the sub-label."))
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
                source: page.event.has_snapshot ? App.client.image("/api/events/" + page.event.id + "/snapshot.jpg?bbox=1")
                                                : App.client.image("/api/events/" + page.event.id + "/thumbnail.webp")
            }
            Loader {
                anchors.fill: parent
                active: page.showClip
                sourceComponent: VideoView {
                    sources: [App.client.mediaUrl("/api/events/" + page.event.id + "/clip.mp4")]
                    onFullscreenRequested: App.window.fullscreen(sources, false, 0, player.position)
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
                    FormCard.FormTextDelegate { text: qsTr("Object"); description: App.client.labelName(page.event.label) }
                    FormCard.FormDelegateSeparator { visible: page.subLabel !== "" }
                    FormCard.FormTextDelegate { visible: page.subLabel !== ""; text: qsTr("Sub-label"); description: page.subLabel }
                    FormCard.FormDelegateSeparator { visible: page.plate !== "" }
                    FormCard.FormTextDelegate {
                        visible: page.plate !== ""
                        text: qsTr("License plate")
                        description: page.data_.recognized_license_plate_score
                            ? qsTr("%1 (%2%)").arg(page.plate).arg(Math.round(page.data_.recognized_license_plate_score * 100))
                            : page.plate
                    }
                    FormCard.FormDelegateSeparator {}
                    FormCard.FormTextDelegate { text: qsTr("Score"); description: Math.round(page.score * 100) + "%" }
                    FormCard.FormDelegateSeparator {}
                    FormCard.FormTextDelegate { text: qsTr("Camera"); description: App.client.cameraName(page.event.camera) }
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
                        text: qsTr("Zones"); description: App.client.labelNamesText(page.event.zones || [])
                    }
                    FormCard.FormDelegateSeparator { visible: page.regenerating }
                    FormCard.FormTextDelegate {
                        visible: page.regenerating
                        text: qsTr("Writing a new description…")
                        trailing: Controls.BusyIndicator { running: page.regenerating }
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
