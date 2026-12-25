import QtQuick
import org.kde.kirigami as Kirigami

Item {
    id: strip

    property var items: []
    property real now: Date.now() / 1000
    readonly property real daySeconds: 86400
    readonly property real tickSeconds: 21600

    signal picked(var item)

    implicitHeight: Kirigami.Units.gridUnit * 1.6
    Accessible.role: Accessible.Chart
    Accessible.name: items.length + " items in the last 24 hours"

    function xOf(t) { return (t - (now - daySeconds)) / daySeconds * width }

    Rectangle {
        anchors { left: parent.left; right: parent.right; top: parent.top }
        height: Kirigami.Units.gridUnit
        radius: Kirigami.Units.cornerRadius
        color: Qt.alpha(Kirigami.Theme.textColor, 0.08)
    }
    Repeater {
        model: 4
        Item {
            required property int index
            readonly property real t: Math.ceil((strip.now - strip.daySeconds) / strip.tickSeconds) * strip.tickSeconds + index * strip.tickSeconds
            x: strip.xOf(t)
            visible: x >= 0 && x <= strip.width
            Rectangle { width: 1; height: Kirigami.Units.gridUnit; color: Qt.alpha(Kirigami.Theme.textColor, 0.25) }
            Text {
                y: Kirigami.Units.gridUnit
                text: Qt.formatTime(new Date(parent.t * 1000), "HH:mm")
                font: Kirigami.Theme.smallFont
                color: Kirigami.Theme.textColor
                opacity: 0.6
            }
        }
    }
    Repeater {
        model: strip.items
        Rectangle {
            required property var modelData
            x: strip.xOf(modelData.start)
            y: modelData.severity === "alert" ? 0 : Kirigami.Units.gridUnit * 0.35
            width: Math.max(3, strip.xOf(modelData.end || strip.now) - x)
            height: modelData.severity === "alert" ? Kirigami.Units.gridUnit : Kirigami.Units.gridUnit * 0.3
            radius: 1
            color: modelData.severity === "alert" ? Kirigami.Theme.negativeTextColor : Kirigami.Theme.neutralTextColor
            opacity: modelData.reviewed ? 0.45 : 1
        }
    }
    MouseArea {
        anchors.fill: parent
        cursorShape: strip.items.length ? Qt.PointingHandCursor : Qt.ArrowCursor
        onClicked: mouse => {
            let nearest = null, nearestDistance = Kirigami.Units.gridUnit * 0.6
            for (const it of strip.items) {
                const x0 = strip.xOf(it.start), x1 = Math.max(x0 + 3, strip.xOf(it.end || strip.now))
                const d = mouse.x < x0 ? x0 - mouse.x : mouse.x > x1 ? mouse.x - x1 : 0
                if (d < nearestDistance) { nearestDistance = d; nearest = it }
            }
            if (nearest) strip.picked(nearest)
        }
    }
}
