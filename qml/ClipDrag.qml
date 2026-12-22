import QtQuick
import dev.johnmerchant.perch

// Drags a clip or picture out of Perch, from the item it is put in: into a
// file manager, an email or a chat. When it is `pulled`, say which with one
// of App.window.dragOut.source's functions; DragOut does the rest. Mouse and
// pen only: a finger scrolls.
DragHandler {
    id: handler
    /// What is shown under the pointer.
    property url picture
    signal pulled()

    target: null
    acceptedDevices: PointerDevice.Mouse | PointerDevice.TouchPad | PointerDevice.Stylus
    // From the button or list it is in: a drag is not a click.
    grabPermissions: PointerHandler.CanTakeOverFromAnything
    onActiveChanged: if (active) {
        App.window.dragOut.by = handler
        App.window.dragOut.picture = picture
        pulled()
    }
}
