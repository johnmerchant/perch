import QtQuick
import dev.johnmerchant.perch

QtObject {
    required property string camera
    readonly property string quality: App.client.cameraConnection(App.client.stats, camera)
    readonly property bool unstable: quality !== "" && quality !== "excellent"
    readonly property string name: quality === "excellent" ? qsTr("Excellent")
        : quality === "fair" ? qsTr("Fair")
        : quality === "poor" ? qsTr("Poor")
        : quality === "unusable" ? qsTr("Unusable") : quality
}
