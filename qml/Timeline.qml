pragma ComponentBehavior: Bound

import QtQuick
import QtQuick.Controls as Controls
import org.kde.kirigami as Kirigami
import dev.johnmerchant.perch

// One camera's lane on History's timeline: motion as grey bars, review
// items as cards with their thumbnails (thin coloured spans when small),
// and, while the pointer is over it, the recorded frame at that moment.
// Click or drag and let go to play from there; the wheel pans, Ctrl+wheel
// zooms. `timeline` (Rust) says where everything goes.
Item {
    id: line
    required property TimelineView timeline
    required property string camera
    /// "small", "medium" or "large".
    property string size: "medium"
    property bool highlighted: false

    signal picked(real time)

    clip: true

    Rectangle {
        anchors.fill: parent
        color: line.highlighted ? Qt.alpha(Kirigami.Theme.highlightColor, 0.18) : Kirigami.Theme.alternateBackgroundColor
        radius: Kirigami.Units.cornerRadius
    }

    // Motion, for the stretch around the window.
    FrigateRequest {
        id: motionList
        auto: true
        path: "/api/review/activity/motion" + line.timeline.motionQuery + "&cameras=" + line.camera
        onFinished: if (motionList.ok) line.timeline.setMotion(line.camera, motionList.path, motionList.result)
    }
    Repeater {
        model: line.timeline.showMotion && motionList.ok ? motionList.result : []
        Rectangle {
            required property real start_time
            required property real motion
            x: (start_time - line.timeline.start) * line.timeline.scale
            width: Math.max(1, line.timeline.motionScale * line.timeline.scale - 1)
            // Frigate scales each hour's motion from 0; any bucket had some.
            height: line.height * (line.size === "small" ? 0.8 : 0.5) * Math.max(0.1, motion / 100)
            anchors.bottom: parent.bottom
            color: Kirigami.Theme.disabledTextColor
            opacity: 0.5
        }
    }

    // Under the cards: hovering previews, letting go plays.
    MouseArea {
        id: mouse
        anchors.fill: parent
        hoverEnabled: true
        cursorShape: Qt.PointingHandCursor
        onPositionChanged: line.timeline.hover(line.camera, line.timeline.timeAt(mouseX))
        onExited: if (!pressed) line.timeline.hover("", 0)
        onReleased: {
            line.picked(line.timeline.timeAt(mouseX))
            if (!containsMouse) line.timeline.hover("", 0)
        }
        onCanceled: line.timeline.hover("", 0)
    }
    WheelHandler {
        id: scroll
        acceptedDevices: PointerDevice.Mouse | PointerDevice.TouchPad
        onWheel: event => line.timeline.wheel(event.angleDelta.y, event.angleDelta.x, event.modifiers, scroll.point.position.x / line.width)
    }

    // Review items.
    Repeater {
        model: line.timeline.lanes[line.camera] || []
        TimelineCard {
            id: card
            timeline: line.timeline
            camera: line.camera
            small: line.size === "small"
            laneWidth: line.width
            height: line.height
            onActivated: line.picked(card.start - 5)
        }
    }

    // The moment under the pointer.
    Rectangle {
        visible: mouse.containsMouse || mouse.pressed
        x: mouse.mouseX
        width: 1
        height: line.height
        color: Kirigami.Theme.textColor
        opacity: 0.6
    }

    // The recorded frame there, above the lane.
    Controls.Popup {
        id: preview
        visible: line.timeline.previewCamera === line.camera && line.timeline.previewTime > 0
        closePolicy: Controls.Popup.NoAutoClose
        x: Math.max(0, Math.min(line.width - width, (line.timeline.previewTime - line.timeline.start) * line.timeline.scale - width / 2))
        y: -height - Kirigami.Units.smallSpacing
        padding: Kirigami.Units.smallSpacing
        contentItem: Column {
            spacing: Kirigami.Units.smallSpacing
            Rectangle {
                width: Kirigami.Units.gridUnit * 14
                height: width * 9 / 16
                color: "black"
                Image {
                    id: frame
                    anchors.fill: parent
                    source: line.timeline.previewShown
                    fillMode: Image.PreserveAspectFit
                    asynchronous: true
                }
                Controls.BusyIndicator {
                    anchors.centerIn: parent
                    running: frame.status !== Image.Ready
                }
            }
            Controls.Label {
                text: App.client.cameraName(line.camera) + " · " + App.time(line.timeline.previewTime)
                font: Kirigami.Theme.smallFont
            }
        }
    }
}
