pragma ComponentBehavior: Bound

import QtQuick
import QtQuick.Controls as Controls
import QtQuick.Layouts
import org.kde.kirigami as Kirigami
import org.kde.kirigamiaddons.formcard as FormCard
import dev.johnmerchant.perch

// How Frigate is doing: load, detectors, GPUs, cameras, storage and logs.
// FrigateHealth (in the main window) reads Frigate's stats while Perch
// runs and works out everything shown here.
Kirigami.ScrollablePage {
    id: page
    title: qsTr("System")

    property string tab: "overview"
    readonly property FrigateHealth health: App.window.health
    /// See health::overview; figures Frigate lacks are -1.
    readonly property var o: health.overview
    /// See health::storage.
    readonly property var storage: health.storage
    readonly property string chartSpan: health.history.minutes >= 60
        ? qsTr("Last %1 h %2 min").arg(Math.floor(health.history.minutes / 60)).arg(health.history.minutes % 60)
        : health.history.minutes > 0 ? qsTr("Last %1 min").arg(health.history.minutes) : qsTr("Collecting…")
    property string logService: "frigate"
    // Frigate reads logs from files under /dev/shm; installs that log to the
    // journal instead answer with an error message.
    readonly property string logText: logRequest.loading ? ""
        : logRequest.ok && logRequest.result.lines ? logRequest.result.lines.join("\n")
        : qsTr("Frigate has no logs to show: %1").arg(logRequest.error || qsTr("unknown error"))

    FrigateRequest { id: logRequest; auto: page.tab === "logs"; path: page.tab === "logs" ? "/api/logs/" + page.logService + "?start=-300" : "" }
    FrigateRequest {
        id: restart
        onFinished: restart.ok ? App.noticeRaised(qsTr("Frigate is restarting.")) : App.errorRaised(qsTr("Could not restart Frigate."))
    }

    actions: [
        Kirigami.Action {
            icon.name: "view-refresh"; text: qsTr("Refresh")
            // The figures update by themselves; the logs don't.
            displayHint: page.tab === "logs" ? Kirigami.DisplayHint.NoPreference : Kirigami.DisplayHint.AlwaysHide
            onTriggered: { page.health.refresh(); if (page.tab === "logs") logRequest.send(); (recordedDays.item as RecordingDays)?.times.refresh() }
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

    function uptime(s: real): string {
        if (s < 0) return "—"
        const d = Math.floor(s / 86400), h = Math.floor(s % 86400 / 3600), m = Math.floor(s % 3600 / 60)
        return d > 0 ? qsTr("%1 d %2 h").arg(d).arg(h) : qsTr("%1 h %2 min").arg(h).arg(m)
    }
    /// A percentage, or a dash where Frigate has none (-1).
    function percent(v: real): string { return v >= 0 ? qsTr("%1%").arg(Math.round(v)) : "—" }
    /// A temperature, or "" where Frigate has none.
    function celsius(v: real): string { return v >= 0 ? qsTr("%1 °C").arg(Math.round(v)) : "" }

    ColumnLayout {
        spacing: 0

        // ---- What is wrong now ----
        Repeater {
            model: page.tab === "overview" || page.tab === "cameras" ? page.health.problems.length : 0
            Kirigami.InlineMessage {
                id: problem
                required property int index
                readonly property string movedCamera: page.health.problems[index]?.moved ? page.health.problems[index].camera : ""
                Layout.fillWidth: true
                Layout.margins: Kirigami.Units.largeSpacing
                Layout.bottomMargin: 0
                visible: true
                type: Kirigami.MessageType.Warning
                icon.name: page.health.problems[index]?.icon ?? ""
                text: qsTr("%1 since %2. %3").arg(page.health.problems[index]?.title ?? "")
                    .arg(App.dateTime(page.health.problems[index]?.since ?? 0)).arg(page.health.problems[index]?.text ?? "")
                actions: Kirigami.Action {
                    visible: problem.movedCamera !== ""
                    text: qsTr("Keep New View"); icon.name: "dialog-ok-apply"
                    onTriggered: page.health.acceptView(problem.movedCamera)
                }
            }
        }

        // ---- Overview ----
        ColumnLayout {
            visible: page.tab === "overview"
            Layout.fillWidth: true
            spacing: 0

            Kirigami.InlineMessage {
                Layout.fillWidth: true
                Layout.margins: Kirigami.Units.largeSpacing
                Layout.bottomMargin: 0
                visible: page.o.camerasOffline > 0 && page.health.problems.length === 0
                type: Kirigami.MessageType.Warning
                text: qsTr("Offline: %1").arg(page.o.offlineNames)
                actions: Kirigami.Action { text: qsTr("Cameras"); icon.name: "camera-web"; onTriggered: page.tab = "cameras" }
            }

            GridLayout {
                id: cards
                Layout.fillWidth: true
                Layout.margins: Kirigami.Units.largeSpacing
                columns: Math.max(1, Math.floor(width / (Kirigami.Units.gridUnit * 13)))
                columnSpacing: Kirigami.Units.largeSpacing
                rowSpacing: Kirigami.Units.largeSpacing
                uniformCellWidths: true

                LoadCard {
                    Layout.columnSpan: cards.columns
                    health: page.health
                    span: page.chartSpan
                }
                HealthCard {
                    title: page.o.detectorCount > 1 ? qsTr("Detectors") : qsTr("Detector")
                    iconName: "system-search"
                    value: page.o.detectorSpeed >= 0 ? qsTr("%1 ms").arg(page.o.detectorSpeed.toFixed(1)) : "—"
                    detail: page.o.detectorTemperature >= 0
                        ? qsTr("Inference · %1 · %2").arg(page.celsius(page.o.detectorTemperature)).arg(page.chartSpan)
                        : qsTr("Inference · %1").arg(page.chartSpan)
                    health: page.health
                    series: "detector"
                }
                HealthCard {
                    visible: page.o.hasGpu
                    title: qsTr("GPU")
                    iconName: "video-card"
                    value: page.percent(page.o.gpu)
                    detail: page.o.gpuTemperature >= 0
                        ? qsTr("%1 · %2").arg(page.celsius(page.o.gpuTemperature)).arg(page.chartSpan) : page.chartSpan
                    health: page.health
                    series: "gpu"
                    chartMax: 100
                }
                HealthCard {
                    title: qsTr("Storage")
                    iconName: "drive-harddisk"
                    value: page.o.free >= 0 ? qsTr("%1 free").arg(App.bytes(page.o.free)) : "—"
                    id: storageCard
                    detail: storageCard.warning ? qsTr("Below your limit of %1 GB").arg(App.settings.lowStorageGb)
                        : page.o.total >= 0 ? qsTr("Recordings disk of %1").arg(App.bytes(page.o.total)) : ""
                    warning: App.settings.notifyLowStorage && page.o.free >= 0 && page.o.free < App.settings.lowStorageGb * 1024
                    fraction: page.o.total >= 0 ? page.o.usedFraction : -1
                    showClickFeedback: true
                    onClicked: page.tab = "storage"
                }
                HealthCard {
                    title: qsTr("Cameras")
                    iconName: "camera-web"
                    value: qsTr("%1 of %2 online").arg(page.o.camerasOnline).arg(page.o.camerasTotal - page.o.camerasOff)
                    detail: page.o.camerasOffline > 0 ? qsTr("Offline: %1").arg(page.o.offlineNames)
                        : page.o.camerasOff > 0 ? qsTr("%n turned off", "", page.o.camerasOff)
                        : page.o.cameraFps >= 0 ? qsTr("%1 frames a second in all").arg(page.o.cameraFps) : qsTr("All receiving frames")
                    warning: page.o.camerasOffline > 0
                    health: page.health
                    series: "frames"
                    showClickFeedback: true
                    onClicked: page.tab = "cameras"
                }
            }

            EnrichmentCards { health: page.health; span: page.chartSpan }

            FormCard.FormHeader { title: qsTr("Frigate") }
            FormCard.FormCard {
                FormCard.FormTextDelegate { text: qsTr("Version"); description: page.o.version || App.client.version }
                FormCard.FormDelegateSeparator { visible: page.o.updateAvailable }
                FormCard.FormTextDelegate {
                    visible: page.o.updateAvailable
                    icon.name: "update-none"; text: qsTr("Update available"); description: page.o.latestVersion
                }
                FormCard.FormDelegateSeparator {}
                FormCard.FormTextDelegate { text: qsTr("Up for"); description: page.uptime(page.o.uptime) }
                FormCard.FormDelegateSeparator {}
                FormCard.FormTextDelegate { text: qsTr("Server"); description: App.client.serverUrl }
                FormCard.FormDelegateSeparator { visible: page.o.user !== "" }
                FormCard.FormTextDelegate {
                    visible: page.o.user !== ""
                    text: qsTr("Signed in as")
                    description: page.o.role === "" ? page.o.user : qsTr("%1 (%2)").arg(page.o.user)
                        .arg(page.o.role === "admin" ? qsTr("administrator") : page.o.role)
                }
                FormCard.FormDelegateSeparator { visible: page.o.detectionFps >= 0 }
                FormCard.FormTextDelegate {
                    visible: page.o.detectionFps >= 0
                    text: qsTr("Detections"); description: qsTr("%1 a second").arg(page.o.detectionFps)
                }
                FormCard.FormDelegateSeparator {}
                FormCard.FormTextDelegate {
                    text: qsTr("Live updates")
                    description: page.o.updated > 0
                        ? qsTr("%1 · figures from %2").arg(App.client.online ? qsTr("Connected") : qsTr("Disconnected"))
                            .arg(App.time(page.o.updated))
                        : App.client.online ? qsTr("Connected") : qsTr("Disconnected")
                    icon.name: App.client.online ? "network-connect" : "network-disconnect"
                }
            }
            FormCard.FormHeader { title: qsTr("Detectors"); visible: detectorRepeater.count > 0 }
            FormCard.FormCard {
                visible: detectorRepeater.count > 0
                Repeater {
                    id: detectorRepeater
                    model: page.o.detectors.length
                    FormCard.FormTextDelegate {
                        id: detectorRow
                        // By index, so each row updates in place with every reading.
                        required property int index
                        readonly property var modelData: page.o.detectors[index] || ({})
                        icon.name: "cpu"
                        text: modelData.name ?? ""
                        trailing: Sparkline { health: page.health; series: "detector:" + (page.o.detectors[detectorRow.index]?.name ?? "") }
                        description: [qsTr("Inference %1 ms").arg(modelData.speed >= 0 ? modelData.speed.toFixed(1) : "—"),
                                      modelData.temperature >= 0 ? page.celsius(modelData.temperature) : "",
                                      modelData.cpu >= 0 ? qsTr("CPU %1").arg(page.percent(modelData.cpu)) : "",
                                      modelData.mem >= 0 ? qsTr("memory %1").arg(page.percent(modelData.mem)) : ""]
                                     .filter(Boolean).join(" · ")
                    }
                }
            }
            FormCard.FormHeader { title: qsTr("GPUs and NPUs"); visible: gpuRepeater.count > 0 }
            FormCard.FormCard {
                visible: gpuRepeater.count > 0
                Repeater {
                    id: gpuRepeater
                    model: page.o.processors.length
                    FormCard.FormTextDelegate {
                        id: gpuRow
                        // By index, so each row updates in place with every reading.
                        required property int index
                        readonly property var modelData: page.o.processors[index] || ({})
                        icon.name: "video-card"
                        text: modelData.name ?? ""
                        trailing: Sparkline { health: page.health; most: 100; series: "gpu:" + (page.o.processors[gpuRow.index]?.name ?? "") }
                        description: [modelData.usage >= 0 ? (modelData.kind === "npu" ? qsTr("NPU %1") : qsTr("GPU %1")).arg(page.percent(modelData.usage)) : "",
                                      modelData.mem >= 0 ? qsTr("memory %1").arg(page.percent(modelData.mem)) : "",
                                      modelData.enc >= 0 ? qsTr("encoder %1").arg(page.percent(modelData.enc)) : "",
                                      modelData.dec >= 0 ? qsTr("decoder %1").arg(page.percent(modelData.dec)) : "",
                                      page.celsius(modelData.temperature)]
                                     .filter(Boolean).join(" · ") || qsTr("Frigate reports no figures for it")
                    }
                }
            }
        }

        ProcessTable {
            visible: page.tab === "overview" && count > 0
            health: page.health
        }

        // ---- Cameras ----
        ColumnLayout {
            visible: page.tab === "cameras"
            Layout.fillWidth: true
            spacing: 0
            CameraTable { health: page.health }
            Repeater {
                model: page.health.cameras.length
                ColumnLayout {
                    id: cam
                    // By index, so each row updates in place with every reading.
                    required property int index
                    readonly property var modelData: page.health.cameras[index] || ({})
                    readonly property bool online: modelData.state === "online"
                    readonly property bool offline: modelData.state === "offline"
                    Layout.fillWidth: true
                    spacing: 0
                    FormCard.FormHeader { title: cam.modelData.name ?? "" }
                    FormCard.FormCard {
                        FormCard.FormTextDelegate {
                            icon.name: cam.online ? "network-connect" : cam.offline ? "network-disconnect" : "system-suspend"
                            text: cam.online ? qsTr("Online") : cam.offline ? qsTr("Offline") : qsTr("Turned off")
                            textItem.color: cam.offline ? Kirigami.Theme.negativeTextColor : Kirigami.Theme.textColor
                            description: cam.offline
                                ? (cam.modelData.offlineFor >= 60 ? qsTr("No frames from the camera for %1").arg(App.duration(cam.modelData.offlineFor))
                                                                  : qsTr("No frames from the camera"))
                                : cam.online ? (cam.modelData.quality === "" ? ""
                                    : cam.modelData.reconnects >= 0 && cam.modelData.stalls >= 0
                                        ? qsTr("Connection: %1 · in the last hour: reconnects %2, stalls %3").arg(cam.modelData.qualityName)
                                            .arg(cam.modelData.reconnects).arg(cam.modelData.stalls)
                                        : qsTr("Connection: %1").arg(cam.modelData.qualityName))
                                : qsTr("Turned off in Frigate")
                        }
                        FormCard.FormDelegateSeparator {}
                        FormCard.FormTextDelegate {
                            text: qsTr("Frames")
                            description: qsTr("Camera %1 fps · detections %2 fps · skipped %3 fps · processed %4 fps")
                                .arg(cam.modelData.cameraFps).arg(cam.modelData.detectionFps)
                                .arg(cam.modelData.skippedFps).arg(cam.modelData.processFps)
                            textItem.color: cam.modelData.skippedFps > 0 ? Kirigami.Theme.neutralTextColor : Kirigami.Theme.textColor
                        }
                        FormCard.FormDelegateSeparator {}
                        FormCard.FormTextDelegate {
                            text: qsTr("CPU")
                            description: qsTr("Capture %1 · FFmpeg %2 · detection %3")
                                .arg(page.percent(cam.modelData.captureCpu)).arg(page.percent(cam.modelData.ffmpegCpu))
                                .arg(page.percent(cam.modelData.detectCpu))
                        }
                        FormCard.FormDelegateSeparator { visible: cam.modelData.hasAudio ?? false }
                        FormCard.FormTextDelegate {
                            visible: cam.modelData.hasAudio ?? false
                            text: qsTr("Audio level"); description: qsTr("%1 dBFS").arg(cam.modelData.audio)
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
            // Asked for when first looked at.
            Loader {
                id: recordedDays
                Layout.fillWidth: true
                active: page.tab === "storage" || item !== null
                sourceComponent: RecordingDays {}
            }
            FormCard.FormHeader { title: qsTr("Recordings by Camera") }
            FormCard.FormCard {
                FormCard.FormTextDelegate {
                    visible: !page.health.storageKnown
                    text: qsTr("Not available")
                    description: qsTr("Frigate shows recordings by camera to admins only.")
                }
                FormCard.AbstractFormDelegate {
                    visible: page.health.storageKnown
                    background: null
                    contentItem: ColumnLayout {
                        spacing: Kirigami.Units.smallSpacing
                        Controls.Label {
                            text: qsTr("%1 of recordings · %2 per hour").arg(App.bytes(page.storage.usage)).arg(App.bytes(page.storage.bandwidth))
                            font.bold: true
                        }
                        // Each camera's share of the recordings, side by side.
                        Row {
                            id: shares
                            Layout.fillWidth: true
                            Layout.preferredHeight: Kirigami.Units.gridUnit * 0.75
                            Repeater {
                                model: page.storage.rows.length
                                Rectangle {
                                    // By index, so each row updates in place with every reading.
                                    readonly property var modelData: page.storage.rows[index] || ({})
                                    required property int index
                                    width: shares.width * (modelData.share ?? 0)
                                    height: shares.height
                                    color: Qt.hsla((index * 0.17 + 0.55) % 1, 0.55, 0.55, 1)
                                }
                            }
                        }
                        Controls.Label {
                            visible: page.storage.hoursLeft >= 0
                            text: qsTr("The free space holds about %1 more at this rate; Frigate then removes the oldest.")
                                .arg(App.duration(page.storage.hoursLeft * 3600))
                            wrapMode: Text.Wrap
                            Layout.fillWidth: true
                            opacity: 0.7; font: Kirigami.Theme.smallFont
                        }
                    }
                }
                Repeater {
                    model: page.health.storageKnown ? page.storage.rows.length : 0
                    FormCard.AbstractFormDelegate {
                        id: share
                        // By index, so each row updates in place with every reading.
                        readonly property var modelData: page.storage.rows[index] || ({})
                        required property int index
                        background: null
                        contentItem: ColumnLayout {
                            RowLayout {
                                Rectangle {
                                    implicitWidth: Kirigami.Units.gridUnit * 0.6
                                    implicitHeight: implicitWidth
                                    radius: implicitWidth / 2
                                    color: Qt.hsla((share.index * 0.17 + 0.55) % 1, 0.55, 0.55, 1)
                                }
                                Controls.Label { text: share.modelData.name ?? ""; Layout.fillWidth: true }
                                Controls.Label { text: App.bytes(share.modelData.usage) }
                            }
                            Controls.ProgressBar { Layout.fillWidth: true; from: 0; to: 1; value: share.modelData.ofLargest ?? 0 }
                            Controls.Label {
                                text: share.modelData.ofDisk >= 0
                                    ? qsTr("%1% of recordings · %2 per hour · %3% of the disk")
                                        .arg(Math.round(share.modelData.share * 100)).arg(App.bytes(share.modelData.bandwidth))
                                        .arg((share.modelData.ofDisk * 100).toFixed(1))
                                    : qsTr("%1% of recordings · %2 per hour")
                                        .arg(Math.round(share.modelData.share * 100)).arg(App.bytes(share.modelData.bandwidth))
                                opacity: 0.7; font: Kirigami.Theme.smallFont
                            }
                        }
                    }
                }
            }
            FormCard.FormHeader { title: qsTr("Disks") }
            FormCard.FormCard {
                Repeater {
                    model: page.o.disks.length
                    FormCard.AbstractFormDelegate {
                        id: disk
                        // By index, so each row updates in place with every reading.
                        required property int index
                        readonly property var modelData: page.o.disks[index] || ({})
                        background: null
                        contentItem: ColumnLayout {
                            Controls.Label { text: disk.modelData.path ?? ""; font.bold: true }
                            Controls.ProgressBar { Layout.fillWidth: true; from: 0; to: 1; value: disk.modelData.fraction ?? 0 }
                            Controls.Label {
                                text: qsTr("%1 used of %2 · %3 free").arg(App.bytes(disk.modelData.used)).arg(App.bytes(disk.modelData.total)).arg(App.bytes(disk.modelData.free))
                                opacity: 0.7; font: Kirigami.Theme.smallFont
                            }
                        }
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
