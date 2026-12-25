import QtQuick
import QtQuick.Layouts
import org.kde.plasma.components as PlasmaComponents3
import org.kde.kirigami as Kirigami

PlasmaComponents3.ItemDelegate {
    id: row

    property var item
    property string title: item.labels || ""
    property string subtitle: (item.cameraTitle || "") + (item.ago ? " · " + item.ago : "")
    readonly property bool playable: !!item.clip
    property string liveUrl
    property real liveAspect: 0
    property bool popupOpen: true

    signal opened(var item)
    signal markReviewed(string id)

    enabled: playable || item.severity === "connection"
    onClicked: if (playable) opened(item)
    Accessible.name: title + ", " + subtitle

    Timer {
        id: pointerRests
        interval: 400
        running: row.hovered && row.popupOpen && row.playable
        onTriggered: video.active = true
    }
    Connections {
        target: row
        function onHoveredChanged() { if (!row.hovered) video.active = false }
        function onPopupOpenChanged() { if (!row.popupOpen) video.active = false }
    }

    contentItem: RowLayout {
        spacing: Kirigami.Units.largeSpacing
        Rectangle {
            Layout.preferredWidth: Kirigami.Units.gridUnit * 6
            Layout.preferredHeight: Kirigami.Units.gridUnit * 3.375
            color: "black"
            radius: Kirigami.Units.cornerRadius
            clip: true
            visible: row.item.severity !== "connection"
            Image {
                anchors.fill: parent
                fillMode: Image.PreserveAspectCrop
                asynchronous: true
                source: row.item.thumb || ""
            }
            Loader {
                id: video
                anchors.fill: parent
                active: false
                opacity: item && (item as VideoPreview).started ? 1 : 0
                sourceComponent: VideoPreview {
                    compact: true
                    live: row.liveUrl !== ""
                    source: live ? row.liveUrl : row.item.clip || ""
                    aspect: live ? row.liveAspect : 0
                }
            }
            Rectangle {
                anchors { left: parent.left; top: parent.top; bottom: parent.bottom }
                width: 3
                color: row.item.severity === "alert" ? Kirigami.Theme.negativeTextColor : Kirigami.Theme.neutralTextColor
            }
        }
        Kirigami.Icon {
            visible: row.item.severity === "connection"
            source: "network-disconnect"
            Layout.preferredWidth: Kirigami.Units.iconSizes.medium
            Layout.preferredHeight: Kirigami.Units.iconSizes.medium
        }
        ColumnLayout {
            Layout.fillWidth: true
            spacing: 0
            PlasmaComponents3.Label {
                Layout.fillWidth: true
                text: row.title
                font.weight: row.item.reviewed === false ? Font.Bold : Font.Normal
                elide: Text.ElideRight
            }
            PlasmaComponents3.Label {
                Layout.fillWidth: true
                text: row.subtitle
                opacity: 0.7
                font: Kirigami.Theme.smallFont
                elide: Text.ElideRight
            }
        }
        PlasmaComponents3.ToolButton {
            visible: row.item.reviewed === false
            icon.name: "checkmark"
            text: i18n("Mark reviewed")
            display: PlasmaComponents3.AbstractButton.IconOnly
            onClicked: row.markReviewed(row.item.id)
            PlasmaComponents3.ToolTip { text: parent.text }
        }
    }
}
