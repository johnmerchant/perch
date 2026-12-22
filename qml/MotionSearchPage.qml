pragma ComponentBehavior: Bound

import QtQuick
import QtQuick.Controls as Controls
import QtQuick.Layouts
import org.kde.kirigami as Kirigami
import dev.johnmerchant.perch

// Find when something moved in one part of a camera's picture: draw a box
// on it, pick a period, and Frigate searches the recordings for change
// there. Each moment found plays from History.
Kirigami.ScrollablePage {
    id: page
    required property string camera
    /// For the test hook: search a region of the last hours at once.
    property bool demo: false
    title: qsTr("Motion Search: %1").arg(App.client.cameraName(camera))

    MotionSearch {
        id: search
        version: App.client.version
        camera: page.camera
        onFailed: App.errorRaised(search.error)
    }
    MotionPresets { id: presets; json: App.settings.motionPresets; camera: page.camera }

    readonly property real start: search.periodStart(dayField.text, fromField.text, toField.text)
    readonly property real end: search.periodEnd(dayField.text, fromField.text, toField.text)
    readonly property bool periodValid: !isNaN(start) && !isNaN(end)

    Component.onCompleted: {
        const from = new Date(Date.now() - (page.demo ? 6 : 1) * 3600000)
        dayField.text = Qt.formatDate(from, "yyyy-MM-dd")
        fromField.text = Qt.formatTime(from, "HH:mm")
        toField.text = Qt.formatTime(new Date(), "HH:mm")
        if (page.demo) {
            search.setRegion(0.25, 0.3, 0.45, 0.5)
            search.start(page.start, page.end)
        }
    }

    actions: [
        Kirigami.Action {
            icon.name: "search"
            text: qsTr("Search")
            visible: !search.running
            enabled: search.available && search.hasRegion && page.periodValid
            onTriggered: search.start(page.start, page.end)
        },
        Kirigami.Action {
            icon.name: "process-stop"
            text: qsTr("Stop")
            visible: search.running
            onTriggered: search.cancel()
        },
        Kirigami.Action {
            icon.name: "document-save"
            text: qsTr("Save Region…")
            enabled: search.hasRegion
            onTriggered: { presetName.text = ""; saveDialog.open() }
        },
        Kirigami.Action {
            icon.name: "edit-clear"
            text: qsTr("Clear Region")
            enabled: search.hasRegion
            displayHint: Kirigami.DisplayHint.AlwaysHide
            onTriggered: search.clearRegion()
        }
    ]

    Kirigami.PromptDialog {
        id: saveDialog
        title: qsTr("Save Region")
        subtitle: qsTr("Saved regions are listed here and in Settings.")
        standardButtons: Kirigami.Dialog.Save | Kirigami.Dialog.Cancel
        Controls.TextField { id: presetName; placeholderText: qsTr("Name, such as “Gate”") }
        onAccepted: App.settings.motionPresets = presets.withPreset(presetName.text, page.camera,
            search.regionX, search.regionY, search.regionW, search.regionH)
    }

    ColumnLayout {
        spacing: Kirigami.Units.largeSpacing

        Kirigami.InlineMessage {
            Layout.fillWidth: true
            visible: !search.available
            type: Kirigami.MessageType.Information
            text: qsTr("Motion search needs Frigate 0.18 or later.")
        }

        // The camera's picture, to draw the region on.
        Item {
            id: picture
            Layout.fillWidth: true
            Layout.preferredHeight: Math.min(width / (App.client.cameraAspect(page.camera) || 16 / 9), Kirigami.Units.gridUnit * 22)

            Rectangle { anchors.fill: painted; color: "black" }
            Image {
                id: frame
                anchors.fill: parent
                fillMode: Image.PreserveAspectFit
                asynchronous: true
                source: App.client.image("/api/" + page.camera + "/latest.jpg?height=720")
            }
            // Exactly over the picture as painted, so the region's fractions
            // are the picture's.
            Item {
                id: painted
                anchors.centerIn: frame
                width: frame.paintedWidth
                height: frame.paintedHeight

                Rectangle {
                    visible: search.regionW > 0 && search.regionH > 0
                    x: search.regionX * painted.width
                    y: search.regionY * painted.height
                    width: search.regionW * painted.width
                    height: search.regionH * painted.height
                    color: Qt.rgba(Kirigami.Theme.highlightColor.r, Kirigami.Theme.highlightColor.g, Kirigami.Theme.highlightColor.b, 0.25)
                    border.color: Kirigami.Theme.highlightColor
                    border.width: 2
                }
                MouseArea {
                    id: area
                    anchors.fill: parent
                    cursorShape: Qt.CrossCursor
                    // A drag draws; it does not scroll the page.
                    preventStealing: true
                    onPressed: search.beginRegion(area.mouseX / area.width, area.mouseY / area.height)
                    onPositionChanged: search.dragRegion(area.mouseX / area.width, area.mouseY / area.height)
                }
            }
            Controls.Label {
                anchors { left: painted.left; right: painted.right; bottom: painted.bottom; margins: Kirigami.Units.smallSpacing }
                visible: !search.hasRegion
                wrapMode: Text.Wrap
                text: qsTr("Drag on the picture to mark where to look for movement")
                color: "white"
                style: Text.Outline
                styleColor: "black"
            }
        }

        // Saved regions of this camera.
        Flow {
            Layout.fillWidth: true
            visible: presets.count > 0
            spacing: Kirigami.Units.smallSpacing
            Controls.Label {
                text: qsTr("Saved regions:")
                height: Kirigami.Units.gridUnit * 1.5
                verticalAlignment: Text.AlignVCenter
            }
            Repeater {
                model: presets.rows
                Kirigami.Chip {
                    id: chip
                    required property int key
                    required property string name
                    required property real rx
                    required property real ry
                    required property real rw
                    required property real rh
                    text: chip.name
                    icon.name: "select-rectangular"
                    checkable: false
                    onClicked: search.setRegion(chip.rx, chip.ry, chip.rw, chip.rh)
                    onRemoved: App.settings.motionPresets = presets.withoutPreset(chip.key)
                }
            }
        }

        // The period, and how hard to look.
        GridLayout {
            Layout.fillWidth: true
            columns: page.width > Kirigami.Units.gridUnit * 40 ? 6 : 2
            columnSpacing: Kirigami.Units.largeSpacing

            Controls.Label { text: qsTr("Day:") }
            Controls.TextField {
                id: dayField
                placeholderText: "yyyy-MM-dd"
                Layout.preferredWidth: Kirigami.Units.gridUnit * 7
            }
            Controls.Label { text: qsTr("From:") }
            Controls.TextField {
                id: fromField
                placeholderText: "HH:mm"
                Layout.preferredWidth: Kirigami.Units.gridUnit * 5
            }
            Controls.Label { text: qsTr("To:") }
            Controls.TextField {
                id: toField
                placeholderText: "HH:mm"
                Layout.preferredWidth: Kirigami.Units.gridUnit * 5
            }
            Controls.Label { text: qsTr("Pixel change:") }
            Controls.SpinBox {
                from: 1; to: 255
                value: search.threshold
                onValueModified: search.threshold = value
                Controls.ToolTip.text: qsTr("How much a pixel must change to count as movement. Lower finds fainter changes.")
                Controls.ToolTip.visible: hovered
            }
            Controls.Label { text: qsTr("Area changed (%):") }
            Controls.SpinBox {
                from: 1; to: 100
                value: Math.round(search.minArea)
                onValueModified: search.minArea = value
                Controls.ToolTip.text: qsTr("How much of the region must change for a moment to be found.")
                Controls.ToolTip.visible: hovered
            }
            Controls.Label { text: qsTr("At most:") }
            Controls.SpinBox {
                from: 1; to: 200
                value: search.maxResults
                onValueModified: search.maxResults = value
            }
        }
        Controls.Label {
            visible: !page.periodValid
            text: qsTr("Type the day as yyyy-MM-dd and the times as HH:mm.")
            color: Kirigami.Theme.negativeTextColor
        }

        RowLayout {
            Layout.fillWidth: true
            visible: search.running
            Controls.ProgressBar {
                Layout.fillWidth: true
                from: 0; to: 1
                value: search.progress
                indeterminate: search.progress <= 0
            }
            Controls.Label { text: qsTr("Looking at %1").arg(App.time(search.scanning)) }
        }

        Kirigami.Heading {
            level: 3
            visible: search.count > 0
            text: search.running ? qsTr("Found so far: %1").arg(search.count) : qsTr("Found: %1").arg(search.count)
        }

        // What it found: the recording's picture at each moment.
        Flow {
            id: found
            Layout.fillWidth: true
            spacing: Kirigami.Units.largeSpacing
            readonly property real cardWidth: Kirigami.Units.gridUnit * 13
            Repeater {
                model: search.results
                Controls.ItemDelegate {
                    id: moment
                    required property real time
                    required property real change
                    required property string thumb
                    width: found.cardWidth
                    padding: Kirigami.Units.smallSpacing
                    // On top of this page, so the moments stay to come back to.
                    onClicked: App.window.pageStack.push(Qt.resolvedUrl("HistoryPage.qml"), { camera: page.camera, initialTime: moment.time })
                    Controls.ToolTip.text: qsTr("Play from here")
                    Controls.ToolTip.visible: hovered
                    contentItem: ColumnLayout {
                        spacing: Kirigami.Units.smallSpacing
                        Rectangle {
                            Layout.fillWidth: true
                            Layout.preferredHeight: width * 9 / 16
                            radius: Kirigami.Units.cornerRadius
                            color: "black"
                            clip: true
                            Image {
                                anchors.fill: parent
                                fillMode: Image.PreserveAspectCrop
                                asynchronous: true
                                source: App.client.image(moment.thumb)
                            }
                            Kirigami.Icon {
                                anchors.centerIn: parent
                                visible: moment.hovered
                                source: "media-playback-start"
                                width: Kirigami.Units.iconSizes.large; height: width
                            }
                        }
                        Controls.Label {
                            Layout.fillWidth: true
                            text: App.dateTime(moment.time)
                            font.bold: true
                            elide: Text.ElideRight
                        }
                        Controls.Label {
                            Layout.fillWidth: true
                            text: qsTr("%1% of the region changed").arg(moment.change)
                            opacity: 0.7
                            font: Kirigami.Theme.smallFont
                            elide: Text.ElideRight
                        }
                    }
                }
            }
        }

        Kirigami.PlaceholderMessage {
            Layout.fillWidth: true
            visible: search.searched && !search.running && search.count === 0
            icon.name: "search"
            text: qsTr("No movement found")
            explanation: qsTr("Try a longer period, a bigger region, or lower the pixel change or area.")
        }
    }
}
