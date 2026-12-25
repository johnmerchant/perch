import QtQuick
import QtQuick.Controls as Controls
import QtQuick.Layouts
import org.kde.kirigami as Kirigami

// Under a page of pictures: how large they are, in grid units.
Controls.ToolBar {
    id: bar
    property alias value: slider.value
    property alias from: slider.from
    property alias to: slider.to
    /// The user chose another `value`.
    signal moved()

    position: Controls.ToolBar.Footer
    contentItem: RowLayout {
        spacing: Kirigami.Units.smallSpacing
        Item { Layout.fillWidth: true }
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
