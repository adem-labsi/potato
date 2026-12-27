// What every screen shares: the hub's live state, navigation, questions to the user, requests.
pragma Singleton
import QtQuick
import AgentHub

QtObject {
    id: hub

    property Backend backend: Backend {}
    readonly property var icons: JSON.parse(backend.icons())

    // ---- state (parts that rarely change are kept apart, so lists aren't rebuilt on every step)
    property var agents: ({})
    property var order: []
    property var tiles: []
    property var projects: []
    property var connectors: []
    property var shared: ({ apps: [], connectors: [], blender: false })
    property var skills: []
    property var me: ({ username: "", role: "user" })
    property string activeId: ""
    /// background tasks of the project, oldest first, as `<agent>~<id>`; they are in `agents` too
    property var tasks: []
    readonly property var tabs: [...tiles, ...tasks]
    /// the chat the user picked; empty follows the agent that is first in line
    property string tab: ""
    readonly property string current: tabs.includes(tab) ? tab : activeId || tiles[0] || ""
    /// all chats next to each other instead of one over the whole width
    property bool split: false
    /// the panel beside the chat: to-do list, sub-agents, background commands, renders
    property bool activity: true
    signal revealAsked(string agent, string messageId)
    /// slash commands by "project/agent", and Claude's models
    property var commands: ({})
    property var models: []
    property string projectId: ""
    property bool teamMode: false
    property var apps: []
    property bool live: false
    property int filesVersion: 0
    property real now: Date.now()
    property string notice: ""
    property var uploads: ({ count: 0, items: [] })
    property int landed: 0

    readonly property bool admin: me.role === "admin"
    readonly property var active: activeId ? agents[activeId] || null : null
    readonly property var project: projects.find(p => p.id === projectId) || null
    readonly property string projectPath: pathOf(project)
    readonly property var working: [...order, ...tasks].filter(id => agents[id] && agents[id].activity)

    /// per agent: ListModel of messages { mid, meta, rows: [{ t, row }] }
    property var chats: ({})
    signal chatChanged(string agent)
    /// opened steps survive scrolling and updates
    property var openSteps: ({})

    // ---- navigation
    property string stage: "starting" // starting, error, login, ready
    property string stageDetail: ""
    property string page: "projects"
    property var args: ({})
    /// the project on screen: follows the selection, but never throws away unsaved app changes
    property string shown: ""
    property bool dirty: false
    readonly property bool gated: ["chat", "files", "apps", "app"].includes(page)
    readonly property var nav: {
        const out = []
        if (project)
            out.push({ page: "chat", label: "Chat" }, { page: "files", label: "Files" }, { page: "apps", label: "Apps" })
        if (admin)
            out.push({ page: "users", label: "Users" })
        return out
    }
    property string agentDialog: ""

    signal confirmAsked(string text, string yes, bool danger, var then)
    signal promptAsked(string title, string value, var then)
    signal viewerAsked(var images, int index)
    signal raiseAsked()
    /// put this text in the message box
    signal editAsked(string text)

    function pathOf(p) { return p && !p.personal ? "projects/" + p.slug : "" }

    function go(target, a) {
        const leave = () => {
            dirty = false
            args = a || {}
            page = target
            if (gated) {
                shown = projectId
                if (!projectId)
                    page = "projects"
            }
        }
        if (dirty && page === "app")
            confirm((args.name || "The open app") + " has unsaved changes. Leave anyway?", "Leave", leave)
        else
            leave()
    }
    function confirm(text, yes, then, danger) { confirmAsked(text, yes, !!danger, then) }
    function prompt(title, value, then) { promptAsked(title, value, then) }

    function show(id) { tab = id === activeId ? "" : id }
    /// scrolls a chat to one of its messages
    function reveal(id, messageId) {
        show(id)
        revealAsked(id, messageId)
    }
    function toBackground(id) {
        act({ action: "background", id: id }, r => {
            if (r.ok)
                saved(r.agentId === id ? "It goes on in the background; the agent carries on here." : "Moved to the background. You can keep chatting here.")
        })
    }
    function loadCommands() {
        const id = current.split("~")[0], key = projectId + "/" + id
        if (!agents[id] || !projectId || commands[key])
            return
        commands[key] = []
        request("POST", "/api/action", { action: "commands", id: id }, r => {
            const all = Object.assign({}, commands)
            if (r.commands)
                all[key] = r.commands
            else
                delete all[key] // ask again next time
            commands = all
        })
        if (agents[id].kind === "claude" && !models.length)
            request("POST", "/api/action", { action: "models", id: id }, r => models = r.models || [])
    }
    /// ids of the user's own messages, newest first
    function mine(id) {
        const c = chatOf(id), out = []
        for (let i = c.count - 1; i >= 0; i--) {
            const m = JSON.parse(c.get(i).meta)
            if (m.role === "user" && !m.from)
                out.push(c.get(i).mid)
        }
        return out
    }
    function lastOf(id, role) {
        const c = chatOf(id)
        for (let i = c.count - 1; i >= 0; i--)
            if (JSON.parse(c.get(i).meta).role === role)
                return c.get(i)
        return null
    }
    function retry(id) {
        const last = mine(id)[0], c = chatOf(id)
        for (let i = 0; last && i < c.count; i++)
            if (c.get(i).mid === last)
                act({ action: "send", agentId: id, projectId: projectId, queue: true, text: backend.messageText(id, last), files: (JSON.parse(c.get(i).meta).files || []).map(f => ({ root: f.root, path: f.path })) })
    }

    function selectProject(id, then) {
        act({ action: "projectSetActive", id: id }, r => {
            if (r.error)
                return
            // use the state that comes with the reply, so the chat does not load the old project first
            if (r.state)
                setView(r.state)
            if (then)
                then()
        })
    }

    // ---- requests
    property var waiting: ({})
    function request(method, path, body, then) {
        waiting[backend.request(method, path, body ? JSON.stringify(body) : "")] = then || (() => {})
    }
    /// Runs an action; a failure shows as a notice. `then` gets the reply.
    function act(body, then) {
        notice = ""
        request("POST", "/api/action", body, (r, status) => {
            if (r.error || status < 200 || status > 299) {
                r.error = r.error || "Request failed (" + status + ")"
                notice = r.error
            }
            if (then)
                then(r)
        })
    }
    function later(id, then) { waiting[id] = then }

    property Connections events: Connections {
        target: hub.backend
        function onReply(id, status, payload) {
            const f = hub.waiting[id]
            delete hub.waiting[id]
            if (f)
                f(JSON.parse(payload), status)
        }
        function onStage(name, detail) {
            if (name === "ready") {
                hub.apps = JSON.parse(detail) || []
                hub.live = true
                if (hub.stage !== "ready") {
                    hub.page = hub.projectId ? "chat" : "projects"
                    hub.args = {}
                    hub.dirty = false
                }
                hub.shown = hub.projectId
            } else {
                hub.stageDetail = detail
                hub.agentDialog = ""
                if (name === "login")
                    hub.chats = {}
            }
            hub.stage = name
        }
        function onView(payload) { hub.setView(JSON.parse(payload)) }
        function onChat(agent, ops) { hub.applyChat(agent, JSON.parse(ops)) }
        function onFiles() { hub.filesVersion++ }
        function onLive(on) { hub.live = on }
        function onUploads(payload, landed) {
            hub.uploads = JSON.parse(payload)
            if (landed)
                hub.landed++
        }
        function onRaise() { hub.raiseAsked() }
    }

    function keep(name, value) {
        if (JSON.stringify(hub[name]) !== JSON.stringify(value))
            hub[name] = value
    }
    function setView(s) {
        if (projectId === (s.activeProjectId || ""))
            for (const id of tasks)
                if (agents[id] && agents[id].busy && s.agents[id] && !s.agents[id].busy)
                    saved((s.agents[id].failed ? "Background task failed: " : "Background task finished: ") + s.agents[id].task)
        agents = s.agents
        keep("tasks", Object.keys(s.agents).filter(id => s.agents[id].task))
        keep("order", s.order.filter(id => s.agents[id]))
        keep("tiles", order.filter(id => s.agents[id].enabled))
        keep("projects", s.projects)
        keep("connectors", s.connectors)
        keep("shared", s.shared)
        keep("skills", s.skills)
        keep("me", s.me)
        activeId = s.activeId || ""
        teamMode = s.teamMode
        projectId = s.activeProjectId || ""
        if (gated && !dirty) {
            // the open app showed a file of the previous project
            if (shown !== projectId && page === "app")
                page = "apps"
            shown = projectId
            if (!projectId)
                page = "projects"
        }
    }

    property Component listModel: Component { ListModel {} }
    function chatOf(id) {
        if (!chats[id])
            chats[id] = listModel.createObject(hub)
        return chats[id]
    }
    function rowsOf(m) { return m.rows.map(r => ({ t: JSON.parse(r).t, row: r })) }
    function applyChat(agent, ops) {
        const model = chatOf(agent)
        for (const op of ops) {
            if (op.op === "reset") {
                model.clear()
                for (const m of op.all)
                    model.append({ mid: m.id, meta: m.meta, rows: rowsOf(m) })
            } else if (op.op === "add") {
                model.append({ mid: op.m.id, meta: op.m.meta, rows: rowsOf(op.m) })
            } else if (op.op === "drop") {
                model.remove(0, op.n)
            } else if (op.op === "set" && op.i < model.count) {
                const item = model.get(op.i)
                if (item.meta !== op.m.meta)
                    model.setProperty(op.i, "meta", op.m.meta)
                // only rows that changed are touched: the rest keep their selection and open steps
                const rows = rowsOf(op.m), have = item.rows
                while (have.count > rows.length)
                    have.remove(have.count - 1)
                rows.forEach((r, i) => {
                    if (i >= have.count)
                        have.append(r)
                    else if (have.get(i).row !== r.row)
                        have.set(i, r)
                })
            }
        }
        chatChanged(agent)
    }

    property Timer clock: Timer {
        interval: 1000
        repeat: true
        running: Object.keys(hub.agents).some(id => hub.agents[id] && (hub.agents[id].busy || hub.agents[id].activity || hub.agents[id].limitedUntil))
        triggeredOnStart: true
        onTriggered: hub.now = Date.now()
    }
    property Timer noticeTimer: Timer {
        interval: 6000
        running: hub.notice !== ""
        onTriggered: hub.notice = ""
    }
    onNoticeChanged: if (notice) noticeTimer.restart()

    // ---- agents
    function status(a) {
        if (!a || !a.connected)
            return { label: "Not connected", tone: "off" }
        if (a.limitedUntil && a.limitedUntil > now)
            return { label: "Limited until " + time(a.limitedUntil), tone: "limit" }
        if (a.busy)
            return { label: "Working…", tone: "busy" }
        return a.enabled ? { label: "Ready", tone: "ok" } : { label: "Disabled", tone: "idle" }
    }
    function ordinal(i) { return ["Master", "2nd", "3rd"][i] || (i + 1) + "th" }
    function appName(id) { const a = apps.find(x => x.id === id); return a ? a.name : id }

    // ---- files
    function enc(s) { return encodeURIComponent(s) }
    /// The local files a drag carries. File managers give a URL list, but some sources only give it as
    /// text/uri-list data or as plain text (one file:// URL per line), depending on the desktop.
    function droppedUrls(d) {
        let urls = Array.from(d.urls || []).map(String)
        if (!urls.length) {
            let text = ""
            try { text = d.getDataAsString ? d.getDataAsString("text/uri-list") : "" } catch (e) {}
            if (!text && d.hasText)
                text = d.text || ""
            urls = text.split(/\r?\n/).map(l => l.trim()).filter(l => l && !l.startsWith("#"))
        }
        return urls.filter(u => u.startsWith("file:"))
    }
    function carriesFiles(d) { return !!d.hasUrls || droppedUrls(d).length > 0 }
    function rawPath(root, path) { return "/api/files/raw?root=" + root + "&path=" + enc(path) }
    function media(path) { return backend.media + path }
    function ext(name) { return name.includes(".") ? name.split(".").pop().toLowerCase() : "" }
    function kindOf(name) {
        const e = ext(name)
        return ["png", "jpg", "jpeg", "gif", "webp", "svg", "bmp", "avif"].includes(e) ? "image"
             : ["mp4", "webm", "mov", "m4v"].includes(e) ? "video"
             : ["mp3", "wav", "m4a", "ogg", "aac"].includes(e) ? "audio" : "file"
    }
    /// installed web apps that open this file, the usual one for its type first
    function openers(name) {
        const e = ext(name)
        const can = apps.filter(a => a.web && a.webInstalled && a.opens.includes(e))
        const usual = a => (a.primary || []).includes(e) ? 0 : 1
        return can.sort((a, b) => usual(a) - usual(b))
    }
    function iconOf(app) { return app && app.icon ? media(app.icon) : "" }
    function openInApp(app, root, path) { go("app", { id: app.id, name: app.name, root: root, file: path }) }
    function openWeb(url) { if (/^(https?|mailto):/i.test(url)) Qt.openUrlExternally(url) }

    /// Opens a hub file with the computer's own program for it.
    function openFile(root, path) {
        const name = path.split("/").pop()
        if (kindOf(name) === "image")
            return viewerAsked([{ root: root, path: path, name: name }], 0)
        // things that run when opened are only saved
        if (/^(desktop|sh|run|appimage|exe|msi|bat|cmd|jar|py|pl|rb|js|vbs|ps1)$/.test(ext(name)))
            return download(root, path)
        later(backend.fetch(rawPath(root, path), name, true), r => {
            if (r.error)
                notice = r.error
            else if (!Qt.openUrlExternally(r.url))
                notice = "No program on this computer opens " + name
        })
    }
    signal saved(string text)
    function download(root, path) {
        const name = path.split("/").pop()
        later(backend.fetch(rawPath(root, path) + "&download", name, false), r => r.error ? notice = r.error : saved("Saved to " + r.path))
    }
    /// Saves a folder with everything in it as a folder in Downloads.
    function downloadFolder(root, path) {
        saved("Downloading " + path.split("/").pop() + "…")
        later(backend.fetchFolder(root, path), r => {
            if (r.error)
                return notice = r.error
            const n = r.files + (r.files === 1 ? " file" : " files")
            if (r.missed.length)
                notice = "Saved " + n + " to " + r.path + ", but " + r.missed.length + " could not be copied: " + r.missed.slice(0, 8).join(", ") + (r.missed.length > 8 ? "…" : "")
            else
                saved("Saved " + n + " to " + r.path)
        })
    }
    /// A short path an agent wrote (`look/photo.png`): the project's file whose path ends with it, newest first
    function findInProject(rel, then) {
        const base = projectPath ? projectPath + "/" : ""
        request("GET", "/api/files?search=" + enc(rel.includes("/") ? rel : rel.split("/").pop()), null, r => {
            const files = (r && r.files) || []
            const hit = files.find(f => f.path === base + rel) || files.find(f => f.path.endsWith("/" + rel))
            if (hit)
                then(hit.path)
            else
                notice = r && r.error ? r.error : "Couldn't find " + rel + " in this project"
        })
    }
    /// Link in a message: the web, or a hub file as hub:<root>:<encoded path> (root `rel`: found in the project)
    function openLink(href) {
        const m = /^hub:(me|shared|rel):(.*)$/.exec(href)
        if (m && m[1] === "rel")
            findInProject(decodeURIComponent(m[2]), path => openFile("me", path))
        else if (m)
            openFile(m[1], decodeURIComponent(m[2]))
        else
            openWeb(href)
    }
    /// Signed-in page of the hub in the system browser
    function openHubPage(path) {
        request("POST", "/api/ticket", {}, r => {
            if (r.ticket)
                Qt.openUrlExternally(backend.server + "/api/enter?ticket=" + r.ticket + "&next=" + enc(path))
            else
                notice = r.error || "Could not open the browser"
        })
    }

    // ---- text
    function size(n) {
        if (n < 1024)
            return n + " B"
        const u = ["KB", "MB", "GB"]
        let i = -1
        do {
            n /= 1024
            i++
        } while (n >= 1024 && i < u.length - 1)
        return n.toFixed(n < 10 ? 1 : 0) + " " + u[i]
    }
    function elapsed(ms) {
        const s = Math.max(0, Math.round(ms / 1000))
        return s < 60 ? s + "s" : Math.floor(s / 60) + "m " + String(s % 60).padStart(2, "0") + "s"
    }
    function time(t) { return Qt.formatTime(new Date(t), "HH:mm") }
    function when(t) { return Qt.formatDateTime(new Date(t), "MMM d, HH:mm") }
    function plural(n, word) { return n + " " + word + (n === 1 ? "" : "s") }
}
