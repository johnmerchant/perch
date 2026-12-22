pragma ComponentBehavior: Bound

import QtQuick
import QtQuick.Controls as Controls
import QtQuick.Layouts
import QtQuick.Shapes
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
    property bool showPath: true
    /// Where the clip starts playing (seconds in), when it opens.
    property real clipFrom: -1
    /// The lifecycle step pointed at: its box is shown on the snapshot.
    property int pointedStep: -1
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
    // Where it went: its path, and its lifecycle from Frigate's timeline.
    MovementModel {
        id: movement
        view: "tracks"
        object: page.event
        colours: App.settings.labelColours
        drawWidth: overlay.width
        drawHeight: overlay.height
    }
    FrigateRequest {
        id: timelineRequest
        auto: true
        path: "/api/timeline" + App.client.query({ source_id: page.event.id, limit: 500 })
    }
    MovementModel {
        id: lifecycle
        view: "lifecycle"
        timeline: timelineRequest.ok ? timelineRequest.result : []
        clipStart: page.event.start_time
        drawWidth: overlay.width
        drawHeight: overlay.height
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
            onTriggered: { page.clipFrom = -1; page.showClip = !page.showClip }
        },
        Kirigami.Action {
            icon.name: "draw-path"
            text: qsTr("Show Path")
            checkable: true
            checked: page.showPath
            visible: movement.count > 0
            enabled: !page.showClip
            displayHint: Kirigami.DisplayHint.AlwaysHide
            onToggled: page.showPath = checked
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
            color: Kirigami.Theme.backgroundColor
            // The clip while it plays, else the snapshot.
            ClipDrag {
                enabled: page.event.has_clip || page.event.has_snapshot
                picture: App.client.image("/api/events/" + page.event.id + "/thumbnail.webp")
                onPulled: App.window.dragOut.source.trackedObject(page.event, App.client.cameraName(page.event.camera), !page.showClip)
            }
            Image {
                id: snapshot
                anchors.fill: parent
                visible: !page.showClip
                fillMode: Image.PreserveAspectFit
                asynchronous: true
                // The whole frame (crop=0), so the path lands where it was.
                source: page.event.has_snapshot ? App.client.image("/api/events/" + page.event.id + "/snapshot.jpg?bbox=1&crop=0")
                                                : App.client.image("/api/events/" + page.event.id + "/thumbnail.webp")
            }
            // The path over the snapshot as painted: first seen, the way it
            // went, last seen.
            Item {
                id: overlay
                anchors.centerIn: parent
                width: snapshot.paintedWidth
                height: snapshot.paintedHeight
                visible: !page.showClip && page.event.has_snapshot
                Repeater {
                    model: page.showPath ? movement : null
                    Item {
                        id: trail
                        required property string path
                        required property string arrow
                        required property color colour
                        required property point startPoint
                        required property point endPoint
                        required property bool hasPath
                        anchors.fill: parent
                        visible: trail.hasPath
                        Shape {
                            anchors.fill: parent
                            preferredRendererType: Shape.CurveRenderer
                            ShapePath {
                                strokeColor: Qt.rgba(0, 0, 0, 0.5)
                                strokeWidth: 6
                                fillColor: "transparent"
                                capStyle: ShapePath.RoundCap
                                joinStyle: ShapePath.RoundJoin
                                PathSvg { path: trail.path }
                            }
                            ShapePath {
                                strokeColor: trail.colour
                                strokeWidth: 3
                                fillColor: "transparent"
                                capStyle: ShapePath.RoundCap
                                joinStyle: ShapePath.RoundJoin
                                PathSvg { path: trail.path }
                            }
                            ShapePath {
                                strokeColor: Qt.rgba(0, 0, 0, 0.5)
                                strokeWidth: 1
                                fillColor: trail.colour
                                PathSvg { path: trail.arrow }
                            }
                        }
                        Rectangle {
                            x: trail.startPoint.x - width / 2
                            y: trail.startPoint.y - height / 2
                            width: Kirigami.Units.gridUnit * 0.75
                            height: width
                            radius: width / 2
                            color: Kirigami.Theme.positiveTextColor
                            border.color: "white"
                            border.width: 2
                        }
                        Rectangle {
                            x: trail.endPoint.x - width / 2
                            y: trail.endPoint.y - height / 2
                            width: Kirigami.Units.gridUnit * 0.75
                            height: width
                            radius: width / 2
                            color: Kirigami.Theme.negativeTextColor
                            border.color: "white"
                            border.width: 2
                        }
                    }
                }
                // The box of the lifecycle step pointed at.
                Repeater {
                    model: lifecycle
                    Rectangle {
                        id: stepBox
                        required property int index
                        required property rect box
                        required property bool hasBox
                        visible: stepBox.hasBox && stepBox.index === page.pointedStep
                        x: stepBox.box.x
                        y: stepBox.box.y
                        width: stepBox.box.width
                        height: stepBox.box.height
                        color: "transparent"
                        border.color: Kirigami.Theme.highlightColor
                        border.width: 2
                    }
                }
            }
            Loader {
                id: clipLoader
                anchors.fill: parent
                active: page.showClip
                sourceComponent: VideoView {
                    sources: [App.client.mediaUrl("/api/events/" + page.event.id + "/clip.mp4")]
                    startTime: page.event.start_time
                    startPosition: page.clipFrom
                    shape: App.client.cameraAspect(page.event.camera)
                    recordingOf: qsTr("%1 detected").arg(page.subLabel || App.client.labelName(page.event.label))
                    recordingCamera: page.event.camera
                    onFullscreenRequested: App.window.fullscreen(sources, false, page.event.start_time, player.position, recordingOf, recordingCamera)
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

                FormCard.FormHeader {
                    title: qsTr("Tracking")
                    visible: lifecycle.count > 0
                }
                FormCard.FormCard {
                    visible: lifecycle.count > 0
                    Repeater {
                        model: lifecycle
                        FormCard.FormButtonDelegate {
                            id: step
                            required property int index
                            required property string kind
                            required property real startTime
                            required property real offset
                            required property real score
                            required property real area
                            required property string zones
                            required property string attribute
                            readonly property string name: App.client.labelName(page.event.label)
                            icon.name: step.kind === "visible" ? "view-visible"
                                : step.kind === "entered_zone" ? "go-jump"
                                : step.kind === "stationary" ? "media-playback-pause"
                                : step.kind === "active" ? "media-playback-start"
                                : step.kind === "gone" ? "view-hidden"
                                : step.kind === "attribute" ? "tag"
                                : "flag"
                            text: step.kind === "visible" ? qsTr("%1 detected").arg(step.name)
                                : step.kind === "entered_zone" ? qsTr("%1 entered %2").arg(step.name).arg(step.zones)
                                : step.kind === "stationary" ? qsTr("%1 became stationary").arg(step.name)
                                : step.kind === "active" ? qsTr("%1 moved again").arg(step.name)
                                : step.kind === "gone" ? qsTr("%1 left").arg(step.name)
                                : step.kind === "attribute" ? qsTr("%1 recognized as %2").arg(step.name).arg(App.client.labelName(step.attribute))
                                : step.kind === "heard" ? qsTr("%1 heard").arg(step.name)
                                : step.kind
                            description: App.time(step.startTime)
                                + (step.score >= 0 ? " · " + qsTr("score %1%").arg(Math.round(step.score * 100)) : "")
                                + (step.area >= 0 ? " · " + qsTr("area %1%").arg((step.area * 100).toFixed(1)) : "")
                            onHoveredChanged: page.pointedStep = hovered ? step.index : (page.pointedStep === step.index ? -1 : page.pointedStep)
                            onClicked: {
                                if (!page.event.has_clip) return
                                const video = clipLoader.item as VideoView
                                page.clipFrom = step.offset
                                if (video) video.seekTo(step.offset)
                                page.showClip = true
                            }
                            Controls.ToolTip.text: page.event.has_clip ? qsTr("Play from here") : ""
                            Controls.ToolTip.visible: hovered && page.event.has_clip
                        }
                    }
                }
            }
        }
    }
}
