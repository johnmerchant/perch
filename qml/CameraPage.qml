import QtQuick
import QtQuick.Controls as Controls
import QtQuick.Layouts
import org.kde.kirigami as Kirigami
import org.kde.kirigamiaddons.formcard as FormCard
import dev.johnmerchant.perch

// One camera: live video, its switches, PTZ, and what it saw lately.
Kirigami.Page {
    id: page
    required property string camera
    title: App.client.cameraName(camera)
    padding: 0

    readonly property var reviews: reviewList.ok ? reviewList.result : []

    FrigateRequest {
        id: reviewList
        auto: true
        path: "/api/review" + App.client.query({ cameras: page.camera, limit: 30 })
    }
    Connections {
        target: App.client
        function onReviewUpdate(u: var): void { if (u.after.camera === page.camera && u.type !== "update") reviewList.send() }
    }

    actions: [
        Kirigami.Action {
            icon.name: "view-history"
            text: qsTr("History")
            onTriggered: applicationWindow().openHistory(page.camera, 0)
        },
        Kirigami.Action {
            icon.name: "camera-photo"
            text: qsTr("Save Snapshot")
            onTriggered: applicationWindow().saveFile("/api/" + page.camera + "/latest.jpg",
                page.camera + "-" + Qt.formatDateTime(new Date(), "yyyyMMdd-HHmmss") + ".jpg")
        },
        Kirigami.Action {
            icon.name: "view-fullscreen"
            text: qsTr("Full Screen")
            onTriggered: applicationWindow().fullscreen([App.client.cameraLiveUrl(page.camera, App.settings.liveStream, true)], true, 0, 0)
        },
        Kirigami.Action {
            icon.name: "configure"
            text: qsTr("Camera Settings")
            checkable: true
            checked: side.visible
            displayHint: Kirigami.DisplayHint.KeepVisible
            onTriggered: side.visible = !side.visible
        }
    ]

    RowLayout {
        anchors.fill: parent
        spacing: 0

        VideoView {
            id: video
            Layout.fillWidth: true
            Layout.fillHeight: true
            sources: [App.client.cameraLiveUrl(page.camera, App.settings.liveStream, true)]
            live: true
            fallbackImage: App.client.image("/api/" + page.camera + "/latest.webp?h=720")
            onFullscreenRequested: applicationWindow().fullscreen([App.client.cameraLiveUrl(page.camera, App.settings.liveStream, true)], true, 0, 0)
        }

        Kirigami.Separator { Layout.fillHeight: true; visible: side.visible }

        Controls.ScrollView {
            id: side
            Layout.preferredWidth: Kirigami.Units.gridUnit * 20
            Layout.fillHeight: true
            visible: page.width > Kirigami.Units.gridUnit * 40
            Controls.ScrollBar.horizontal.policy: Controls.ScrollBar.AlwaysOff

            ColumnLayout {
                width: side.availableWidth
                spacing: 0

                FormCard.FormHeader { title: qsTr("Camera") }
                FormCard.FormCard {
                    component Feature: FormCard.FormSwitchDelegate {
                        property string feature
                        property string key: feature
                        checked: App.client.cameraFeature(App.client.cameraState, page.camera, key)
                        onToggled: App.client.setFeature(page.camera, feature, checked)
                    }
                    Feature { text: qsTr("Enabled"); feature: "enabled" }
                    FormCard.FormDelegateSeparator {}
                    Feature { text: qsTr("Object detection"); feature: "detect" }
                    FormCard.FormDelegateSeparator {}
                    Feature { text: qsTr("Recording"); feature: "recordings"; key: "record" }
                    FormCard.FormDelegateSeparator {}
                    Feature { text: qsTr("Snapshots"); feature: "snapshots" }
                    FormCard.FormDelegateSeparator {}
                    Feature { text: qsTr("Audio detection"); feature: "audio" }
                    FormCard.FormDelegateSeparator {}
                    Feature { text: qsTr("Alerts"); feature: "review_alerts"; key: "alerts" }
                    FormCard.FormDelegateSeparator {}
                    Feature { text: qsTr("Detections"); feature: "review_detections"; key: "detections" }
                    FormCard.FormDelegateSeparator { visible: App.client.hasPtz(page.camera) }
                    Feature { text: qsTr("PTZ autotracking"); feature: "ptz_autotracker"; key: "autotracking"; visible: App.client.hasPtz(page.camera) }
                }

                FormCard.FormHeader { title: qsTr("This Desktop") }
                FormCard.FormCard {
                    FormCard.FormSwitchDelegate {
                        text: qsTr("Notifications")
                        description: qsTr("Show alerts from this camera on this computer")
                        checked: !App.client.isCameraMuted(App.settings.mutedCameras, page.camera)
                        onToggled: App.settings.mutedCameras = App.client.withCameraMuted(App.settings.mutedCameras, page.camera, !checked)
                    }
                }

                FormCard.FormHeader { title: qsTr("Pan, Tilt and Zoom"); visible: App.client.hasPtz(page.camera) }
                FormCard.FormCard {
                    visible: App.client.hasPtz(page.camera)
                    FormCard.AbstractFormDelegate {
                        background: null
                        contentItem: PtzPad { camera: page.camera }
                    }
                }

                FormCard.FormHeader { title: qsTr("Recent Activity") }
                FormCard.FormCard {
                    Repeater {
                        model: page.reviews.slice(0, 10)
                        ReviewCard {
                            required property var modelData
                            Layout.fillWidth: true
                            item: modelData
                            compact: true
                            onClicked: applicationWindow().openReview(modelData)
                        }
                    }
                    FormCard.FormPlaceholderMessageDelegate {
                        visible: page.reviews.length === 0
                        text: qsTr("Nothing recent")
                    }
                    FormCard.FormButtonDelegate {
                        visible: page.reviews.length > 0
                        icon.name: "view-media-recent"
                        text: qsTr("All of this camera's activity")
                        onClicked: applicationWindow().openReviewList(page.camera)
                    }
                }
                Item { Layout.preferredHeight: Kirigami.Units.largeSpacing }
            }
        }
    }
}
