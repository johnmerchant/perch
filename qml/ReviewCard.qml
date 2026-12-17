import QtQuick
import QtQuick.Controls as Controls
import QtQuick.Layouts
import org.kde.kirigami as Kirigami
import dev.johnmerchant.perch

// A review segment (alert or detection): thumbnail, what and where.
Controls.ItemDelegate {
    id: card
    required property var item
    property bool compact: false

    readonly property bool alert: item.severity === "alert"
    readonly property bool reviewed: !!item.has_been_reviewed
    readonly property bool ongoing: item.end_time === null || item.end_time === undefined

    hoverEnabled: true
    padding: Kirigami.Units.smallSpacing

    contentItem: RowLayout {
        spacing: Kirigami.Units.largeSpacing

        Rectangle {
            Layout.preferredWidth: card.compact ? Kirigami.Units.gridUnit * 5 : Kirigami.Units.gridUnit * 9
            Layout.preferredHeight: Layout.preferredWidth * 9 / 16
            radius: Kirigami.Units.cornerRadius
            color: "black"
            clip: true
            Image {
                anchors.fill: parent
                fillMode: Image.PreserveAspectCrop
                asynchronous: true
                source: App.image(App.filePath(card.item.thumb_path))
                opacity: card.reviewed ? 0.6 : 1
            }
            Rectangle {
                anchors { left: parent.left; top: parent.top; bottom: parent.bottom }
                width: 3
                color: card.alert ? Kirigami.Theme.negativeTextColor : Kirigami.Theme.neutralTextColor
            }
        }

        ColumnLayout {
            Layout.fillWidth: true
            spacing: 0
            Controls.Label {
                Layout.fillWidth: true
                text: App.labelsText(card.item)
                font.bold: !card.reviewed
                elide: Text.ElideRight
            }
            Controls.Label {
                Layout.fillWidth: true
                text: App.cameraName(card.item.camera)
                    + ((card.item.data && card.item.data.zones && card.item.data.zones.length)
                       ? " · " + card.item.data.zones.map(App.labelName).join(", ") : "")
                elide: Text.ElideRight
                opacity: 0.8
            }
            Controls.Label {
                Layout.fillWidth: true
                text: App.time(card.item.start_time) + " · "
                    + (card.ongoing ? qsTr("ongoing") : App.duration(card.item.end_time - card.item.start_time))
                opacity: 0.7
                font: Kirigami.Theme.smallFont
            }
        }

        Kirigami.Icon {
            visible: !card.compact
            source: card.alert ? "dialog-warning" : "view-visible"
            Layout.preferredWidth: Kirigami.Units.iconSizes.small
            Layout.preferredHeight: Layout.preferredWidth
            opacity: card.reviewed ? 0.4 : 1
        }
    }
}
