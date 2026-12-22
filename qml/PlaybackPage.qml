pragma ComponentBehavior: Bound

import QtQuick
import QtQuick.Controls as Controls
import QtQuick.Layouts
import org.kde.kirigami as Kirigami
import org.kde.kirigamiaddons.formcard as FormCard
import dev.johnmerchant.perch

// A recorded moment: a review segment, with its details and actions.
Kirigami.Page {
    id: page
    required property var review
    padding: 0
    title: (App.client.labelsText(review) || qsTr("Motion")) + " · " + App.client.cameraName(review.camera)

    // Frigate's own UI starts a few seconds early.
    readonly property real padStart: 5
    readonly property real start: review.start_time - padStart
    readonly property real end: (review.end_time || Date.now() / 1000) + 5

    // Watching an item reviews it, as in Frigate's own UI. (PERCH_PAGE test
    // runs leave the server's data alone.)
    Component.onCompleted: if (!review.has_been_reviewed && App.client.env("PERCH_PAGE") === "") App.client.markReviewed([review.id])

    readonly property int preRollClip: App.preRoll.clipFor(review.id, App.preRoll.revision)

    actions: [
        Kirigami.Action {
            icon.name: "media-seek-backward"
            text: qsTr("What Led Up to This")
            visible: page.preRollClip !== 0
            onTriggered: App.window.pageStack.push(Qt.resolvedUrl("PreRollPage.qml"), { camera: page.review.camera, kept: page.preRollClip })
        },
        Kirigami.Action {
            icon.name: "view-history"
            text: qsTr("Show in History")
            onTriggered: App.window.openHistory(page.review.camera, page.review.start_time)
        },
        Kirigami.Action {
            icon.name: "document-export"
            text: qsTr("Export…")
            onTriggered: App.window.exportRange(page.review.camera, page.start, page.end)
        },
        Kirigami.Action {
            icon.name: "document-save"
            text: qsTr("Save Clip…")
            onTriggered: App.window.saveFile("/api/review/" + page.review.id + "/clip.mp4",
                page.review.camera + "-" + Qt.formatDateTime(new Date(page.review.start_time * 1000), "yyyyMMdd-HHmmss") + ".mp4")
        },
        Kirigami.Action {
            icon.name: "emblem-shared-symbolic"
            text: qsTr("Share Clip…")
            visible: App.shareAvailable
            onTriggered: App.window.share("/api/review/" + page.review.id + "/clip.mp4",
                page.review.camera + "-" + Qt.formatDateTime(new Date(page.review.start_time * 1000), "yyyyMMdd-HHmmss") + ".mp4",
                "video/mp4")
        },
        Kirigami.Action {
            icon.name: "mail-mark-unread"
            text: qsTr("Mark Unreviewed")
            displayHint: Kirigami.DisplayHint.AlwaysHide
            onTriggered: unmark.sendTo("POST", "/api/reviews/viewed", { ids: [page.review.id], reviewed: false })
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
        title: qsTr("Delete this review item?")
        subtitle: qsTr("Its recordings are kept; only the review item goes.")
        standardButtons: Kirigami.Dialog.Cancel
        customFooterActions: Kirigami.Action {
            text: qsTr("Delete")
            icon.name: "edit-delete"
            onTriggered: { deleteDialog.close(); deletion.sendTo("POST", "/api/reviews/delete", { ids: [page.review.id] }) }
        }
    }
    FrigateRequest { id: unmark; onFinished: App.client.refreshSummary() }
    FrigateRequest {
        id: deletion
        onFinished: deletion.ok ? App.window.pageStack.pop() : App.errorRaised(qsTr("Could not delete the review item."))
    }

    RowLayout {
        anchors.fill: parent
        spacing: 0

        VideoView {
            id: video
            Layout.fillWidth: true
            Layout.fillHeight: true
            sources: App.client.recordingSources(page.review.camera, page.start, page.end)
            startTime: page.start
            shape: App.client.cameraAspect(page.review.camera)
            // Frigate's AI title, when it wrote one.
            recordingOf: summary.meta?.title || qsTr("%1 detected").arg(App.client.labelsText(page.review) || qsTr("Motion"))
            recordingCamera: page.review.camera
            fallbackImage: App.client.image(App.client.filePath(page.review.thumb_path))
            onFullscreenRequested: App.window.fullscreen(sources, false, page.start, player.position, recordingOf, recordingCamera)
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
                    FormCard.FormTextDelegate { text: qsTr("Severity"); description: page.review.severity === "alert" ? qsTr("Alert") : qsTr("Detection") }
                    FormCard.FormDelegateSeparator {}
                    FormCard.FormTextDelegate { text: qsTr("Camera"); description: App.client.cameraName(page.review.camera) }
                    FormCard.FormDelegateSeparator {}
                    FormCard.FormTextDelegate { text: qsTr("Started"); description: App.dateTime(page.review.start_time) }
                    FormCard.FormDelegateSeparator {}
                    FormCard.FormTextDelegate {
                        text: qsTr("Duration")
                        description: page.review.end_time ? App.duration(page.review.end_time - page.review.start_time) : qsTr("ongoing")
                    }
                    FormCard.FormDelegateSeparator {}
                    FormCard.FormTextDelegate { text: qsTr("Objects"); description: (App.client.labelsText(page.review) || qsTr("Motion")) }
                    FormCard.FormDelegateSeparator { visible: zonesText.description !== "" }
                    FormCard.FormTextDelegate {
                        id: zonesText
                        visible: description !== ""
                        text: qsTr("Zones")
                        description: App.client.labelNamesText((page.review.data && page.review.data.zones) || [])
                    }
                    FormCard.FormDelegateSeparator { visible: summary.visible }
                    FormCard.FormTextDelegate {
                        id: summary
                        readonly property var meta: page.review.data && page.review.data.metadata
                        visible: !!(meta && (meta.scene || meta.title))
                        text: meta && meta.title ? meta.title : qsTr("Summary")
                    }
                    // Generative AI summaries come as Markdown.
                    FormCard.FormSectionText {
                        visible: summary.visible
                        text: summary.meta ? (summary.meta.scene || "") : ""
                        textFormat: Text.MarkdownText
                        opacity: 0.8
                    }
                    FormCard.FormDelegateSeparator { visible: summary.visible }
                    FormCard.FormTextDelegate {
                        visible: summary.visible
                        readonly property int level: summary.meta ? (summary.meta.potential_threat_level || 0) : 0
                        icon.name: level > 1 ? "security-low" : level > 0 ? "security-medium" : "security-high"
                        text: qsTr("Assessment")
                        description: (level > 1 ? qsTr("Threat") : level > 0 ? qsTr("Suspicious") : qsTr("Normal activity"))
                            + (summary.meta && summary.meta.confidence ? qsTr(" · %1% confident").arg(Math.round(summary.meta.confidence * 100)) : "")
                    }
                    FormCard.FormSectionText {
                        visible: !!(summary.meta && summary.meta.other_concerns && summary.meta.other_concerns.length)
                        text: summary.meta && summary.meta.other_concerns ? qsTr("Concerns: %1").arg([].concat(summary.meta.other_concerns).join("; ")) : ""
                        wrapMode: Text.Wrap
                    }
                }
                FormCard.FormHeader {
                    title: qsTr("What the AI Saw")
                    visible: observationRepeater.count > 0
                }
                FormCard.FormCard {
                    visible: observationRepeater.count > 0
                    Repeater {
                        id: observationRepeater
                        model: App.client.texts(summary.meta ? summary.meta.observations : [])
                        FormCard.FormSectionText {
                            required property string modelData
                            text: "• " + modelData
                            wrapMode: Text.Wrap
                        }
                    }
                }
                FormCard.FormHeader {
                    title: qsTr("Tracked Objects")
                    visible: objectRepeater.count > 0
                }
                FormCard.FormCard {
                    visible: objectRepeater.count > 0
                    Repeater {
                        id: objectRepeater
                        model: (page.review.data && page.review.data.detections) || []
                        FormCard.FormButtonDelegate {
                            required property string modelData
                            text: qsTr("Tracked object")
                            description: modelData
                            icon.name: "search"
                            onClicked: App.window.openEventId(modelData)
                        }
                    }
                }
            }
        }
    }
}
