pragma ComponentBehavior: Bound

import QtQuick
import QtQuick.Controls as Controls
import QtQuick.Layouts
import QtQuick.Shapes
import org.kde.kirigami as Kirigami
import dev.johnmerchant.perch

Kirigami.Page {
    id: page
    property string camera: App.cameras.length > 0 ? App.cameras[0] : ""
    property real day: 0
    readonly property real today: App.client.localMidnight(Date.now() / 1000)
    readonly property real shownDay: day > 0 ? day : today
    property string hiddenLabels: ""
    property int hourFrom: -1
    property int hourTo: -1
    property bool hideStationary: false
    property string pointedEvent: ""
    property string playingEvent: ""
    property real playingStart: 0

    title: qsTr("Movement · %1").arg(App.client.cameraName(camera))
    padding: 0

    FrigateRequest {
        id: eventList
        auto: true
        path: "/api/events" + App.client.query({ cameras: page.camera, after: page.shownDay, before: page.shownDay + 86400, limit: 2000 })
    }
    Timer { interval: 60000; repeat: true; running: page.day === 0; onTriggered: eventList.send() }

    MovementModel {
        id: tracks
        view: "tracks"
        events: eventList.ok ? eventList.result : []
        day: page.shownDay
        hidden: page.hiddenLabels
        hourFrom: page.hourFrom
        hourTo: page.hourTo
        hideStationary: page.hideStationary
        colours: App.settings.labelColours
        drawWidth: overlay.width
        drawHeight: overlay.height
    }
    MovementModel {
        id: labels
        view: "labels"
        events: eventList.ok ? eventList.result : []
        day: page.shownDay
        hidden: page.hiddenLabels
        hourFrom: page.hourFrom
        hourTo: page.hourTo
        hideStationary: page.hideStationary
        colours: App.settings.labelColours
    }
    MovementModel {
        id: hours
        view: "hours"
        events: eventList.ok ? eventList.result : []
        day: page.shownDay
        hidden: page.hiddenLabels
        hourFrom: page.hourFrom
        hourTo: page.hourTo
        hideStationary: page.hideStationary
        colours: App.settings.labelColours
        drawWidth: chart.width
        drawHeight: chart.height
    }

    actions: [
        Kirigami.Action {
            icon.name: "go-previous"
            text: qsTr("Previous Day")
            displayHint: Kirigami.DisplayHint.IconOnly
            onTriggered: page.day = App.client.localMidnight(page.shownDay - 43200)
        },
        Kirigami.Action {
            icon.name: "go-next"
            text: qsTr("Next Day")
            displayHint: Kirigami.DisplayHint.IconOnly
            enabled: page.day > 0
            onTriggered: {
                const next = App.client.localMidnight(page.shownDay + 86400 + 43200)
                page.day = next >= page.today ? 0 : next
            }
        },
        Kirigami.Action {
            icon.name: "go-jump-today"
            text: qsTr("Today")
            enabled: page.day > 0
            displayHint: Kirigami.DisplayHint.AlwaysHide
            onTriggered: page.day = 0
        },
        Kirigami.Action {
            icon.name: "view-filter"
            text: qsTr("Hide Stationary Objects")
            checkable: true
            checked: page.hideStationary
            onToggled: page.hideStationary = checked
        }
    ]

    ColumnLayout {
        anchors.fill: parent
        spacing: 0

        ColumnLayout {
            Layout.fillWidth: true
            Layout.margins: Kirigami.Units.largeSpacing
            spacing: Kirigami.Units.smallSpacing

            RowLayout {
                Layout.fillWidth: true
                Kirigami.Heading {
                    level: 3
                    text: App.day(page.shownDay)
                }
                Controls.Label {
                    Layout.fillWidth: true
                    opacity: 0.7
                    elide: Text.ElideRight
                    text: hours.busiestHour < 0 ? ""
                        : (hours.busiestCount === 1 ? qsTr("Busiest hour: %1, one object") : qsTr("Busiest hour: %1, %2 objects"))
                            .arg(App.time(page.shownDay + hours.busiestHour * 3600)).arg(hours.busiestCount)
                }
                Controls.Label {
                    opacity: 0.7
                    text: tracks.shown === 1 ? qsTr("1 object shown") : qsTr("%1 objects shown").arg(tracks.shown)
                }
                Controls.ToolButton {
                    visible: page.hourFrom >= 0
                    icon.name: "edit-clear"
                    text: qsTr("All Day")
                    onClicked: { page.hourFrom = -1; page.hourTo = -1 }
                    Controls.ToolTip.text: qsTr("Show every hour again")
                    Controls.ToolTip.visible: hovered
                }
            }

            Item {
                id: chart
                Layout.fillWidth: true
                Layout.preferredHeight: Kirigami.Units.gridUnit * 4

                Rectangle {
                    x: hours.selectionX
                    width: hours.selectionWidth
                    height: parent.height
                    visible: width > 0
                    radius: Kirigami.Units.cornerRadius
                    color: Qt.alpha(Kirigami.Theme.highlightColor, 0.2)
                    border.color: Kirigami.Theme.highlightColor
                }
                Repeater {
                    model: hours
                    Shape {
                        id: bars
                        required property string path
                        required property color colour
                        anchors.fill: parent
                        preferredRendererType: Shape.CurveRenderer
                        ShapePath {
                            strokeColor: "transparent"
                            fillColor: bars.colour
                            PathSvg { path: bars.path }
                        }
                    }
                }
                Rectangle {
                    anchors.bottom: parent.bottom
                    width: parent.width
                    height: 1
                    color: Kirigami.Theme.textColor
                    opacity: 0.2
                }
                Rectangle {
                    id: nowLine
                    x: hours.nowX
                    visible: hours.nowX >= 0
                    width: 2
                    height: parent.height
                    color: Kirigami.Theme.negativeTextColor
                }
                MouseArea {
                    id: chartMouse
                    anchors.fill: parent
                    hoverEnabled: true
                    property int pressedAt: -1
                    readonly property int hour: hours.hourAt(mouseX)
                    onPressed: {
                        const single = page.hourFrom === hour && page.hourTo === hour
                        pressedAt = single ? -1 : hour
                        page.hourFrom = pressedAt
                        page.hourTo = pressedAt
                    }
                    onPositionChanged: if (pressed && pressedAt >= 0) page.hourTo = hour
                    Controls.ToolTip.visible: containsMouse
                    Controls.ToolTip.text: (hours.hourCount(chartMouse.hour) === 1 ? qsTr("%1: one object") : qsTr("%1: %2 objects"))
                        .arg(App.time(page.shownDay + chartMouse.hour * 3600)).arg(hours.hourCount(chartMouse.hour))
                }
                Kirigami.PlaceholderMessage {
                    anchors.centerIn: parent
                    visible: eventList.ok && hours.busiestHour < 0
                    text: qsTr("No tracked objects")
                }
            }
            Item {
                Layout.fillWidth: true
                Layout.preferredHeight: Kirigami.Units.gridUnit
                Repeater {
                    model: [0, 6, 12, 18]
                    Controls.Label {
                        id: hourLabel
                        required property int modelData
                        x: hourLabel.modelData * parent.width / 24
                        text: App.time(page.shownDay + hourLabel.modelData * 3600)
                        font: Kirigami.Theme.smallFont
                        opacity: 0.7
                    }
                }
            }

            Flow {
                Layout.fillWidth: true
                spacing: Kirigami.Units.smallSpacing
                Repeater {
                    model: labels
                    Kirigami.Chip {
                        id: chip
                        required property string label
                        required property int count
                        required property color colour
                        required property bool included
                        text: App.client.labelName(chip.label) + "  " + chip.count
                        closable: false
                        contentItem: RowLayout {
                            spacing: Kirigami.Units.smallSpacing
                            Rectangle {
                                implicitWidth: Kirigami.Units.smallSpacing * 2.5
                                implicitHeight: implicitWidth
                                radius: implicitWidth / 2
                                color: chip.included ? chip.colour : "transparent"
                                border.color: chip.colour
                                border.width: 1.5
                            }
                            Controls.Label {
                                text: chip.text
                                opacity: chip.included ? 1 : 0.6
                            }
                        }
                        Controls.ToolTip.text: chip.included ? qsTr("Leave out") : qsTr("Show")
                        Controls.ToolTip.visible: chip.hovered
                        checkable: true
                        checked: chip.included
                        onClicked: page.hiddenLabels = labels.withLabel(page.hiddenLabels, chip.label, !chip.included)
                    }
                }
            }
        }

        Kirigami.Separator { Layout.fillWidth: true }

        RowLayout {
            Layout.fillWidth: true
            Layout.fillHeight: true
            spacing: 0

            Rectangle {
                Layout.fillWidth: true
                Layout.fillHeight: true
                color: Kirigami.Theme.backgroundColor
                clip: true

                Image {
                    id: picture
                    anchors.fill: parent
                    fillMode: Image.PreserveAspectFit
                    asynchronous: true
                    cache: false
                    source: App.client.image("/api/" + page.camera + "/latest.webp?h=720")
                }
                Loader {
                    anchors.fill: parent
                    active: page.playingEvent !== ""
                    sourceComponent: VideoView {
                        id: clipVideo
                        sources: [App.client.mediaUrl("/api/events/" + page.playingEvent + "/clip.mp4")]
                        startTime: page.playingStart
                        shape: App.client.cameraAspect(page.camera)
                        recordingOf: qsTr("%1 detected").arg(App.client.labelName((tracks.eventFor(page.playingEvent) || {}).label || ""))
                        recordingCamera: page.camera
                        onFullscreenRequested: App.window.fullscreen(sources, false, page.playingStart, player.position, recordingOf, recordingCamera)
                        Rectangle {
                            id: objectNow
                            readonly property point at: tracks.pointAt(page.playingEvent, clipVideo.wallClock)
                            visible: at.x >= 0
                            x: overlay.x + at.x - width / 2
                            y: overlay.y + at.y - height / 2
                            width: Kirigami.Units.gridUnit
                            height: width
                            radius: width / 2
                            color: "transparent"
                            border.color: "white"
                            border.width: 3
                        }
                    }
                }

                Item {
                    id: overlay
                    anchors.centerIn: parent
                    width: picture.paintedWidth
                    height: picture.paintedHeight

                    Repeater {
                        model: tracks
                        Item {
                            id: trail
                            required property string eventId
                            required property string path
                            required property string arrow
                            required property color colour
                            required property point startPoint
                            required property bool hasPath
                            readonly property bool picked: trail.eventId === page.pointedEvent || trail.eventId === page.playingEvent
                            readonly property bool faded: (page.pointedEvent !== "" || page.playingEvent !== "") && !trail.picked
                            anchors.fill: parent
                            visible: trail.hasPath && !(page.playingEvent !== "" && !picked)
                            opacity: trail.faded ? 0.25 : 1
                            z: trail.picked ? 1 : 0

                            Shape {
                                anchors.fill: parent
                                preferredRendererType: Shape.CurveRenderer
                                ShapePath {
                                    id: edgeReadableOnAnyPicture
                                    strokeColor: Qt.rgba(0, 0, 0, 0.5)
                                    strokeWidth: trail.picked ? 7 : 5
                                    fillColor: "transparent"
                                    capStyle: ShapePath.RoundCap
                                    joinStyle: ShapePath.RoundJoin
                                    PathSvg { path: trail.path }
                                }
                                ShapePath {
                                    strokeColor: trail.colour
                                    strokeWidth: trail.picked ? 4 : 2.5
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
                                id: firstSeen
                                x: trail.startPoint.x - width / 2
                                y: trail.startPoint.y - height / 2
                                width: Kirigami.Units.smallSpacing * 2.5
                                height: width
                                radius: width / 2
                                color: trail.colour
                                border.color: "white"
                                border.width: 1.5
                            }
                        }
                    }

                    MouseArea {
                        anchors.fill: parent
                        hoverEnabled: true
                        enabled: page.playingEvent === ""
                        cursorShape: page.pointedEvent !== "" ? Qt.PointingHandCursor : Qt.ArrowCursor
                        onPositionChanged: page.pointedEvent = tracks.nearest(mouseX, mouseY)
                        onExited: page.pointedEvent = ""
                        onClicked: {
                            if (page.pointedEvent === "") return
                            if (!tracks.hasClip(page.pointedEvent)) return App.window.openEvent(tracks.eventFor(page.pointedEvent))
                            page.playingStart = tracks.startOf(page.pointedEvent)
                            page.playingEvent = page.pointedEvent
                        }
                    }
                }

                Controls.RoundButton {
                    anchors { top: parent.top; right: parent.right; margins: Kirigami.Units.largeSpacing }
                    visible: page.playingEvent !== ""
                    icon.name: "window-close"
                    text: qsTr("Back to the Paths")
                    display: Controls.AbstractButton.IconOnly
                    onClicked: page.playingEvent = ""
                    Controls.ToolTip.text: text
                    Controls.ToolTip.visible: hovered
                }
                Kirigami.PlaceholderMessage {
                    anchors.centerIn: parent
                    width: parent.width - Kirigami.Units.gridUnit * 4
                    visible: eventList.ok && tracks.count === 0
                    text: qsTr("No paths to show")
                    explanation: labels.count > 0 ? qsTr("Every object is filtered out.") : ""
                    Kirigami.Theme.colorSet: Kirigami.Theme.Complementary
                    Kirigami.Theme.inherit: false
                }
                Controls.BusyIndicator {
                    anchors.centerIn: parent
                    running: eventList.loading && !eventList.ok
                }
            }

            Kirigami.Separator { Layout.fillHeight: true; visible: side.visible }

            Controls.ScrollView {
                id: side
                Layout.preferredWidth: Kirigami.Units.gridUnit * 15
                Layout.fillHeight: true
                visible: page.width > Kirigami.Units.gridUnit * 36

                ListView {
                    id: list
                    model: tracks
                    clip: true
                    delegate: Controls.ItemDelegate {
                        id: row
                        required property string eventId
                        required property string label
                        required property string subLabel
                        required property color colour
                        required property real startTime
                        required property real endTime
                        required property bool stationary
                        required property bool hasPath
                        width: ListView.view.width
                        highlighted: row.eventId === page.pointedEvent || row.eventId === page.playingEvent
                        onHoveredChanged: if (row.hovered) page.pointedEvent = row.eventId; else if (page.pointedEvent === row.eventId) page.pointedEvent = ""
                        onClicked: {
                            if (!tracks.hasClip(row.eventId)) return App.window.openEvent(tracks.eventFor(row.eventId))
                            page.playingStart = row.startTime
                            page.playingEvent = row.eventId
                        }
                        contentItem: RowLayout {
                            spacing: Kirigami.Units.smallSpacing
                            Rectangle {
                                Layout.alignment: Qt.AlignVCenter
                                implicitWidth: Kirigami.Units.smallSpacing * 2.5
                                implicitHeight: implicitWidth
                                radius: implicitWidth / 2
                                color: row.colour
                            }
                            ColumnLayout {
                                Layout.fillWidth: true
                                spacing: 0
                                Controls.Label {
                                    Layout.fillWidth: true
                                    elide: Text.ElideRight
                                    text: App.client.labelName(row.label) + (row.subLabel !== "" ? " · " + row.subLabel : "")
                                }
                                Controls.Label {
                                    Layout.fillWidth: true
                                    elide: Text.ElideRight
                                    font: Kirigami.Theme.smallFont
                                    opacity: 0.7
                                    text: App.time(row.startTime) + " · " + App.duration(row.endTime - row.startTime)
                                          + (row.stationary ? " · " + qsTr("stationary") : !row.hasPath ? " · " + qsTr("no path") : "")
                                }
                            }
                            Controls.ToolButton {
                                icon.name: "go-next"
                                text: qsTr("Details")
                                display: Controls.AbstractButton.IconOnly
                                onClicked: App.window.openEvent(tracks.eventFor(row.eventId))
                                Controls.ToolTip.text: text
                                Controls.ToolTip.visible: hovered
                            }
                        }
                    }
                }
            }
        }
    }
}
