pragma ComponentBehavior: Bound

import QtQuick
import QtQuick.Controls as Controls
import QtQuick.Layouts
import org.kde.kirigami as Kirigami
import dev.johnmerchant.perch

// A camera's live picture, as large as it goes: digital zoom and pan (Ctrl
// and the wheel, or a pinch, to zoom; drag to pan; double-click, 0 or the
// button for the whole picture again) and its picture adjustments. The
// camera page and a camera's own window show one.
VideoView {
    id: view
    required property string camera
    /// Its keyboard shortcuts (+, −, 0) work.
    property bool shortcutsEnabled: true
    readonly property ZoomPan zoomPan: zoomer
    onCameraChanged: zoomer.reset()
    /// Its window's title: the camera, and what is going on.
    readonly property string caption: _state === "" ? App.client.cameraName(camera) : App.client.cameraName(camera) + " · " + _state
    readonly property string _happening: App.live.happening(camera, App.live.revision)
    readonly property string _state: held ? qsTr("Paused")
        : reconnecting || !App.client.online ? qsTr("Reconnecting…")
        : _happening !== "" ? qsTr("%1 now").arg(_happening) : ""

    sources: App.client.cameraLiveUrls(camera, App.settings.liveStream, true)
    aspect: App.settings.liveStream === "sub" ? App.client.cameraAspect(camera) : 0
    shape: App.client.cameraAspect(camera)
    live: true
    liveCamera: camera
    fallbackImage: App.client.image("/api/" + camera + "/latest.webp?h=720")

    zoom: zoomer.zoom
    panX: zoomer.panX
    panY: zoomer.panY
    brightness: App.live.adjustment(camera, "brightness", App.live.revision)
    contrast: App.live.adjustment(camera, "contrast", App.live.revision)
    saturation: App.live.adjustment(camera, "saturation", App.live.revision)
    onZoomResetRequested: zoomer.reset()

    ZoomPan {
        id: zoomer
        width: view.width
        height: view.height
    }

    WheelHandler {
        id: wheelZoom
        target: null
        acceptedModifiers: Qt.ControlModifier
        onRotationChanged: zoomer.wheelTo(wheelZoom.rotation, wheelZoom.point.position.x, wheelZoom.point.position.y)
    }
    PinchHandler {
        id: pinch
        target: null
        onActiveChanged: if (pinch.active) zoomer.pinchBegin()
        onActiveScaleChanged: zoomer.pinchTo(pinch.activeScale, pinch.centroid.position.x, pinch.centroid.position.y)
    }
    DragHandler {
        id: pan
        target: null
        enabled: zoomer.zoomed
        cursorShape: pan.active ? Qt.ClosedHandCursor : Qt.OpenHandCursor
        onActiveChanged: if (pan.active) zoomer.dragBegin()
        onActiveTranslationChanged: zoomer.dragTo(pan.activeTranslation.x, pan.activeTranslation.y)
    }

    Shortcut { enabled: view.shortcutsEnabled; sequences: [StandardKey.ZoomIn, "+", "="]; onActivated: zoomer.zoomBy(1) }
    Shortcut { enabled: view.shortcutsEnabled; sequences: [StandardKey.ZoomOut, "-"]; onActivated: zoomer.zoomBy(-1) }
    Shortcut { enabled: view.shortcutsEnabled; sequences: ["0", "Ctrl+0"]; onActivated: zoomer.reset() }

    // Zoom controls, top right, while the pointer is over the picture or
    // it is zoomed in.
    Kirigami.ShadowedRectangle {
        anchors { top: parent.top; right: parent.right; margins: Kirigami.Units.largeSpacing }
        width: zoomRow.implicitWidth + Kirigami.Units.smallSpacing * 2
        height: zoomRow.implicitHeight + Kirigami.Units.smallSpacing * 2
        radius: Kirigami.Units.cornerRadius
        color: Qt.rgba(0, 0, 0, 0.6)
        opacity: zoomHover.hovered || zoomer.zoomed ? 1 : 0
        visible: opacity > 0
        Behavior on opacity { NumberAnimation { duration: Kirigami.Units.shortDuration } }
        Kirigami.Theme.colorSet: Kirigami.Theme.Complementary
        Kirigami.Theme.inherit: false

        RowLayout {
            id: zoomRow
            anchors.centerIn: parent
            spacing: 0
            Controls.ToolButton {
                icon.name: "zoom-out"
                text: qsTr("Zoom Out")
                display: Controls.AbstractButton.IconOnly
                enabled: zoomer.zoomed
                onClicked: zoomer.zoomBy(-1)
                Controls.ToolTip.text: text; Controls.ToolTip.visible: hovered
            }
            Controls.Label {
                text: qsTr("%1×").arg(Math.round(zoomer.zoom * 10) / 10)
                color: "white"
                font.features: { "tnum": 1 }
                Layout.minimumWidth: Kirigami.Units.gridUnit * 2
                horizontalAlignment: Text.AlignHCenter
            }
            Controls.ToolButton {
                icon.name: "zoom-in"
                text: qsTr("Zoom In")
                display: Controls.AbstractButton.IconOnly
                enabled: zoomer.zoom < 8
                onClicked: zoomer.zoomBy(1)
                Controls.ToolTip.text: text; Controls.ToolTip.visible: hovered
            }
            Controls.ToolButton {
                icon.name: "zoom-original"
                text: qsTr("Whole Picture")
                display: Controls.AbstractButton.IconOnly
                enabled: zoomer.zoomed
                onClicked: zoomer.reset()
                Controls.ToolTip.text: text; Controls.ToolTip.visible: hovered
            }
        }
    }
    HoverHandler { id: zoomHover }
}
