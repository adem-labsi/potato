import QtQuick
import QtQuick.Controls.Basic
import QtQuick.Dialogs
import QtQuick.Layouts
import AgentHub

// The message box: waiting messages, attachments, "/" and "@" menus, model, effort and plan mode.
Rectangle {
    id: root
    readonly property var target: Hub.agents[Hub.current] || null
    readonly property string targetName: target ? target.name : ""
    readonly property string baseId: Hub.current.split("~")[0]
    readonly property bool busy: !!target && target.busy
    readonly property bool ready: !!target && target.enabled && target.connected && !(target.limitedUntil && target.limitedUntil > Hub.now)
    readonly property bool claude: !!target && target.kind === "claude"
    readonly property bool task: !!target && !!target.task
    readonly property string mode: target && target.options ? target.options.mode : ""
    readonly property string model: target && target.options ? target.options.model : ""
    readonly property string effort: target && target.options ? target.options.effort : ""
    readonly property bool plan: mode === "plan"
    readonly property var queue: target ? target.queue || [] : []
    readonly property bool filled: box.text.trim() !== "" || attached.length > 0
    readonly property var helpers: Hub.order.map(id => Hub.agents[id]).filter(a => a && a.id !== Hub.current && a.enabled && a.connected && !(a.limitedUntil && a.limitedUntil > Hub.now))
    property alias refPicker: refs
    property var attached: []
    property int uploading: 0
    property bool sending: false
    /// height of the page, which limits the box and its menus
    property real room: 600
    readonly property string draftKey: "draft:" + Hub.projectId
    signal pastChats()

    implicitHeight: form.implicitHeight + 16
    color: Theme.bg

    // ---- actions
    function focusBox() { box.forceActiveFocus() }
    function slash() {
        focusBox()
        if (!box.text)
            write("/")
    }
    function write(text) {
        box.text = text
        box.cursorPosition = box.length
        focusBox()
    }
    function attach(urls) {
        const dir = (Hub.projectPath ? Hub.projectPath + "/.agent-hub/" : "") + "uploads"
        const day = new Date().toISOString().slice(0, 10)
        for (const u of urls) {
            const url = String(u)
            const name = decodeURIComponent(url.split("/").pop()).replace(/[\/\\]/g, "_") || "file"
            const path = dir + "/" + day + "/" + Date.now().toString(36) + Math.floor(Math.random() * 1296).toString(36) + "-" + name
            uploading++
            Hub.later(Hub.backend.attach(url, path, Hub.projectId), r => {
                uploading--
                if (r.error || !r.ok)
                    Hub.notice = "Upload of " + name + " failed: " + (r.error || "the hub refused it")
                else
                    attached = [...attached, { root: "me", path: path, name: name, size: r.size || 0 }]
            })
        }
    }
    function addRefs(files) {
        const have = attached.map(f => f.root + ":" + f.path)
        attached = [...attached, ...files.filter(f => !have.includes(f.root + ":" + f.path))]
        focusBox()
    }
    /// how: "" (waits its turn when the agent is busy), "force" (interrupts it) or "background"
    function send(how) {
        const text = box.text.trim()
        if (sending || uploading)
            return
        if (!filled) {
            // Send now with an empty box still sends what is waiting
            if (how === "force" && queue.length)
                Hub.act({ action: "queueSend", id: Hub.current, item: queue[0].id })
            return
        }
        const m = /^\/([\w-]+)(?:\s+([\s\S]*))?$/.exec(text)
        const own = m && commands.find(c => c.name === m[1] || (c.also || []).includes(m[1]))
        if (own) {
            box.text = ""
            own.run((m[2] || "").trim())
        } else if (ready) {
            post(text, how)
        }
    }
    function post(text, how) {
        const body = { action: "send", text: text, files: attached.map(f => ({ root: f.root, path: f.path })), projectId: Hub.projectId, agentId: Hub.current, queue: true }
        if (how)
            body[how] = true
        sending = true
        Hub.act(body, r => {
            sending = false
            if (r.ok) {
                box.text = ""
                attached = []
                if (how === "background")
                    Hub.saved("Running in the background, in its own tab")
            } else if (!box.text) {
                write(text)
            }
            focusBox()
        })
    }
    function stop() {
        if (busy)
            Hub.act({ action: "stop", id: Hub.current })
    }
    function toBackground() {
        if (filled)
            send("background")
        else if (busy && !task)
            Hub.toBackground(Hub.current)
    }
    function setOption(name, value) {
        const b = { action: "chatOptions", id: Hub.current }
        b[name] = value
        Hub.act(b)
    }
    function editWaiting(q) {
        Hub.act({ action: "queueRemove", id: Hub.current, item: q.id }, r => {
            if (!r.ok)
                return
            attached = r.files || []
            write(r.text)
        })
    }

    // ---- commands of the app itself; the agent's own follow in the menu
    readonly property var modelOptions: {
        const own = target ? Hub.models.find(m => m.value === target.model) : null
        const set = own && own.value ? own.label : ""
        return [{ value: "", label: "Default", short: set || "Default model", hint: set ? set + ", set for this agent" : "Claude Code’s own default" }, ...Hub.models.filter(m => m.value)]
    }
    readonly property var effortOptions: [
        { value: "", label: "Auto", short: "Auto effort", hint: "Claude’s default for the model" },
        { value: "low", label: "Low", short: "Low effort", hint: "Quick, short thinking" },
        { value: "medium", label: "Medium", short: "Medium effort" },
        { value: "high", label: "High", short: "High effort" },
        { value: "xhigh", label: "Extra high", short: "Extra high effort" },
        { value: "max", label: "Max", short: "Max effort", hint: "Slowest, uses the most of your limit" }
    ]
    readonly property var commands: {
        const c = []
        if (busy)
            c.push({ name: "stop", description: "Stop the current run", run: () => stop() })
        c.push({ name: "new", also: ["clear"], description: "Start a new chat; this one stays under past chats", run: () => Hub.act({ action: "reset", id: Hub.current }) },
            { name: "resume", also: ["history"], description: "Open one of your past chats", run: () => pastChats() },
            { name: "background", also: ["bg"], hint: "[task]", description: "Run a task in the background, or move the running one there", run: a => {
                if (a)
                    post(a, "background")
                else if (busy && !task)
                    Hub.toBackground(Hub.current)
                else
                    write("/background ")
            } },
            { name: "plan", description: plan ? "Leave plan mode: the agent may change things again" : "Plan mode: the agent only makes a plan and changes nothing", run: () => setOption("mode", plan ? "" : "plan") })
        if (claude)
            c.push({ name: "model", hint: "<model>", description: "Model for this chat", values: modelOptions, run: a => a ? setOption("model", a === "default" ? "" : a) : write("/model ") },
                { name: "effort", hint: "<level>", description: "How hard Claude thinks in this chat", values: effortOptions, run: a => a ? setOption("effort", a === "auto" ? "" : a) : write("/effort ") })
        c.push({ name: "ref", description: "Pick project files to mention", run: () => refs.open() },
            { name: "attach", description: "Attach files from this computer", run: () => picker.open() },
            { name: "copy", description: "Copy the last reply", run: () => {
                const m = Hub.lastOf(Hub.current, "assistant")
                if (m) {
                    Hub.backend.copyMessage(Hub.current, m.mid)
                    Hub.saved("Copied the last reply")
                }
            } },
            { name: "retry", description: "Send your last message again", run: () => Hub.retry(Hub.current) })
        if (Hub.admin)
            c.push({ name: "team", description: Hub.teamMode ? "Turn team mode off" : "Turn team mode on: agents split the work", run: () => Hub.act({ action: "teamMode", on: !Hub.teamMode }) },
                { name: "settings", description: "Sign-in, model and tools of this agent", run: () => Hub.agentDialog = baseId })
        c.push({ name: "files", description: "Open the project’s files", run: () => Hub.go("files") },
            { name: "apps", description: "Open the ArtCraft apps", run: () => Hub.go("apps") },
            { name: "projects", description: "Switch to another project", run: () => Hub.go("projects") })
        return c
    }
    readonly property var agentCommands: Hub.commands[Hub.projectId + "/" + baseId] || []
    readonly property string commandKey: Hub.projectId + "/" + baseId
    onCommandKeyChanged: Hub.loadCommands()
    onAgentCommandsChanged: refresh()
    Component.onCompleted: Hub.loadCommands()

    // ---- the menu over the box
    property var items: []
    property string kind: "" // "command", "value" or "file"
    property bool dismissed: false
    property int asked: 0
    function refresh() {
        const before = box.text.slice(0, box.cursorPosition)
        const names = () => items.map(i => i.name).join("\n")
        const had = names(), was = kind, at = menuList.currentIndex
        let m
        if (dismissed) {
            kind = ""
        } else if ((m = /^\/(\S*)$/.exec(before))) {
            kind = "command"
            const q = m[1].toLowerCase(), names = commands.map(c => c.name)
            const all = [...commands.map(c => Object.assign({ own: true }, c)), ...agentCommands.filter(c => !names.includes(c.name))]
            const rank = c => c.name.startsWith(q) || (c.also || []).some(a => a.startsWith(q)) ? 0
                : c.name.includes(q) ? 1 : q.length > 2 && (c.description || "").toLowerCase().includes(q) ? 2 : 3
            items = all.map((c, i) => [rank(c), i, c]).filter(x => x[0] < 3).sort((a, b) => a[0] - b[0] || a[1] - b[1]).map(x => x[2])
        } else if ((m = /^\/(\S+)\s+(\S*)$/.exec(before)) && commands.some(c => c.name === m[1] && c.values)) {
            kind = "value"
            const c = commands.find(c => c.name === m[1]), q = m[2].toLowerCase()
            items = c.values.filter(o => (o.label + " " + o.value).toLowerCase().includes(q)).map(o => ({ name: o.label, description: o.hint || "", run: () => c.run(o.value || (c.name === "model" ? "default" : "auto")) }))
        } else if ((m = /(?:^|\s)@([^\s@]*)$/.exec(before))) {
            if (kind !== "file")
                items = []
            kind = "file"
            if (find.text !== m[1] || was !== "file") {
                find.text = m[1]
                find.restart()
            }
            return
        } else {
            kind = ""
        }
        if (!kind)
            items = []
        // a new list starts at the top; the same one keeps its place
        menuList.currentIndex = kind === was && names() === had ? at : 0
    }
    Timer {
        id: find
        property string text
        interval: 120
        onTriggered: {
            const n = ++root.asked
            Hub.request("GET", "/api/files?search=" + Hub.enc(text), null, r => {
                if (n !== root.asked || root.kind !== "file")
                    return
                root.items = (r.files || []).map(f => {
                    const name = f.path.split("/").pop()
                    return { name: name, description: Hub.projectPath ? f.path.slice(Hub.projectPath.length + 1) : f.path, file: { root: "me", path: f.path, name: name, size: f.size, mtime: f.mtime } }
                })
                menuList.currentIndex = 0
            })
        }
    }
    /// `go`: Enter or a click, which also runs what needs nothing more
    function take(i, go) {
        if (!i)
            return
        if (kind === "file") {
            const at = box.cursorPosition, start = box.text.slice(0, at).lastIndexOf("@")
            box.remove(start, at)
            addRefs([i.file])
        } else if (kind === "value") {
            box.text = ""
            i.run()
        } else if (i.own && go && !i.hint) {
            box.text = ""
            i.run("")
        } else if (!i.own && go && (box.text === "/" + i.name || !i.hint && !i.skill)) {
            box.text = "/" + i.name
            send("")
        } else {
            write("/" + i.name + " ")
        }
    }

    FileDialog {
        id: picker
        title: "Attach files"
        fileMode: FileDialog.OpenFiles
        onAccepted: root.attach(selectedFiles)
    }
    RefPicker {
        id: refs
        onPicked: files => root.addRefs(files)
    }
    Shortcut { sequence: "Ctrl+B"; onActivated: root.toBackground() }
    Shortcut { sequence: "Ctrl+X, Ctrl+S"; enabled: root.ready && (root.filled || root.queue.length > 0); onActivated: root.send("force") }
    Shortcut { sequence: "Esc"; enabled: root.busy && !menu.visible; onActivated: root.stop() }

    DropArea {
        id: drop
        anchors.fill: parent
        onEntered: d => {
            if (Hub.carriesFiles(d))
                d.accept(Qt.CopyAction)
            else
                d.accepted = false
        }
        onPositionChanged: d => { if (Hub.carriesFiles(d)) d.accept(Qt.CopyAction) }
        onDropped: d => {
            const urls = Hub.droppedUrls(d)
            if (!urls.length)
                return
            d.accept(Qt.CopyAction)
            root.attach(urls)
        }
    }

    ColumnLayout {
        id: form
        x: 12
        y: 8
        width: parent.width - 24
        spacing: 6

        // ---- waiting messages
        Repeater {
            model: root.queue
            Rectangle {
                id: waiting
                required property var modelData
                required property int index
                Layout.fillWidth: true
                implicitHeight: Theme.px(32)
                radius: 8
                color: Theme.mix(Theme.warn, Theme.surface, 0.08)
                border.color: Theme.fade(Theme.warn, 0.35)
                RowLayout {
                    anchors.fill: parent
                    anchors.leftMargin: 10
                    anchors.rightMargin: 4
                    spacing: 8
                    Icon { name: "clock"; size: Theme.px(13); color: Theme.warn }
                    T { text: !root.busy ? "Paused" : "Waiting"; font.pixelSize: Theme.px(11); font.weight: Font.DemiBold; color: Theme.warn }
                    T {
                        Layout.fillWidth: true
                        elide: Text.ElideRight
                        text: waiting.modelData.text.replace(/\s+/g, " ") + (waiting.modelData.files.length ? "  · " + Hub.plural(waiting.modelData.files.length, "file") : "")
                        font.pixelSize: Theme.sm
                    }
                    Btn {
                        small: true
                        ghost: true
                        iconName: "send"
                        text: root.queue.length > 1 ? "Send all now" : "Send now"
                        tip: (root.busy ? "Interrupt the current run and send " : "Send ") + (root.queue.length > 1 ? "all " + root.queue.length + " waiting messages together" : "this message") + (root.filled ? " (and your draft)" : "")
                        enabled: root.ready
                        onClicked: root.send("force")
                    }
                    Btn { small: true; ghost: true; text: "Edit"; enabled: !root.filled; tip: "Take it back into the message box"; onClicked: root.editWaiting(waiting.modelData) }
                    Btn { small: true; ghost: true; iconOnly: true; iconName: "x"; iconSize: Theme.px(12); text: "Remove from the queue"; onClicked: Hub.act({ action: "queueRemove", id: Hub.current, item: waiting.modelData.id }) }
                }
            }
        }

        // ---- the box
        Rectangle {
            id: card
            Layout.fillWidth: true
            implicitHeight: inner.implicitHeight + 12
            radius: 12
            color: Theme.surface
            border.width: box.activeFocus || drop.containsDrag ? 2 : 1
            border.color: root.plan ? Theme.planTone : box.activeFocus || drop.containsDrag ? Theme.select : Theme.lineStrong

            Popup {
                id: menu
                visible: root.kind !== "" && root.items.length > 0 && box.activeFocus
                y: -height - 8
                width: Math.min(parent.width, 720)
                padding: 4
                focus: false
                closePolicy: Popup.NoAutoClose
                implicitHeight: Math.min(330, Math.max(40, root.room - 180), menuList.contentHeight + 8)
                background: Rectangle { color: Theme.raised; radius: 10; border.color: Theme.dialogLine }
                contentItem: ListView {
                    id: menuList
                    objectName: "menu"
                    clip: true
                    model: root.items
                    boundsBehavior: Flickable.StopAtBounds
                    highlightMoveDuration: 0
                    ScrollBar.vertical: Bar {}
                    delegate: Rectangle {
                        id: entry
                        required property var modelData
                        required property int index
                        readonly property bool on: ListView.isCurrentItem
                        width: ListView.view.width
                        height: Theme.px(30)
                        radius: 6
                        color: on ? Theme.select : "transparent"
                        Accessible.role: Accessible.MenuItem
                        Accessible.name: title.text
                        RowLayout {
                            anchors.fill: parent
                            anchors.leftMargin: 10
                            anchors.rightMargin: 10
                            spacing: 10
                            Icon { visible: root.kind === "file"; name: "file"; size: Theme.px(14); color: Theme.fg2 }
                            T {
                                id: title
                                text: (root.kind === "command" ? "/" : "") + entry.modelData.name
                                font.weight: Font.DemiBold
                                font.pixelSize: Theme.sm
                                Layout.maximumWidth: entry.width * 0.45
                                elide: Text.ElideRight
                            }
                            T {
                                visible: !!entry.modelData.hint && entry.on
                                text: entry.modelData.hint || ""
                                font.family: Theme.mono
                                font.pixelSize: Theme.px(11)
                                color: Theme.fg
                                elide: Text.ElideRight
                                Layout.maximumWidth: entry.width * 0.3
                            }
                            T {
                                Layout.fillWidth: true
                                text: (entry.modelData.description || "").replace(/\s+/g, " ")
                                elide: Text.ElideRight
                                font.pixelSize: Theme.xs
                                color: entry.on ? Theme.fg : Theme.fgMuted
                            }
                            T { visible: !!entry.modelData.skill; text: "skill"; font.pixelSize: Theme.px(11); color: entry.on ? Theme.fg : Theme.agentTone }
                        }
                        MouseArea {
                            anchors.fill: parent
                            hoverEnabled: true
                            cursorShape: Qt.PointingHandCursor
                            onPositionChanged: menuList.currentIndex = entry.index
                            onClicked: root.take(entry.modelData, true)
                        }
                    }
                }
            }

            ColumnLayout {
                id: inner
                x: 8
                y: 6
                width: parent.width - 16
                spacing: 4
                Flow {
                    visible: root.attached.length > 0 || root.uploading > 0
                    Layout.fillWidth: true
                    Layout.topMargin: 2
                    spacing: 4
                    Repeater {
                        model: root.attached
                        Rectangle {
                            id: tag
                            required property var modelData
                            required property int index
                            width: Math.min(280, tagRow.implicitWidth + 10)
                            height: Theme.px(26)
                            radius: 13
                            color: Theme.card
                            border.color: Theme.lineStrong
                            RowLayout {
                                id: tagRow
                                x: 8
                                width: parent.width - 10
                                height: parent.height
                                spacing: 6
                                Icon { name: /(^|\/)uploads\//.test(tag.modelData.path) ? "file" : "folder"; size: Theme.px(13); color: Theme.fg2 }
                                T { text: tag.modelData.name; elide: Text.ElideMiddle; font.pixelSize: Theme.xs; Layout.fillWidth: true; Layout.maximumWidth: 180 }
                                T { text: Hub.size(tag.modelData.size); font.pixelSize: Theme.xs; color: Theme.fgMuted }
                                Btn {
                                    small: true
                                    ghost: true
                                    iconOnly: true
                                    iconName: "x"
                                    iconSize: Theme.px(12)
                                    text: "Remove " + tag.modelData.name
                                    onClicked: root.attached = root.attached.filter((f, i) => i !== tag.index)
                                }
                            }
                        }
                    }
                    Row {
                        visible: root.uploading > 0
                        height: Theme.px(26)
                        spacing: 6
                        Spinner { anchors.verticalCenter: parent.verticalCenter }
                        T { text: "Uploading " + root.uploading + "…"; font.pixelSize: Theme.xs; color: Theme.info; anchors.verticalCenter: parent.verticalCenter }
                    }
                }
                ScrollView {
                    id: boxScroll
                    Layout.fillWidth: true
                    Layout.preferredHeight: Math.max(36, Math.min(root.room * 0.35, box.implicitHeight))
                    ScrollBar.vertical: Bar {
                        parent: boxScroll
                        x: boxScroll.width - width
                        height: boxScroll.height
                    }
                    TextArea {
                        id: box
                        objectName: "composer"
                        wrapMode: TextEdit.Wrap
                        color: Theme.fg
                        font.family: Theme.sans
                        font.pixelSize: Theme.px(14)
                        selectByMouse: true
                        selectionColor: Theme.select
                        selectedTextColor: Theme.accentText
                        leftPadding: 6
                        rightPadding: 12
                        topPadding: 8
                        bottomPadding: 6
                        placeholderTextColor: Theme.fgMuted
                        placeholderText: !root.target ? "Enable and connect an agent to start"
                            : !root.ready ? root.targetName + " is not available right now"
                            : root.busy ? "Write the next message; it waits until " + root.targetName + " is done"
                            : "Message " + root.targetName + "…   / for commands, @ for files"
                        Accessible.name: placeholderText
                        background: null
                        property int recalled: -1
                        Component.onCompleted: {
                            text = Hub.openSteps[root.draftKey] || ""
                            cursorPosition = length
                            forceActiveFocus()
                        }
                        onTextChanged: {
                            // "/ref" inside a message opens the file picker
                            if (/\s\/ref$/.test(text)) {
                                text = text.slice(0, -4)
                                cursorPosition = length
                                refs.open()
                            }
                            Hub.openSteps[root.draftKey] = text
                            root.dismissed = false
                            if (!text)
                                recalled = -1
                            Qt.callLater(root.refresh)
                        }
                        onCursorPositionChanged: Qt.callLater(root.refresh)
                        function recall(d) {
                            const mine = Hub.mine(Hub.current), n = recalled + d
                            if (n >= mine.length || n < -1)
                                return
                            text = n < 0 ? "" : Hub.backend.messageText(Hub.current, mine[n])
                            cursorPosition = length
                            recalled = n
                        }
                        Keys.onPressed: e => {
                            const enter = e.key === Qt.Key_Return || e.key === Qt.Key_Enter
                            const plain = !(e.modifiers & (Qt.ShiftModifier | Qt.ControlModifier))
                            e.accepted = true
                            root.refresh()
                            if (menu.visible && (e.key === Qt.Key_Down || e.key === Qt.Key_Up)) {
                                const n = root.items.length
                                menuList.currentIndex = (menuList.currentIndex + (e.key === Qt.Key_Down ? 1 : n - 1)) % n
                            } else if (menu.visible && (e.key === Qt.Key_Tab || enter && plain)) {
                                root.take(root.items[menuList.currentIndex], enter)
                            } else if (menu.visible && e.key === Qt.Key_Escape) {
                                root.dismissed = true
                                root.refresh()
                            } else if (enter && !(e.modifiers & Qt.ShiftModifier)) {
                                root.send(e.modifiers & Qt.ControlModifier ? "force" : "")
                            } else if (e.key === Qt.Key_Up && (!text || recalled >= 0)) {
                                recall(1)
                            } else if (e.key === Qt.Key_Down && recalled >= 0) {
                                recall(-1)
                            } else {
                                const files = e.matches(StandardKey.Paste) ? Hub.backend.clipboardFiles() : ""
                                if (files)
                                    root.attach(files.split("\n"))
                                else
                                    e.accepted = false
                            }
                        }
                    }
                }
                RowLayout {
                    spacing: 2
                    Btn { small: true; ghost: true; iconOnly: true; iconName: "plus"; iconSize: Theme.px(16); text: "Attach files (or drop / paste them)"; onClicked: picker.open() }
                    Btn { small: true; ghost: true; iconOnly: true; iconName: "folder"; text: "Mention files from this project (or type @)"; onClicked: refs.open() }
                    Btn { small: true; ghost: true; iconOnly: true; iconName: "slash"; text: "Commands and skills (or type /)"; onClicked: root.slash() }
                    Chooser {
                        name: "Mode"
                        value: root.mode
                        options: [{ value: "", label: "Work", hint: "The agent does the task and changes files" }, { value: "plan", label: "Plan", short: "Plan mode", hint: "The agent only makes a plan, changes nothing" }]
                        fg: root.plan ? Theme.planTone : Theme.fg2
                        onPicked: v => root.setOption("mode", v)
                    }
                    Chooser {
                        visible: root.claude
                        name: "Model for this chat"
                        value: root.model
                        options: root.modelOptions
                        onPicked: v => root.setOption("model", v)
                    }
                    Chooser {
                        visible: root.claude && card.width > 560
                        name: "Effort"
                        value: root.effort
                        options: root.effortOptions
                        onPicked: v => root.setOption("effort", v)
                    }
                    Item { Layout.fillWidth: true }
                    T {
                        readonly property var run: root.target ? root.target.run || null : null
                        readonly property int pct: run && run.window ? Math.round(run.context * 100 / run.window) : 0
                        visible: !!run && !!run.window && card.width > 700
                        text: "Context " + (pct < 1 ? "<1" : pct) + "%" + (pct >= 80 ? " · /compact frees space" : "")
                        color: pct >= 80 ? Theme.warn : Theme.fgMuted
                        font.pixelSize: Theme.xs
                        rightPadding: 8
                    }
                    Btn {
                        visible: !!root.target && root.target.kind !== "freebuff" && (root.filled || root.busy && !root.task)
                        small: true
                        ghost: true
                        iconName: "background"
                        iconOnly: card.width < 760
                        text: "Background"
                        tip: root.filled ? "Run this as a background task (Ctrl+B)" : "Let what it waits on run in the background; it carries on here and hears back when that ends (Ctrl+B)"
                        enabled: !root.sending && !root.uploading && root.ready
                        onClicked: root.toBackground()
                    }
                    Btn {
                        visible: root.busy
                        small: true
                        danger: true
                        ghost: true
                        iconName: "stop"
                        iconOnly: card.width < 640
                        text: "Stop"
                        tip: "Stop the current run (Esc)"
                        onClicked: root.stop()
                    }
                    Btn {
                        visible: root.busy && root.filled
                        small: true
                        iconName: "send"
                        text: "Send now"
                        tip: "Interrupt the current run and send this" + (root.queue.length ? " with the waiting messages" : "") + " (Ctrl+Enter)"
                        enabled: !root.sending && !root.uploading && root.ready
                        onClicked: root.send("force")
                    }
                    Btn {
                        Layout.leftMargin: 4
                        visible: !root.busy || root.filled
                        primary: true
                        implicitHeight: Theme.px(30)
                        iconOnly: !root.busy
                        iconName: root.busy ? "clock" : "arrowup"
                        text: root.busy ? "Queue" : "Send message"
                        tip: root.busy ? "Send it when the current run is done (Enter)" : "Send message (Enter)"
                        enabled: (root.ready || box.text.startsWith("/")) && root.filled && !root.sending && !root.uploading
                        onClicked: root.send("")
                    }
                }
            }
        }
        T {
            Layout.fillWidth: true
            horizontalAlignment: Text.AlignHCenter
            elide: Text.ElideRight
            font.pixelSize: Theme.px(11)
            color: root.ready ? Theme.fgMuted : Theme.warn
            text: !root.target ? "No available agent"
                : !root.ready ? root.targetName + ": " + Hub.status(root.target).label
                : root.busy ? "Enter queues · Ctrl+Enter sends now · Ctrl+B background · Esc stops"
                : "To " + root.targetName + (root.task ? " · background task" : Hub.teamMode && root.helpers.length ? " · leads, with " + root.helpers.map(h => h.name).join(", ") : "") + " · Shift+Enter for a new line"
        }
    }
}
