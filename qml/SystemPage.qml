pragma ComponentBehavior: Bound

import QtQuick
import QtQuick.Controls as Controls
import QtQuick.Layouts
import org.kde.kirigami as Kirigami
import org.kde.kirigamiaddons.formcard as FormCard
import dev.johnmerchant.perch

// How Frigate is doing: services, detectors, cameras, storage and logs.
Kirigami.ScrollablePage {
    id: page
    title: qsTr("System")

    property string tab: "overview"
    // The event socket's stats, newer than the first answer once they come.
    readonly property var stats: App.client.stats || (statsRequest.ok ? statsRequest.result : null)
    readonly property var storage: storageRequest.ok ? storageRequest.result : ({})
    property string logService: "frigate"
    // Frigate reads logs from files under /dev/shm; installs that log to the
    // journal instead answer with an error message.
    readonly property string logText: logRequest.loading ? ""
        : logRequest.ok && logRequest.result.lines ? logRequest.result.lines.join("\n")
        : qsTr("Frigate has no logs to show: %1").arg(logRequest.error || qsTr("unknown error"))

    function loadStats(): void { statsRequest.send() }
    function loadStorage(): void { storageRequest.send() }
    function loadLogs(): void { logRequest.send() }
    FrigateRequest { id: statsRequest; auto: true; path: "/api/stats" }
    FrigateRequest { id: storageRequest; auto: true; path: "/api/recordings/storage" }
    FrigateRequest { id: logRequest; auto: page.tab === "logs"; path: page.tab === "logs" ? "/api/logs/" + page.logService + "?start=-300" : "" }
    FrigateRequest {
        id: restart
        onFinished: restart.ok ? App.noticeRaised(qsTr("Frigate is restarting.")) : App.errorRaised(qsTr("Could not restart Frigate."))
    }

    actions: [
        Kirigami.Action {
            icon.name: "view-refresh"; text: qsTr("Refresh")
            onTriggered: { page.loadStats(); page.loadStorage(); if (page.tab === "logs") page.loadLogs() }
        },
        Kirigami.Action {
            icon.name: "system-reboot"; text: qsTr("Restart Frigate…")
            displayHint: Kirigami.DisplayHint.AlwaysHide
            onTriggered: restartDialog.open()
        }
    ]

    Kirigami.PromptDialog {
        id: restartDialog
        title: qsTr("Restart Frigate?")
        subtitle: qsTr("Cameras stop recording and detecting until it is back, usually within a minute.")
        standardButtons: Kirigami.Dialog.Cancel
        customFooterActions: Kirigami.Action {
            text: qsTr("Restart"); icon.name: "system-reboot"
            onTriggered: { restartDialog.close(); restart.sendTo("POST", "/api/restart", undefined) }
        }
    }

    header: Controls.ToolBar {
        Controls.TabBar {
            Controls.TabButton { text: qsTr("Overview"); width: implicitWidth; checked: page.tab === "overview"; onClicked: page.tab = "overview" }
            Controls.TabButton { text: qsTr("Cameras"); width: implicitWidth; checked: page.tab === "cameras"; onClicked: page.tab = "cameras" }
            Controls.TabButton { text: qsTr("Storage"); width: implicitWidth; checked: page.tab === "storage"; onClicked: page.tab = "storage" }
            Controls.TabButton { text: qsTr("Logs"); width: implicitWidth; checked: page.tab === "logs"; onClicked: page.tab = "logs" }
        }
    }

    readonly property var service: stats && stats.service ? stats.service : ({})

    function uptime(s: real): string {
        if (!s) return "—"
        const d = Math.floor(s / 86400), h = Math.floor(s % 86400 / 3600), m = Math.floor(s % 3600 / 60)
        return d > 0 ? qsTr("%1 d %2 h").arg(d).arg(h) : qsTr("%1 h %2 min").arg(h).arg(m)
    }
    function usageFor(pid: int): string {
        const u = stats && stats.cpu_usages && pid ? stats.cpu_usages[String(pid)] : null
        return u ? qsTr("CPU %1% · memory %2%").arg(u.cpu).arg(u.mem) : ""
    }

    ColumnLayout {
        spacing: 0

        // ---- Overview ----
        ColumnLayout {
            visible: page.tab === "overview"
            Layout.fillWidth: true
            spacing: 0
            FormCard.FormHeader { title: qsTr("Frigate") }
            FormCard.FormCard {
                FormCard.FormTextDelegate { text: qsTr("Version"); description: page.service.version || App.client.version }
                FormCard.FormDelegateSeparator { visible: !!page.service.latest_version && page.service.latest_version !== page.service.version }
                FormCard.FormTextDelegate {
                    visible: !!page.service.latest_version && page.service.latest_version !== "disabled" && page.service.latest_version !== page.service.version
                    icon.name: "update-none"; text: qsTr("Update available"); description: page.service.latest_version || ""
                }
                FormCard.FormDelegateSeparator {}
                FormCard.FormTextDelegate { text: qsTr("Up for"); description: page.uptime(page.service.uptime) }
                FormCard.FormDelegateSeparator {}
                FormCard.FormTextDelegate { text: qsTr("Server"); description: App.client.serverUrl }
                FormCard.FormDelegateSeparator {}
                FormCard.FormTextDelegate {
                    text: qsTr("Live updates")
                    description: App.client.online ? qsTr("Connected") : qsTr("Disconnected")
                    icon.name: App.client.online ? "network-connect" : "network-disconnect"
                }
            }
            FormCard.FormHeader { title: qsTr("Detectors") }
            FormCard.FormCard {
                Repeater {
                    model: page.stats && page.stats.detectors ? Object.keys(page.stats.detectors) : []
                    FormCard.FormTextDelegate {
                        required property string modelData
                        readonly property var d: page.stats.detectors[modelData]
                        icon.name: "cpu"
                        text: modelData
                        description: qsTr("Inference %1 ms").arg((d.inference_speed || 0).toFixed(1))
                                     + (page.usageFor(d.pid) ? " · " + page.usageFor(d.pid) : "")
                    }
                }
            }
            FormCard.FormHeader { title: qsTr("GPUs"); visible: gpuRepeater.count > 0 }
            FormCard.FormCard {
                visible: gpuRepeater.count > 0
                Repeater {
                    id: gpuRepeater
                    model: page.stats && page.stats.gpu_usages ? Object.keys(page.stats.gpu_usages) : []
                    FormCard.FormTextDelegate {
                        required property string modelData
                        readonly property var g: page.stats.gpu_usages[modelData]
                        icon.name: "video-card"
                        text: modelData
                        description: [g.gpu ? qsTr("GPU %1").arg(g.gpu) : "", g.mem ? qsTr("memory %1").arg(g.mem) : "",
                                      g.enc ? qsTr("encoder %1").arg(g.enc) : "", g.dec ? qsTr("decoder %1").arg(g.dec) : ""]
                                     .filter(x => x).join(" · ")
                    }
                }
            }
        }

        // ---- Cameras ----
        ColumnLayout {
            visible: page.tab === "cameras"
            Layout.fillWidth: true
            spacing: 0
            Repeater {
                model: page.stats && page.stats.cameras ? Object.keys(page.stats.cameras) : []
                ColumnLayout {
                    id: cam
                    required property string modelData
                    readonly property var c: page.stats.cameras[modelData]
                    Layout.fillWidth: true
                    spacing: 0
                    FormCard.FormHeader { title: App.client.cameraName(cam.modelData) }
                    FormCard.FormCard {
                        FormCard.FormTextDelegate {
                            text: qsTr("Frames")
                            description: qsTr("Camera %1 fps · processed %2 fps · detections %3 fps · skipped %4 fps")
                                .arg(cam.c.camera_fps).arg(cam.c.process_fps).arg(cam.c.detection_fps).arg(cam.c.skipped_fps)
                        }
                        FormCard.FormDelegateSeparator {}
                        FormCard.FormTextDelegate { text: qsTr("Capture"); description: page.usageFor(cam.c.capture_pid) || "—" }
                        FormCard.FormDelegateSeparator {}
                        FormCard.FormTextDelegate { text: qsTr("FFmpeg"); description: page.usageFor(cam.c.ffmpeg_pid) || "—" }
                        FormCard.FormDelegateSeparator { visible: cam.c.audio_dBFS !== undefined && cam.c.audio_dBFS !== 0 }
                        FormCard.FormTextDelegate {
                            visible: cam.c.audio_dBFS !== undefined && cam.c.audio_dBFS !== 0
                            text: qsTr("Audio level"); description: qsTr("%1 dBFS").arg(cam.c.audio_dBFS)
                        }
                    }
                }
            }
        }

        // ---- Storage ----
        ColumnLayout {
            visible: page.tab === "storage"
            Layout.fillWidth: true
            spacing: 0
            FormCard.FormHeader { title: qsTr("Disks") }
            FormCard.FormCard {
                Repeater {
                    model: page.service.storage ? Object.keys(page.service.storage) : []
                    FormCard.AbstractFormDelegate {
                        id: disk
                        required property string modelData
                        readonly property var s: page.service.storage[modelData]
                        background: null
                        contentItem: ColumnLayout {
                            Controls.Label { text: disk.modelData; font.bold: true }
                            Controls.ProgressBar { Layout.fillWidth: true; from: 0; to: disk.s.total || 1; value: disk.s.used || 0 }
                            Controls.Label {
                                text: qsTr("%1 used of %2 · %3 free").arg(App.bytes(disk.s.used)).arg(App.bytes(disk.s.total)).arg(App.bytes(disk.s.free))
                                opacity: 0.7; font: Kirigami.Theme.smallFont
                            }
                        }
                    }
                }
            }
            FormCard.FormHeader { title: qsTr("Recordings by Camera") }
            FormCard.FormCard {
                Repeater {
                    model: Object.keys(page.storage).filter(k => typeof page.storage[k] === "object")
                    FormCard.FormTextDelegate {
                        required property string modelData
                        readonly property var s: page.storage[modelData]
                        text: App.client.cameraName(modelData)
                        description: qsTr("%1 · %2 per hour · %3% of recordings")
                            .arg(App.bytes(s.usage || 0)).arg(App.bytes(s.bandwidth || 0)).arg((s.usage_percent || 0).toFixed(1))
                    }
                }
            }
        }

        // ---- Logs ----
        ColumnLayout {
            visible: page.tab === "logs"
            Layout.fillWidth: true
            Layout.margins: Kirigami.Units.largeSpacing
            RowLayout {
                Controls.ComboBox {
                    model: ["frigate", "go2rtc", "nginx"]
                    onActivated: index => page.logService = model[index]
                }
                Item { Layout.fillWidth: true }
                Controls.Button { icon.name: "edit-copy"; text: qsTr("Copy"); onClicked: { logArea.selectAll(); logArea.copy(); logArea.deselect() } }
            }
            Controls.TextArea {
                id: logArea
                Layout.fillWidth: true
                readOnly: true
                wrapMode: TextEdit.NoWrap
                font.family: "monospace"
                font.pointSize: Kirigami.Theme.smallFont.pointSize
                text: page.logText
            }
        }
    }
}
