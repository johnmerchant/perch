import QtQuick
import dev.johnmerchant.perch

// A camera's latest frame, refreshed every `interval` seconds without
// flicker: the next frame loads behind the current one, then they swap.
Item {
    id: root
    property string camera
    property int frameHeight: 360
    property int interval: App.settings.snapshotInterval
    property bool active: visible
    property int fillMode: Image.PreserveAspectCrop
    readonly property bool ready: a.status === Image.Ready || b.status === Image.Ready

    property int _tick: 0
    property bool _aFront: true

    function _url(): url {
        return App.client.image("/api/" + camera + "/latest.webp?h=" + frameHeight + "&t=" + _tick)
    }

    Timer {
        interval: Math.max(1, root.interval) * 1000
        running: root.active && root.camera !== ""
        repeat: true
        triggeredOnStart: true
        onTriggered: {
            root._tick++
            const back = root._aFront ? b : a
            back.source = root._url()
        }
    }

    Image {
        id: a
        anchors.fill: parent
        fillMode: root.fillMode
        cache: false
        asynchronous: true
        visible: root._aFront
        onStatusChanged: if (status === Image.Ready && !root._aFront) root._aFront = true
    }
    Image {
        id: b
        anchors.fill: parent
        fillMode: root.fillMode
        cache: false
        asynchronous: true
        visible: !root._aFront
        onStatusChanged: if (status === Image.Ready && root._aFront && source.toString() !== "") root._aFront = false
    }
}
