pragma ComponentBehavior: Bound

import QtQuick
import org.kde.kirigami as Kirigami
import dev.johnmerchant.perch

Item {
    id: line
    required property TimelineView timeline
    required property string camera
    property string size: "medium"
    property bool highlighted: false

    signal picked(real time)

    clip: true

    Rectangle {
        anchors.fill: parent
        color: line.highlighted ? Qt.alpha(Kirigami.Theme.highlightColor, 0.18) : Kirigami.Theme.alternateBackgroundColor
        radius: Kirigami.Units.cornerRadius
    }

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
            readonly property real leastShown: 0.1
            height: line.height * (line.size === "small" ? 0.8 : 0.5) * Math.max(leastShown, motion / 100)
            anchors.bottom: parent.bottom
            color: Kirigami.Theme.disabledTextColor
            opacity: 0.5
        }
    }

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

    Rectangle {
        id: pointedMoment
        visible: mouse.containsMouse || mouse.pressed
        x: mouse.mouseX
        width: 1
        height: line.height
        color: Kirigami.Theme.textColor
        opacity: 0.6
    }
}
