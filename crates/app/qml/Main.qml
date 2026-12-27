import QtQuick
import QtQuick.Controls.Basic
import QtQuick.Layouts
import AgentHub

ApplicationWindow {
    id: win
    width: 1280
    height: 820
    minimumWidth: 720
    minimumHeight: 480
    visible: true
    title: (({ chat: "Chats", files: "Files", apps: "Apps", app: Hub.args.name || "App", users: "Users", account: "Account", projects: "Projects", project: "Project" })[Hub.stage === "ready" ? Hub.page : ""] || "") + (Hub.stage === "ready" ? " · " : "") + "Agent Hub"
    color: Theme.bg
    font.family: Theme.sans
    font.pixelSize: Theme.md
    palette {
        window: Theme.surface
        windowText: Theme.fg
        base: Theme.input
        text: Theme.fg
        button: Theme.card
        buttonText: Theme.fg
        highlight: Theme.select
        highlightedText: Theme.accentText
        toolTipBase: Theme.raised
        toolTipText: Theme.fg
        mid: Theme.lineStrong
        dark: Theme.accent
        light: Theme.muted
        midlight: Theme.muted
    }
    readonly property bool ready: Hub.stage === "ready"

    Component.onCompleted: {
        const t = Hub.backend.testScript()
        if (t)
            tester.source = t
        Hub.backend.start()
    }
    onClosing: e => {
        // Keep the app running in the background when the window is closed.
        e.accepted = false
        win.hide()
    }
    /// Real Quit (tray menu or Ctrl+Q), with the usual warning for unsaved work or uploads.
    function requestQuit() {
        const busy = (Hub.uploads.pending || 0) > 0
        if (Hub.dirty || busy)
            Hub.confirm(Hub.dirty ? "The open app has unsaved changes. Quit anyway?" : "Uploads are still running. Quit and stop them?", "Quit", () => Qt.quit(), true)
        else
            Qt.quit()
    }
    Shortcut { sequence: "Ctrl+Q"; onActivated: win.requestQuit() }
    // text size (Theme.textScale), also under Account → Appearance
    Shortcut { sequences: [StandardKey.ZoomIn, "Ctrl+=", "Ctrl++"]; onActivated: Theme.stepText(1) }
    Shortcut { sequences: [StandardKey.ZoomOut, "Ctrl+-"]; onActivated: Theme.stepText(-1) }
    Shortcut { sequence: "Ctrl+0"; onActivated: Theme.setTextScale(1) }
    Loader { id: tester }

    Shortcut { sequence: "Alt+1"; onActivated: win.page(0) }
    Shortcut { sequence: "Alt+2"; onActivated: win.page(1) }
    Shortcut { sequence: "Alt+3"; onActivated: win.page(2) }
    Shortcut { sequence: "Alt+4"; onActivated: win.page(3) }
    Shortcut {
        sequence: "/"
        // typing a slash in a text field stays a slash
        enabled: win.ready && Hub.page === "chat" && !(win.activeFocusItem && win.activeFocusItem.cursorPosition !== undefined && !win.activeFocusItem.readOnly)
        onActivated: if (pageLoader.item) pageLoader.item.focusBox()
    }
    function page(i) { if (ready && Hub.nav[i]) Hub.go(Hub.nav[i].page) }

    Connections {
        target: Hub
        function onConfirmAsked(text, yes, danger, then) { ask.begin(text, yes, danger, then) }
        function onPromptAsked(title, value, then) { prompt.begin(title, value, then) }
        function onViewerAsked(images, index) { viewer.show(images, index) }
        function onSaved(text) { okToast.show(text) }
        function onRaiseAsked() {
            if (!win.visible)
                win.show()
            if (win.visibility === Window.Minimized)
                win.showNormal()
            win.raise()
            win.requestActivate()
        }
    }

    StartPage {
        anchors.fill: parent
        visible: !win.ready
        enabled: visible
    }

    ColumnLayout {
        visible: win.ready
        anchors.fill: parent
        spacing: 0
        Rectangle {
            Layout.fillWidth: true
            implicitHeight: Theme.px(40)
            color: Theme.surface
            Rectangle { anchors.bottom: parent.bottom; width: parent.width; height: 1; color: Theme.line }
            RowLayout {
                id: left
                anchors.left: parent.left
                anchors.leftMargin: 12
                height: parent.height
                spacing: 16
                AbstractButton {
                    implicitWidth: brand.implicitWidth
                    implicitHeight: Theme.px(28)
                    Accessible.name: "Agent Hub: projects"
                    HoverHandler { cursorShape: Qt.PointingHandCursor }
                    onClicked: Hub.go(Hub.projectId ? "chat" : "projects")
                    contentItem: Row {
                        id: brand
                        spacing: 8
                        Rectangle {
                            width: Theme.px(22)
                            height: Theme.px(22)
                            radius: 5
                            color: Theme.accent
                            anchors.verticalCenter: parent.verticalCenter
                            Icon { name: "bot"; size: Theme.px(14); color: "#ffffff"; anchors.centerIn: parent }
                        }
                        T { text: "Agent Hub"; font.weight: Font.DemiBold; anchors.verticalCenter: parent.verticalCenter }
                    }
                }
                Repeater {
                    model: Hub.nav
                    AbstractButton {
                        id: ws
                        required property var modelData
                        required property int index
                        readonly property bool on: Hub.page === modelData.page || (Hub.page === "app" && modelData.page === "apps")
                        implicitHeight: Theme.px(40)
                        implicitWidth: wsText.implicitWidth + 4
                        Accessible.name: modelData.label
                        HoverHandler { cursorShape: Qt.PointingHandCursor }
                        onClicked: Hub.go(modelData.page)
                        ToolTip.visible: hovered
                        ToolTip.delay: 600
                        ToolTip.text: modelData.label + " (Alt+" + (index + 1) + ")"
                        contentItem: Item {
                            T { id: wsText; anchors.centerIn: parent; text: ws.modelData.label; font.pixelSize: Theme.px(14); color: ws.on || ws.hovered ? Theme.fg : Theme.fg2 }
                            Rectangle { visible: ws.on || ws.visualFocus; y: wsText.y + wsText.height + 3; width: parent.width; height: 1.5; color: ws.visualFocus ? Theme.ring : Theme.fg }
                        }
                    }
                }
            }
            Row {
                visible: !!Hub.project
                spacing: 6
                // centred, but never over the menu or the status
                x: Math.max(left.x + left.width + 16, Math.min((parent.width - width) / 2, right.x - width - 16))
                anchors.verticalCenter: parent.verticalCenter
                Icon { name: "folder"; size: Theme.px(14); color: Theme.fg2; anchors.verticalCenter: parent.verticalCenter }
                Sel {
                    width: Math.max(110, Math.min(240, right.x - left.x - left.width - 60))
                    implicitHeight: Theme.px(26)
                    font.weight: Font.DemiBold
                    options: [...Hub.projects.map(p => ({ value: p.id, label: p.name })), { value: "all", label: "All projects / new project…" }]
                    value: Hub.projectId
                    onPicked: id => {
                        if (id === "all")
                            return Hub.go("projects")
                        const go = () => {
                            Hub.dirty = false
                            Hub.selectProject(id, () => {
                                if (Hub.page === "app")
                                    Hub.go("apps")
                                else if (!Hub.gated)
                                    Hub.go("chat")
                            })
                        }
                        if (Hub.dirty)
                            Hub.confirm("The open app has unsaved changes. Switch project anyway?", "Switch", go, true)
                        else
                            go()
                    }
                }
            }
            RowLayout {
                id: right
                anchors.right: parent.right
                anchors.rightMargin: 12
                height: parent.height
                spacing: 12
                Row {
                    visible: Hub.working.length > 0 && win.width > 1000
                    spacing: 6
                    Spinner { anchors.verticalCenter: parent.verticalCenter }
                    T { text: Hub.working.length + " working"; font.pixelSize: Theme.xs; color: Theme.info }
                }
                Status { tone: Hub.live ? "ok" : "off"; text: win.width < 860 && Hub.live ? "" : Hub.live ? "Live" : "Reconnecting…"; color: Theme.fgMuted }
                AbstractButton {
                    id: user
                    implicitWidth: userRow.implicitWidth
                    implicitHeight: Theme.px(28)
                    Accessible.name: "Account of " + Hub.me.username
                    HoverHandler { cursorShape: Qt.PointingHandCursor }
                    ToolTip.visible: hovered
                    ToolTip.delay: 600
                    ToolTip.text: "Settings: text size, account and password"
                    onClicked: Hub.go("account")
                    contentItem: Row {
                        id: userRow
                        spacing: 6
                        T { text: Hub.me.username; font.pixelSize: Theme.xs; font.weight: Font.DemiBold; font.underline: user.hovered || user.visualFocus; anchors.verticalCenter: parent.verticalCenter }
                        Badge { visible: Hub.admin; text: "admin"; anchors.verticalCenter: parent.verticalCenter }
                    }
                }
                Btn {
                    objectName: "settingsButton"
                    small: true
                    ghost: true
                    iconName: "settings"
                    text: "Settings"
                    tip: "Text size, account and password"
                    onClicked: Hub.go("account")
                }
                Btn {
                    small: true
                    ghost: true
                    text: "Sign out"
                    onClicked: {
                        const out = () => { Hub.dirty = false; Hub.backend.logout() }
                        if (Hub.dirty)
                            Hub.confirm("The open app has unsaved changes. Sign out anyway?", "Sign out", out, true)
                        else
                            out()
                    }
                }
                Btn {
                    small: true
                    ghost: true
                    text: "Quit"
                    tip: "Quit Agent Hub (Ctrl+Q). Closing the window only hides it."
                    onClicked: win.requestQuit()
                }
            }
        }

        Rectangle {
            visible: Hub.gated && Hub.shown !== Hub.projectId
            Layout.fillWidth: true
            implicitHeight: Theme.px(40)
            color: Theme.raised
            border.color: Theme.warn
            RowLayout {
                anchors.fill: parent
                anchors.leftMargin: 12
                anchors.rightMargin: 12
                spacing: 8
                Icon { name: "alert"; size: Theme.px(14); color: Theme.warn }
                T {
                    Layout.fillWidth: true
                    elide: Text.ElideRight
                    readonly property var old: Hub.projects.find(p => p.id === Hub.shown)
                    text: "Another project was selected elsewhere. This app still has unsaved changes from " + (old ? old.name : "the previous project") + "."
                }
                Btn { small: true; primary: true; text: "Go back to it"; onClicked: Hub.selectProject(Hub.shown) }
                Btn { small: true; text: "Discard changes"; onClicked: { Hub.dirty = false; Hub.go("apps") } }
            }
        }

        Loader {
            id: pageLoader
            objectName: "page"
            Layout.fillWidth: true
            Layout.fillHeight: true
            // a fresh page per project: nothing from the previous one stays open
            readonly property string key: win.ready ? Hub.page + "|" + (Hub.gated ? Hub.shown : "") + "|" + (Hub.args.id || "") + "|" + (Hub.args.file || "") : ""
            readonly property var pages: ({ projects: "ProjectsPage", project: "ProjectPage", chat: "ChatPage", files: "FilesPage", apps: "AppsPage", app: "AppPage", users: "UsersPage", account: "AccountPage" })
            onKeyChanged: {
                source = ""
                if (key)
                    source = pages[Hub.page] + ".qml"
            }
        }

        Rectangle {
            Layout.fillWidth: true
            implicitHeight: Theme.px(24)
            color: Theme.surface
            Rectangle { width: parent.width; height: 1; color: Theme.line }
            RowLayout {
                anchors.fill: parent
                anchors.leftMargin: 12
                anchors.rightMargin: 12
                spacing: 16
                Repeater {
                    model: Hub.working
                    RowLayout {
                        id: job
                        required property string modelData
                        readonly property var a: Hub.agents[modelData] || ({})
                        readonly property var act: a.activity || ({ label: "", stepStartedAt: Hub.now })
                        spacing: 6
                        Spinner {}
                        T { text: job.a.name || ""; font.pixelSize: Theme.xs; font.weight: Font.DemiBold }
                        T { text: job.act.label; elide: Text.ElideRight; Layout.maximumWidth: 300; font.pixelSize: Theme.xs; color: Theme.fg2 }
                        T { text: Hub.elapsed(Hub.now - job.act.stepStartedAt); font.pixelSize: Theme.xs; color: Theme.fgMuted }
                    }
                }
                T {
                    visible: Hub.working.length === 0
                    font.pixelSize: Theme.xs
                    color: Theme.fgMuted
                    text: !Hub.project ? "Select or create a project" : Hub.agents[Hub.current] ? "Ready · messages go to " + Hub.agents[Hub.current].name : "No agent available: connect and enable one in Chats"
                }
                Item { Layout.fillWidth: true }
                T { visible: Hub.nav.length > 1 && Hub.working.length < 2; text: "Alt+1–" + Hub.nav.length + " pages"; font.pixelSize: Theme.xs; color: Theme.fgMuted }
            }
        }
    }

    UploadPanel {
        anchors.right: parent.right
        anchors.bottom: parent.bottom
        anchors.rightMargin: 16
        anchors.bottomMargin: Hub.page === "chat" ? 124 : 36 // not over the message box and its Send button
        z: 5
    }

    component Toast: Rectangle {
        id: toast
        property string text
        property bool bad: true
        signal dismissed()
        visible: text !== ""
        z: 10
        width: Math.min(460, win.width - 32)
        height: Math.max(40, msg.implicitHeight + 22)
        radius: 5
        color: Theme.raised
        border.color: bad ? Theme.mix(Theme.danger, Theme.lineStrong, 0.55) : Theme.mix(Theme.ok, Theme.lineStrong, 0.55)
        Accessible.role: Accessible.AlertMessage
        Accessible.name: text
        Icon { x: 12; y: 12; name: toast.bad ? "alert" : "check"; color: msg.color }
        T { id: msg; x: 36; y: 11; width: parent.width - 76; wrapMode: Text.Wrap; text: toast.text; color: toast.bad ? "#ffc7c2" : "#c9f7df" }
        Btn { x: parent.width - 32; y: 8; small: true; ghost: true; iconOnly: true; iconName: "x"; iconSize: Theme.px(14); text: "Dismiss"; tip: ""; onClicked: toast.dismissed() }
    }
    Toast {
        parent: Overlay.overlay
        x: win.width - width - 16
        y: 48
        text: Hub.notice
        onDismissed: Hub.notice = ""
    }
    Toast {
        id: okToast
        function show(t) { text = t; okTimer.restart() }
        parent: Overlay.overlay
        x: win.width - width - 16
        y: win.height - height - 36
        bad: false
        onDismissed: text = ""
        Timer { id: okTimer; interval: 4000; onTriggered: okToast.text = "" }
    }

    AgentDialog {}
    ImageViewer { id: viewer }
    Modal {
        id: ask
        property string text
        property string yes
        property bool danger
        property var then
        title: "Agent Hub"
        width: Math.min(420, win.width - 32)
        function begin(t, y, d, f) {
            text = t
            yes = y
            danger = d
            then = f
            open()
            yesBtn.forceActiveFocus()
        }
        T { Layout.fillWidth: true; wrapMode: Text.Wrap; text: ask.text }
        footer: [
            Item { Layout.fillWidth: true },
            Btn { ghost: true; text: "Cancel"; onClicked: ask.close() },
            Btn { id: yesBtn; primary: !ask.danger; solidDanger: ask.danger; text: ask.yes; onClicked: { ask.close(); ask.then() } }
        ]
    }
    Modal {
        id: prompt
        property var then
        property string old
        width: Math.min(420, win.width - 32)
        function begin(t, v, f) {
            title = t
            old = v
            then = f
            field.text = v
            open()
            field.forceActiveFocus()
            field.selectAll()
        }
        function submit() {
            const v = field.text.trim()
            close()
            if (v && v !== old)
                then(v)
        }
        Input { id: field; Layout.fillWidth: true; maximumLength: 100; onAccepted: prompt.submit() }
        footer: [
            Item { Layout.fillWidth: true },
            Btn { ghost: true; text: "Cancel"; onClicked: prompt.close() },
            Btn { primary: true; text: "Save"; enabled: field.text.trim() !== ""; onClicked: prompt.submit() }
        ]
    }
}
