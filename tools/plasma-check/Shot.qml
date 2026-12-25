import QtQuick

Item {
    id: root
    readonly property var args: Qt.application.arguments.slice(Qt.application.arguments.indexOf("--") + 1)
    readonly property string shownFile: args[0]
    readonly property string savedImage: args[1]
    readonly property int delayMs: parseInt(args[2])
    readonly property string widthByHeight: args[3]
    readonly property string propertiesJson: args[4]
    width: parseInt(widthByHeight); height: parseInt(widthByHeight.split("x")[1])

    Rectangle { anchors.fill: parent }
    Loader {
        id: loader
        anchors.fill: parent
        Component.onCompleted: setSource("file://" + root.shownFile, JSON.parse(root.propertiesJson))
    }
    Timer {
        interval: root.delayMs; running: true
        onTriggered: {
            console.info("shot: cameras", loader.item && loader.item.cameras ? loader.item.cameras.length : "none")
            root.grabToImage(r => { r.saveToFile(root.savedImage); Qt.quit() })
        }
    }
}
