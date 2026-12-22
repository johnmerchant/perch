import org.kde.layershell as LayerShell

// The live pop-up on Wayland, where a window can neither place itself nor
// stay on top: a layer surface can, over full-screen windows too. The one
// file that imports LayerShellQt, which Perch runs without. A compositor
// without wlr-layer-shell (GNOME's) shows it as an ordinary window.
LivePopupWindow {
    id: win
    onTop: popup.keepsOnTop()
    LayerShell.Window.scope: "perch-live-popup"
    LayerShell.Window.layer: LayerShell.Window.LayerOverlay
    LayerShell.Window.anchors: (win.atTop ? LayerShell.Window.AnchorTop : LayerShell.Window.AnchorBottom)
        | (win.atLeft ? LayerShell.Window.AnchorLeft : LayerShell.Window.AnchorRight)
    // Never the keyboard: it opens while the user types elsewhere.
    LayerShell.Window.keyboardInteractivity: LayerShell.Window.KeyboardInteractivityNone
}
