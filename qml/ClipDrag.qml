import QtQuick
import dev.johnmerchant.perch

DragHandler {
    id: handler
    property url picture
    signal pulled()

    target: null
    acceptedDevices: PointerDevice.Mouse | PointerDevice.TouchPad | PointerDevice.Stylus
    grabPermissions: PointerHandler.CanTakeOverFromAnything
    onActiveChanged: if (active) {
        App.window.dragOut.by = handler
        App.window.dragOut.picture = picture
        pulled()
    }
}
