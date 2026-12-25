import org.kde.layershell as LayerShell

LivePopupWindow {
    id: win
    onTop: popup.keepsOnTop()
    LayerShell.Window.scope: "perch-live-popup"
    LayerShell.Window.layer: LayerShell.Window.LayerOverlay
    LayerShell.Window.anchors: (win.atTop ? LayerShell.Window.AnchorTop : LayerShell.Window.AnchorBottom)
        | (win.atLeft ? LayerShell.Window.AnchorLeft : LayerShell.Window.AnchorRight)
    LayerShell.Window.keyboardInteractivity: LayerShell.Window.KeyboardInteractivityNone
}
