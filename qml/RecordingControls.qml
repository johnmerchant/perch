import QtQuick
import dev.johnmerchant.perch

// Lets the desktop control a recording that plays in `video`: the task
// manager's buttons, the media keys. Only while it plays or is paused in a
// window that is shown.
RecordingPlayer {
    id: controls
    required property VideoView video

    open: video.opened && !video.windowHidden
    playing: video.playing
    title: video.recordingOf
    subtitle: App.whereAndWhen(App.client.cameraName(video.recordingCamera), video.startTime)
    position: video.player.position / 1000
    length: video.player.duration / 1000
    rate: video.playbackRate
    onPlay: video.player.play()
    onPause: video.player.pause()
    onSeek: video.seekTo(controls.target)
    onRaise: App.window.showMain()
}
