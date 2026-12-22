// Draws one of Perch's Plasma QML files, for tools/plasma-check.sh:
// `kqml Shot.qml -- FILE.qml OUT.png DELAY_MS WIDTHxHEIGHT JSON_PROPERTIES`.
// It says how many cameras the file shows.
import QtQuick

Item {
    id: root
    readonly property var args: Qt.application.arguments.slice(Qt.application.arguments.indexOf("--") + 1)
    width: parseInt(args[3]); height: parseInt(args[3].split("x")[1])

    Rectangle { anchors.fill: parent }
    Loader {
        id: loader
        anchors.fill: parent
        Component.onCompleted: setSource("file://" + root.args[0], JSON.parse(root.args[4]))
    }
    Timer {
        interval: parseInt(root.args[2]); running: true
        onTriggered: {
            console.info("shot: cameras", loader.item && loader.item.cameras ? loader.item.cameras.length : "none")
            root.grabToImage(r => { r.saveToFile(root.args[1]); Qt.quit() })
        }
    }
}
