import QtQuick
import QtQuick.Controls as Controls
import QtQuick.Layouts
import org.kde.kirigami as Kirigami
import dev.johnmerchant.perch

// The window's one source of drags to other apps. The app dropped on opens
// the file at once, so it has to be there: once something is pulled
// (ClipDrag) `source` fetches it, and the drag proper starts when it is in,
// if the button is still down.
Item {
    id: out
    /// What pulled: gone if its tile is.
    property DragHandler by
    property url picture
    readonly property alias source: fetched
    readonly property bool held: by !== null && by.active

    z: 1000
    Drag.dragType: Drag.Automatic
    Drag.supportedActions: Qt.CopyAction
    Drag.proposedAction: Qt.CopyAction
    Drag.mimeData: fetched.mime
    Drag.imageSource: picture
    Drag.hotSpot: Qt.point(-Kirigami.Units.largeSpacing, -Kirigami.Units.largeSpacing)
    Drag.onDragFinished: { Drag.active = false; fetched.done() }

    DragFile {
        id: fetched
        onReady: fetched.error === "" ? start.restart() : App.errorRaised(qsTr("Could not get it from Frigate: %1").arg(fetched.error))
    }
    // From the event loop: a drag runs until the drop.
    Timer {
        id: start
        interval: 0
        onTriggered: {
            if (out.held) {
                out.Drag.active = true
                return
            }
            fetched.done()
            App.noticeRaised(qsTr("Ready: drag it again to drop it."))
        }
    }

    Loader {
        active: out.held && fetched.loading
        x: active ? out.by.centroid.scenePosition.x + Kirigami.Units.largeSpacing : 0
        y: active ? out.by.centroid.scenePosition.y + Kirigami.Units.largeSpacing : 0
        sourceComponent: Controls.Pane {
            contentItem: RowLayout {
                Controls.BusyIndicator {
                    Layout.preferredWidth: Kirigami.Units.iconSizes.smallMedium
                    Layout.preferredHeight: Kirigami.Units.iconSizes.smallMedium
                }
                Controls.Label { text: qsTr("Getting it from Frigate…") }
            }
        }
    }
}
