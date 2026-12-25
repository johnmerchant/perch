import QtQuick
import org.kde.kirigami as Kirigami

Item {
    id: icon

    property bool alert: false
    property bool inactive: false
    property string tooltip: ""

    Accessible.role: Accessible.Graphic
    Accessible.name: tooltip

    Kirigami.Icon {
        anchors.fill: parent
        source: "dev.johnmerchant.Perch-symbolic"
        fallback: Qt.resolvedUrl("../icons/dev.johnmerchant.Perch-symbolic.svg")
        isMask: true
        color: Kirigami.Theme.textColor
        opacity: icon.inactive ? 0.5 : 1
    }

    Rectangle {
        visible: icon.alert
        width: Math.round(Math.min(icon.width, icon.height) * 0.36)
        height: width
        radius: width / 2
        anchors { top: parent.top; right: parent.right }
        color: Kirigami.Theme.negativeTextColor
        border.width: 1
        border.color: Kirigami.Theme.backgroundColor
    }
}
