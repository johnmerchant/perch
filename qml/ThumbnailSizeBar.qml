import QtQuick
import QtQuick.Controls as Controls
import QtQuick.Layouts
import org.kde.kirigami as Kirigami
import dev.johnmerchant.perch

// Under a page of pictures: how many there are, whether they have captions,
// and how large they are, in grid units.
Controls.ToolBar {
    id: bar
    property alias value: slider.value
    property alias from: slider.from
    property alias to: slider.to
    /// How many pictures are loaded, and whether those are all.
    property int count: 0
    property bool all: false
    /// The user chose another `value`.
    signal moved()

    position: Controls.ToolBar.Footer
    contentItem: RowLayout {
        spacing: Kirigami.Units.smallSpacing
        Controls.Label {
            Layout.fillWidth: true
            Layout.leftMargin: Kirigami.Units.smallSpacing
            elide: Text.ElideRight
            opacity: 0.7
            text: bar.count === 0 ? "" : bar.all ? qsTr("%1 in all").arg(bar.count) : qsTr("The first %1; scroll for more").arg(bar.count)
        }
        Controls.ToolButton {
            icon.name: "view-list-details"
            text: qsTr("Captions")
            checkable: true
            checked: App.settings.tileCaptions
            onToggled: App.settings.tileCaptions = checked
            Controls.ToolTip.text: qsTr("Say what each picture is under it")
            Controls.ToolTip.visible: hovered
        }
        Controls.ToolButton {
            icon.name: "zoom-out"
            text: qsTr("Smaller Thumbnails")
            display: Controls.AbstractButton.IconOnly
            enabled: slider.value > slider.from
            onClicked: { slider.decrease(); bar.moved() }
            Controls.ToolTip.text: text; Controls.ToolTip.visible: hovered
        }
        Controls.Slider {
            id: slider
            Layout.fillWidth: true
            Layout.maximumWidth: Kirigami.Units.gridUnit * 10
            Accessible.name: qsTr("Thumbnail size")
            stepSize: 1
            onMoved: bar.moved()
        }
        Controls.ToolButton {
            icon.name: "zoom-in"
            text: qsTr("Larger Thumbnails")
            display: Controls.AbstractButton.IconOnly
            enabled: slider.value < slider.to
            onClicked: { slider.increase(); bar.moved() }
            Controls.ToolTip.text: text; Controls.ToolTip.visible: hovered
        }
    }
}
