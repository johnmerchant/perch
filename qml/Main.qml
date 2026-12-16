import QtCore
import QtQuick
import org.kde.kirigami as Kirigami
import org.perch

Kirigami.ApplicationWindow {
    id: root
    title: "Perch"
    width: 1100
    height: 720

    FrigateClient {
        id: frigate
        serverUrl: settings.serverUrl
        username: settings.username
        onConnectedChanged: {
            if (connected) {
                settings.serverUrl = serverUrl
                settings.username = username
                root.pageStack.replace(Qt.resolvedUrl("CamerasPage.qml"), { client: frigate })
            }
        }
    }

    Settings {
        id: settings
        property string serverUrl: ""
        property string username: ""
    }

    pageStack.initialPage: ConnectPage { client: frigate }

    Component.onCompleted: {
        if (settings.serverUrl !== "")
            frigate.connectToServer()
    }
}
