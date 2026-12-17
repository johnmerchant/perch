pragma Singleton

import QtQuick
import QtCore
import dev.johnmerchant.perch

// Everything shared between pages: the connection, settings, Frigate's
// config, live camera state from the event socket, and request helpers.
QtObject {
    id: app

    readonly property Settings settings: Settings {
        property string serverUrl: ""
        property string username: ""
        // Live view
        property bool gridVideo: false
        property int snapshotInterval: 5
        property string streamQuality: "main" // or "sub"
        property bool muted: true
        // Notifications
        property bool notifyAlerts: true
        property bool notifyDetections: false
        property bool notifyConnection: true
        property string mutedCameras: "" // comma-separated
        // Tray and window
        property bool showTray: true
        property bool closeToTray: true
        property bool startHidden: false
        property bool showMenubar: true
    }

    readonly property FrigateClient client: FrigateClient {
        serverUrl: app.settings.serverUrl
        username: app.settings.username
        onConnectedChanged: {
            if (connected) {
                app.settings.serverUrl = serverUrl
                app.settings.username = username
                app.refreshSummary()
            }
        }
        onReplied: (id, status, body) => app._replied(id, status, body)
        onStreamed: (id, line) => app._streamed(id, line)
        onDownloaded: (id, ok, result) => app._downloaded(id, ok, result)
        onEventReceived: (topic, payload) => app._event(topic, payload)
        onActivationRequested: token => app.activationRequested(token)
    }

    signal activationRequested(string token)
    /// A review segment started or became an alert: {type, before, after}.
    signal reviewUpdate(var update)
    signal statsUpdated(var stats)
    /// A VLM watch saw what it was asked to look for: {camera, condition,
    /// message, reasoning, job_id}.
    signal watchTriggered(var event)
    /// A tracked object's generative AI description changed: {id, description}.
    signal descriptionUpdated(var update)

    readonly property bool connected: client.connected

    // ---- Generative AI ------------------------------------------------------
    // What Frigate's GenAI providers are configured for: the roles are
    // "chat" (Ask, and the VLM watch it can start), "descriptions" (object
    // descriptions and review summaries) and "embeddings".

    function _genaiRoles() {
        const roles = {}
        const g = config && config.genai
        if (!g)
            return roles
        // One provider (older configs) or a map of named providers.
        const providers = g.provider ? [g] : Object.values(g)
        for (const p of providers) {
            if (!p || !p.provider)
                continue
            for (const r of (p.roles || ["descriptions", "chat", "embeddings"]))
                roles[r] = true
        }
        return roles
    }
    readonly property var genaiRoles: _genaiRoles()
    readonly property bool chatAvailable: !!genaiRoles.chat
    readonly property bool descriptionsAvailable: !!genaiRoles.descriptions

    /// KDE's Purpose framework (the Share menu) is installed: Perch runs
    /// without it, minus sharing.
    readonly property bool shareAvailable: {
        try {
            Qt.createQmlObject("import org.kde.purpose; import QtQml; QtObject {}", app).destroy()
            return true
        } catch (e) {
            return false
        }
    }
    /// The Ask conversation, as Frigate returns it (system prompt and tool
    /// calls included), and the tracked object to ask about next.
    property var chat: []
    property string chatAttachment: ""
    readonly property var config: client.configJson !== "" ? JSON.parse(client.configJson) : null

    /// Camera names in the order Frigate's UI shows them. Like Frigate's UI,
    /// leave out cameras disabled in its config (`enabled: false`, which
    /// /api/config reports as `enabled_in_config: false`). A camera turned
    /// off at runtime keeps `enabled_in_config` and stays, shown as off.
    readonly property var cameras: {
        if (!config)
            return []
        const names = Object.keys(config.cameras)
        const order = n => (config.cameras[n].ui && config.cameras[n].ui.order) || 0
        return names.filter(n => config.cameras[n].enabled_in_config !== false)
                    .filter(n => !config.cameras[n].ui || config.cameras[n].ui.dashboard !== false)
                    .sort((a, b) => order(a) - order(b) || a.localeCompare(b))
    }

    /// Labels any camera tracks.
    readonly property var labels: {
        if (!config)
            return []
        const set = {}
        for (const t of (config.objects && config.objects.track) || [])
            set[t] = true
        for (const c of Object.values(config.cameras))
            for (const t of (c.objects && c.objects.track) || [])
                set[t] = true
        return Object.keys(set).sort()
    }

    /// Zone names on `camera`, or on any camera when it is "".
    function zonesFor(camera) {
        if (!config)
            return []
        const set = {}
        for (const name of camera ? [camera] : Object.keys(config.cameras))
            for (const z of Object.keys((config.cameras[name] && config.cameras[name].zones) || {}))
                set[z] = true
        return Object.keys(set).sort()
    }

    readonly property bool semanticSearch: !!(config && config.semantic_search && config.semantic_search.enabled)

    /// Per camera: {config: {detect, record, ...}, motion, objects: [...]}.
    property var cameraState: ({})
    /// Unreviewed alerts and detections in the last 24 hours.
    property int unreviewedAlerts: 0
    property int unreviewedDetections: 0
    /// Recent review segments seen on the event socket, newest first.
    property var recentReviews: []
    property var stats: null

    // ---- Requests ----------------------------------------------------------

    property var _pending: ({})

    /// fn(ok, data, status): data is parsed JSON when possible.
    function send(method, path, body, fn) {
        const id = client.request(method, path, body === undefined || body === null ? "" : JSON.stringify(body))
        if (fn)
            _pending[id] = fn
        return id
    }
    function get(path, fn) { return send("GET", path, null, fn) }

    /// A request whose answer is newline-delimited JSON: onLine(obj) for
    /// each line as it arrives, then done(ok, data, status), where data is
    /// the parsed error body when the request was refused. Returns an id
    /// for cancel().
    function stream(method, path, body, onLine, done) {
        const id = client.streamRequest(method, path, body === undefined || body === null ? "" : JSON.stringify(body))
        _pending["s" + id] = onLine
        _pending[id] = (ok, data, status) => { delete _pending["s" + id]; if (done) done(ok, data, status) }
        return id
    }
    function cancel(id) { client.cancelRequest(id) }
    function _streamed(id, line) {
        const fn = _pending["s" + id]
        if (!fn)
            return
        let data
        try { data = JSON.parse(line) } catch (e) { return }
        fn(data)
    }

    function _replied(id, status, body) {
        const fn = _pending[id]
        if (!fn)
            return
        delete _pending[id]
        let data = body
        try { data = body !== "" ? JSON.parse(body) : null } catch (e) {}
        fn(status >= 200 && status < 300, data, status)
    }

    /// fn(ok, fileUrlOrError); an empty dest saves to the cache.
    function download(path, dest, fn) {
        const id = client.download(path, dest || "")
        if (fn)
            _pending["d" + id] = fn
    }
    function _downloaded(id, ok, result) {
        const fn = _pending["d" + id]
        if (fn) {
            delete _pending["d" + id]
            fn(ok, result)
        }
    }

    /// Query string from an object, skipping empty values.
    function query(params) {
        const parts = []
        for (const k in params) {
            const v = params[k]
            if (v !== undefined && v !== null && v !== "" && v !== "all")
                parts.push(encodeURIComponent(k) + "=" + encodeURIComponent(v))
        }
        return parts.length ? "?" + parts.join("&") : ""
    }

    // ---- URLs ----------------------------------------------------------------

    /// A file path from the API (thumb_path, video_path: /media/frigate/...
    /// or /var/lib/frigate/...) as a URL path on the server.
    function filePath(diskPath) {
        if (!diskPath)
            return ""
        for (const dir of ["/clips/", "/exports/", "/recordings/"]) {
            const i = diskPath.indexOf(dir)
            if (i >= 0)
                return diskPath.substring(i)
        }
        return diskPath
    }
    // Images load through the local proxy, which adds the login token.
    function image(path) { return path ? client.mediaUrl(path) : "" }
    function media(path) { return client.mediaUrl(path) }

    /// The go2rtc stream to watch for a camera, by the quality setting.
    function liveStream(camera) {
        const c = config && config.cameras[camera]
        const streams = c && c.live && c.live.streams ? Object.values(c.live.streams) : []
        if (streams.length === 0)
            return camera
        return settings.streamQuality === "sub" ? streams[streams.length - 1] : streams[0]
    }
    function liveUrl(camera) { return client.liveUrl(liveStream(camera)) }

    /// Sources for recorded video between two times, best first: HLS from
    /// the VOD module, then an MP4 Frigate cuts on demand.
    function recordingSources(camera, start, end) {
        const s = Math.floor(start), e = Math.ceil(end)
        return [
            media("/vod/" + camera + "/start/" + s + "/end/" + e + "/index.m3u8"),
            media("/api/" + camera + "/start/" + s + "/end/" + e + "/clip.mp4")
        ]
    }

    function hasPtz(camera) {
        const c = config && config.cameras[camera]
        return !!(c && c.onvif && c.onvif.host)
    }

    // ---- Camera state -------------------------------------------------------

    function cameraFeature(camera, feature) {
        const s = cameraState[camera]
        return !!(s && s.config && s.config[feature])
    }

    /// Turn a camera feature on or off (detect, recordings, snapshots, ...).
    function setFeature(camera, feature, on, fn) {
        // camera_activity calls recordings "record"
        const key = feature === "recordings" ? "record" : feature
        _patchState(camera, s => { s.config = Object.assign({}, s.config); s.config[key] = on })
        send("PUT", "/api/camera/" + camera + "/set/" + feature, { value: on ? "ON" : "OFF" }, (ok, data) => {
            if (!ok) {
                _patchState(camera, s => { s.config = Object.assign({}, s.config); s.config[key] = !on })
                showError(qsTr("Could not change %1: %2").arg(feature).arg(data && data.message ? data.message : data))
            }
            if (fn)
                fn(ok)
        })
    }

    function _patchState(camera, change) {
        const next = Object.assign({}, cameraState)
        const s = Object.assign({ config: {}, motion: false, objects: [] }, next[camera] || {})
        change(s)
        next[camera] = s
        cameraState = next
    }

    signal errorRaised(string message)
    signal noticeRaised(string message)
    function showError(message) { errorRaised(message) }
    function notice(message) { noticeRaised(message) }

    readonly property var _stateTopics: ({
        "detect/state": "detect", "recordings/state": "record", "snapshots/state": "snapshots",
        "audio/state": "audio", "enabled/state": "enabled", "motion/state": "motion_detection",
        "notifications/state": "notifications", "review_alerts/state": "alerts",
        "review_detections/state": "detections", "ptz_autotracker/state": "autotracking"
    })

    function _event(topic, payload) {
        if (topic === "camera_activity") {
            try { cameraState = JSON.parse(payload) } catch (e) {}
            return
        }
        if (topic === "reviews") {
            let u
            try { u = JSON.parse(payload) } catch (e) { return }
            _trackReview(u)
            reviewUpdate(u)
            return
        }
        if (topic === "camera_monitoring") {
            try { watchTriggered(JSON.parse(payload)) } catch (e) {}
            return
        }
        if (topic === "tracked_object_update") {
            let u
            try { u = JSON.parse(payload) } catch (e) { return }
            if (u.type === "description" && u.id)
                descriptionUpdated(u)
            return
        }
        if (topic === "stats") {
            try { stats = JSON.parse(payload); statsUpdated(stats) } catch (e) {}
            return
        }
        const slash = topic.indexOf("/")
        if (slash < 0)
            return
        const camera = topic.substring(0, slash)
        const rest = topic.substring(slash + 1)
        if (!config || !config.cameras[camera])
            return
        if (rest === "motion") {
            _patchState(camera, s => s.motion = payload === "ON")
        } else if (_stateTopics[rest] !== undefined) {
            const key = _stateTopics[rest]
            _patchState(camera, s => { s.config = Object.assign({}, s.config); s.config[key] = payload === "ON" })
        } else if (rest === "all") {
            _patchState(camera, s => s.objectCount = parseInt(payload) || 0)
        }
    }

    function _trackReview(u) {
        const item = u.after
        const list = recentReviews.filter(r => r.id !== item.id)
        list.unshift(item)
        recentReviews = list.slice(0, 30)
        if (u.type === "new" || u.type === "end")
            summaryTimer.restart()
    }

    property Timer summaryTimer: Timer { interval: 1500; onTriggered: app.refreshSummary() }

    function refreshSummary() {
        get("/api/review/summary", (ok, data) => {
            if (!ok || !data || !data.last24Hours)
                return
            const d = data.last24Hours
            unreviewedAlerts = Math.max(0, (d.total_alert || 0) - (d.reviewed_alert || 0))
            unreviewedDetections = Math.max(0, (d.total_detection || 0) - (d.reviewed_detection || 0))
        })
    }

    function markReviewed(ids, fn) {
        if (ids.length === 0)
            return
        send("POST", "/api/reviews/viewed", { ids: ids, reviewed: true }, ok => {
            refreshSummary()
            if (fn)
                fn(ok)
        })
    }

    function isCameraMuted(camera) {
        return settings.mutedCameras.split(",").indexOf(camera) >= 0
    }
    function setCameraMuted(camera, muted) {
        const list = settings.mutedCameras.split(",").filter(c => c !== "" && c !== camera)
        if (muted)
            list.push(camera)
        settings.mutedCameras = list.join(",")
    }

    // ---- Formatting ---------------------------------------------------------

    function cameraName(camera) {
        const c = config && config.cameras[camera]
        if (c && c.friendly_name)
            return c.friendly_name
        return camera.replace(/[_-]/g, " ").replace(/\b\w/g, m => m.toUpperCase())
    }
    function labelName(label) {
        return label ? label.replace(/[_-]/g, " ").replace(/^\w/, m => m.toUpperCase()) : ""
    }
    function labelsText(item) {
        const objs = (item.data && item.data.objects) || []
        const audio = (item.data && item.data.audio) || []
        const all = objs.concat(audio).map(l => labelName(l.replace("-verified", "")))
        return Array.from(new Set(all)).join(", ") || qsTr("Motion")
    }
    function time(ts) {
        return Qt.formatTime(new Date(ts * 1000), Qt.locale().timeFormat(Locale.ShortFormat))
    }
    function dateTime(ts) {
        return new Date(ts * 1000).toLocaleString(Qt.locale(), Locale.ShortFormat)
    }
    function day(ts) {
        const d = new Date(ts * 1000)
        const today = new Date(); today.setHours(0, 0, 0, 0)
        const that = new Date(d); that.setHours(0, 0, 0, 0)
        const diff = Math.round((today - that) / 86400000)
        if (diff === 0) return qsTr("Today")
        if (diff === 1) return qsTr("Yesterday")
        return d.toLocaleDateString(Qt.locale(), Locale.LongFormat)
    }
    function duration(seconds) {
        if (seconds === null || seconds === undefined || seconds < 0)
            return qsTr("ongoing")
        const s = Math.round(seconds)
        if (s < 60) return qsTr("%1 s").arg(s)
        if (s < 3600) return qsTr("%1 min %2 s").arg(Math.floor(s / 60)).arg(s % 60)
        return qsTr("%1 h %2 min").arg(Math.floor(s / 3600)).arg(Math.floor(s % 3600 / 60))
    }
    function ago(ts) {
        const s = Date.now() / 1000 - ts
        if (s < 60) return qsTr("just now")
        if (s < 3600) return qsTr("%1 min ago").arg(Math.floor(s / 60))
        if (s < 86400) return qsTr("%1 h ago").arg(Math.floor(s / 3600))
        return dateTime(ts)
    }
    function bytes(mb) {
        if (mb >= 1024 * 1024) return qsTr("%1 TB").arg((mb / 1024 / 1024).toFixed(1))
        if (mb >= 1024) return qsTr("%1 GB").arg((mb / 1024).toFixed(1))
        return qsTr("%1 MB").arg(Math.round(mb))
    }
    function labelIcon(label) {
        const icons = {
            person: "im-user", car: "car", bicycle: "bicycle", motorcycle: "motorbike",
            dog: "animal-dog", cat: "animal-cat", bird: "bird", package: "package"
        }
        return icons[label] || "tag"
    }
}
