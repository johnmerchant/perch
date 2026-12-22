import QtQuick
import dev.johnmerchant.perch

// Lets the desktop control a recording that plays in `view`: the task
// manager's buttons, the media keys. Only while it plays or is paused in a
// window that is shown.
RecordingPlayer {
    id: controls
    required property VideoView view

    open: view.opened && !view.windowHidden
    playing: view.playing
    title: view.recordingOf
    subtitle: App.whereAndWhen(App.client.cameraName(view.recordingCamera), view.startTime)
    position: view.player.position / 1000
    length: view.player.duration / 1000
    rate: view.playbackRate
    onPlay: view.player.play()
    onPause: view.player.pause()
    onSeek: view.seekTo(controls.target)
    onRaise: App.window.showMain()
}
