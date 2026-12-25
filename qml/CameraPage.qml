pragma ComponentBehavior: Bound

import QtQuick
import QtQuick.Window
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

    readonly property CameraView view: video
    property bool talkDemo: false
    /// The settings beside the video: open where there is room, until the
    /// button says otherwise.
    property bool sideOpen: width > Kirigami.Units.gridUnit * 40
    readonly property var reviews: reviewList.ok ? reviewList.result : []

    FrigateRequest {
        id: reviewList
        auto: true
        path: "/api/review" + App.client.query({ cameras: page.camera, limit: 30 })
    }
    // The desktop's own playback controls, if wanted. Not while speaking
    // through this camera: the next one would hear it.
    RecordingPlayer {
        id: remote
        open: App.settings.liveControls && page.isCurrentPage && page.Window.visibility !== Window.Hidden
        playing: !video.held
        title: App.client.cameraName(page.camera)
        subtitle: video.held ? qsTr("Paused") : qsTr("Live")
        rate: 1
        canSkip: App.cameras.length > 1 && !video.hushed
        onPlay: video.held = false
        onPause: video.held = true
        onSkip: page.camera = App.live.neighbour(page.camera, remote.direction)
        onRaise: App.window.showMain()
    }
    // Only to know whether Frigate can search for motion.
    MotionSearch { id: motionSearch; version: App.client.version }
    Connections {
        target: App.client
        function onReviewUpdate(u: var): void { if (u.after.camera === page.camera && u.type !== "update") reviewList.send() }
    }

    actions: [
        Kirigami.Action {
            icon.name: "view-history"
            text: qsTr("History")
            onTriggered: App.window.openHistory(page.camera, 0)
        },
        Kirigami.Action {
            icon.name: "media-seek-backward"
            text: qsTr("Last %1 Seconds").arg(App.settings.preRollSeconds)
            visible: App.preRoll.keeps(page.camera, App.preRoll.revision)
            onTriggered: App.window.pageStack.push(Qt.resolvedUrl("PreRollPage.qml"), { camera: page.camera })
        },
        Kirigami.Action {
            icon.name: "search"
            text: qsTr("Motion Search")
            visible: motionSearch.available
            onTriggered: App.window.pageStack.push(Qt.resolvedUrl("MotionSearchPage.qml"), { camera: page.camera })
        },
        Kirigami.Action {
            icon.name: "draw-path"
            text: qsTr("Movement")
            tooltip: qsTr("Where tracked objects went today")
            onTriggered: App.window.pageStack.push(Qt.resolvedUrl("MovementPage.qml"), { camera: page.camera })
        },
        Kirigami.Action {
            icon.name: "camera-photo"
            text: qsTr("Save Snapshot")
            onTriggered: App.window.saveFile("/api/" + page.camera + "/latest.jpg",
                page.camera + "-" + Qt.formatDateTime(new Date(), "yyyyMMdd-HHmmss") + ".jpg")
        },
        Kirigami.Action {
            icon.name: "window-new"
            text: qsTr("Open in New Window")
            onTriggered: App.cameraWindow.createObject(App.client, { camera: page.camera })
        },
        Kirigami.Action {
            icon.name: "view-fullscreen"
            text: qsTr("Full Screen")
            onTriggered: App.window.fullscreen(App.client.cameraLiveUrls(page.camera, App.settings.liveStream, true), true, 0, 0, "", page.camera)
        },
        Kirigami.Action {
            icon.name: page.sideOpen ? "sidebar-collapse-right" : "sidebar-expand-right"
            text: qsTr("Camera Settings")
            tooltip: page.sideOpen ? qsTr("Hide this camera's settings and activity") : qsTr("Show this camera's settings and activity")
            displayHint: Kirigami.DisplayHint.KeepVisible
            onTriggered: {
                slide.enabled = true
                page.sideOpen = !page.sideOpen
            }
        }
    ]

    Shortcut {
        sequences: [StandardKey.Cancel]
        enabled: page.isCurrentPage
        onActivated: App.window.pageStack.pop()
    }

    RowLayout {
        anchors.fill: parent
        spacing: 0

        CameraView {
            id: video
            Layout.fillWidth: true
            Layout.fillHeight: true
            camera: page.camera
            shortcutsEnabled: page.isCurrentPage
            onFullscreenRequested: App.window.fullscreen(App.client.cameraLiveUrls(page.camera, App.settings.liveStream, true), true, 0, 0, "", page.camera)
            hushed: talkLoader.active && talkLoader.talk !== null && talkLoader.talk.hush

            Loader {
                id: talkLoader
                readonly property TalkButton talk: item as TalkButton
                anchors { bottom: parent.bottom; horizontalCenter: parent.horizontalCenter; bottomMargin: Kirigami.Units.gridUnit * 3 }
                active: App.settings.twoWayTalk
                sourceComponent: TalkButton { camera: page.camera; current: page.isCurrentPage; demo: page.talkDemo }
            }
        }

        // Slides out from the window's edge, its contents keeping their width.
        Item {
            id: drawer
            property real shown: page.sideOpen ? side.width + edge.width : 0
            // Not as the page opens or the window is resized.
            Behavior on shown { id: slide; enabled: false; NumberAnimation { duration: Kirigami.Units.longDuration; easing.type: Easing.InOutQuad } }
            Layout.preferredWidth: shown
            Layout.fillHeight: true
            visible: shown > 0
            clip: true

            Kirigami.Separator { id: edge; height: parent.height }
            Controls.ScrollView {
                id: side
                anchors.left: edge.right
                width: Kirigami.Units.gridUnit * 20
                height: parent.height
                Controls.ScrollBar.horizontal.policy: Controls.ScrollBar.AlwaysOff

                ColumnLayout {
                    width: side.availableWidth
                    spacing: 0

                    FormCard.FormHeader { title: qsTr("Stream") }
                    StreamCard { video: page.view }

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

                    FormCard.FormHeader { title: qsTr("Picture") }
                    FormCard.FormCard {
                        component Adjustment: FormCard.AbstractFormDelegate {
                            id: adjustment
                            property string kind
                            background: null
                            contentItem: ColumnLayout {
                                spacing: 0
                                Controls.Label { text: adjustment.text }
                                Controls.Slider {
                                    Layout.fillWidth: true
                                    from: -1
                                    to: 1
                                    value: App.live.adjustment(page.camera, adjustment.kind, App.live.revision)
                                    onMoved: App.live.setAdjustment(page.camera, adjustment.kind, value)
                                }
                            }
                        }
                        Adjustment { text: qsTr("Brightness"); kind: "brightness" }
                        Adjustment { text: qsTr("Contrast"); kind: "contrast" }
                        Adjustment { text: qsTr("Saturation"); kind: "saturation" }
                        FormCard.FormButtonDelegate {
                            icon.name: "edit-reset"
                            text: qsTr("Reset Picture")
                            description: qsTr("Kept for this camera on this computer")
                            enabled: App.live.adjusted(page.camera, App.live.revision)
                            onClicked: App.live.resetAdjustments(page.camera)
                        }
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
                            // One pad a camera: going to another ends a move
                            // where it began.
                            contentItem: ColumnLayout {
                                Repeater {
                                    model: [page.camera]
                                    PtzPad {
                                        required property string modelData
                                        Layout.fillWidth: true
                                        camera: modelData
                                        current: page.isCurrentPage
                                    }
                                }
                            }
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
                                onClicked: App.window.openReview(modelData)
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
                            onClicked: App.window.openReviewList(page.camera)
                        }
                    }
                    Item { Layout.preferredHeight: Kirigami.Units.largeSpacing }
                }
            }
        }
    }
}
