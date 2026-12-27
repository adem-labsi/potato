import QtQuick
import QtQuick.Controls.Basic
import QtQuick.Layouts
import AgentHub

// Sign-in, model and shared tools of an agent (admins).
Modal {
    id: root
    readonly property var a: Hub.agents[Hub.agentDialog] || ({ name: "", kind: "", connectInfo: "", model: "" })
    property string aid: ""
    title: a.name
    subtitle: a.connectInfo || Hub.status(a).label
    tone: Hub.status(a).tone
    width: Math.min(620, parent.width - 32)
    property bool testing: false
    property var models: []
    property bool modelsLoading: false
    property string loginUrl: ""
    property bool loginBusy: false
    property string error: ""
    readonly property var installed: Hub.apps.filter(x => x.installed)

    Connections {
        target: Hub
        function onAgentDialogChanged() {
            if (!Hub.agentDialog)
                return root.close()
            root.aid = Hub.agentDialog
            root.loginUrl = root.error = code.text = ""
            nameBox.text = root.a.name || ""
            root.loginBusy = root.testing = false
            root.loadModels()
            root.open()
        }
    }
    onClosed: Hub.agentDialog = ""

    function loadModels() {
        const id = aid
        modelsLoading = true
        models = []
        Hub.act({ action: "models", id: id }, r => {
            if (aid !== id)
                return
            const list = (r.models || []).slice(), cur = Hub.agents[id].model
            if (!list.some(o => o.value === cur))
                list.unshift({ value: cur, label: cur || "Default", hint: "current" })
            models = list
            modelsLoading = false
        })
    }
    function login(action) {
        loginBusy = true
        loginUrl = error = ""
        Hub.act({ action: action, id: aid }, r => {
            loginBusy = false
            if (r.url) {
                loginUrl = r.url
                Hub.openWeb(r.url)
            } else {
                error = r.error || "Could not start the login."
            }
        })
    }
    function submitCode() {
        if (!code.text.trim() || loginBusy)
            return
        loginBusy = true
        error = ""
        Hub.act({ action: "claudeLoginCode", id: aid, code: code.text.trim() }, r => {
            loginBusy = false
            if (r.ok)
                loginUrl = code.text = ""
            else
                error = r.info || r.error || "Login failed."
        })
    }
    function test() {
        testing = true
        Hub.act({ action: "connect", id: aid }, () => testing = false)
    }

    component Section: Rectangle {
        id: section
        property string title
        property string lead
        property alias tools: tools.data
        default property alias content: inner.data
        Layout.fillWidth: true
        implicitHeight: inner.implicitHeight + 24
        radius: 5
        color: Theme.card
        border.color: Theme.lineStrong
        ColumnLayout {
            id: inner
            x: 12
            y: 12
            width: parent.width - 24
            spacing: 10
            RowLayout {
                T { text: section.title; font.weight: Font.DemiBold; Layout.fillWidth: true }
                Row { id: tools }
            }
            T { visible: text !== ""; text: section.lead; Layout.fillWidth: true; wrapMode: Text.Wrap; font.pixelSize: Theme.sm; color: Theme.fgMuted }
        }
    }
    component Pick: AbstractButton {
        id: pick
        property bool on: false
        property string image
        property string note
        property bool letter: false
        Layout.fillWidth: true
        Layout.preferredWidth: 1
        implicitHeight: Theme.px(36)
        opacity: enabled ? 1 : 0.6
        Accessible.role: Accessible.CheckBox
        Accessible.name: text
        Accessible.checked: on
        HoverHandler { cursorShape: pick.enabled ? Qt.PointingHandCursor : Qt.ArrowCursor }
        background: Rectangle { radius: 4; color: pick.hovered && pick.enabled ? Theme.muted : "transparent"; border.width: pick.visualFocus ? 2 : 0; border.color: Theme.ring }
        contentItem: RowLayout {
            spacing: 8
            Tick { on: pick.on; Layout.leftMargin: 8 }
            Image { visible: pick.image !== ""; source: pick.image; sourceSize: Qt.size(40, 40); Layout.preferredWidth: 20; Layout.preferredHeight: 20 }
            Rectangle {
                visible: pick.letter && pick.image === ""
                implicitWidth: 20
                implicitHeight: Theme.px(20)
                radius: 4
                color: Theme.muted
                T { anchors.centerIn: parent; text: pick.text.slice(0, 1); font.pixelSize: Theme.px(11); font.weight: Font.DemiBold }
            }
            T { text: pick.text; font.weight: Font.Medium; elide: Text.ElideRight; Layout.fillWidth: true }
            T { text: pick.note; font.pixelSize: Theme.px(11); color: Theme.fgMuted; Layout.rightMargin: 8 }
        }
    }

    Section {
        visible: root.a.kind === "claude"
        title: "Name"
        lead: "Shown in the agent list and the chat tabs, so you can tell your Claude accounts apart."
        RowLayout {
            spacing: 8
            Input {
                id: nameBox
                Layout.fillWidth: true
                placeholderText: "For example: Claude · work account"
                onAccepted: if (rename.enabled) rename.clicked()
            }
            Btn {
                id: rename
                text: "Save"
                enabled: nameBox.text.trim() !== "" && nameBox.text.trim() !== root.a.name
                onClicked: Hub.act({ action: "rename", id: root.aid, name: nameBox.text.trim() }, r => root.error = r.error || "")
            }
        }
    }
    Section {
        title: "Connection"
        lead: root.a.account ? "Sign in with another Claude account than the other Claude agents use. Each account has its own usage limits: in team mode the leading agent shares the work out among all of them, and when one reaches its limit the next one takes over the chat."
            : root.a.kind === "claude" ? "Sign in with your Claude account. The login is kept in the hub's own storage. To let several Claude accounts work together, add more under the agent list."
            : root.a.kind === "freebuff" ? "Freebuff is the free AI coding agent CLI. Sign in once: open the login page, approve it in your browser, then test the connection."
            : "No key needed: the free DeepSeek model is served by OpenCode Zen. Pick a model, then test the connection (sends a tiny “Reply OK” prompt)."
        RowLayout {
            visible: root.a.kind === "claude" || root.a.kind === "freebuff"
            spacing: 8
            Btn {
                primary: true
                iconName: "login"
                enabled: !root.loginBusy
                text: root.loginBusy && !root.loginUrl ? "Starting…" : root.a.kind === "claude" ? "Log in with Claude" : "Log in with Freebuff"
                onClicked: root.login(root.a.kind === "claude" ? "claudeLogin" : "freebuffLogin")
            }
            Btn { visible: root.loginUrl !== ""; iconName: "external"; text: "Open the page again"; onClicked: Hub.openWeb(root.loginUrl) }
            Btn { visible: root.loginUrl !== ""; ghost: true; iconName: "copy"; text: "Copy link"; onClicked: Hub.backend.copy(root.loginUrl) }
        }
        Field {
            visible: root.a.kind === "claude" && root.loginUrl !== ""
            label: "Authentication code"
            help: "The sign-in page opened in your browser. Approve, then copy the code it shows."
            RowLayout {
                spacing: 8
                Input { id: code; Layout.fillWidth: true; placeholderText: "Paste the code from the sign-in page"; onAccepted: root.submitCode() }
                Btn { primary: true; text: "Submit"; enabled: code.text.trim() !== "" && !root.loginBusy; onClicked: root.submitCode() }
            }
        }
        T { visible: root.a.kind === "freebuff" && root.loginUrl !== ""; Layout.fillWidth: true; wrapMode: Text.Wrap; font.pixelSize: Theme.xs; color: Theme.fgMuted; text: "Approve the login in your browser; once it says you are signed in, click Test connection below." }
        Note { Layout.fillWidth: true; text: root.error }
    }
    Section {
        title: "Model"
        Sel {
            Layout.fillWidth: true
            searchable: true
            options: root.models
            value: root.a.model
            placeholder: root.modelsLoading ? "Loading models…" : "Default"
            enabled: !root.modelsLoading
            onPicked: m => Hub.act({ action: "model", id: root.aid, model: m })
        }
        T {
            Layout.fillWidth: true
            wrapMode: Text.Wrap
            font.pixelSize: Theme.xs
            color: Theme.fgMuted
            text: root.a.kind === "claude" ? "Aliases follow the latest version. Changing the model starts a new chat session."
                : root.a.kind === "freebuff" ? "Freebuff free models. Default is DeepSeek V4 Flash; the model is written to Freebuff settings before each run."
                : "Live list from opencode models. Changing it requires a new connection test."
        }
    }
    Section {
        title: "Shared MCP servers"
        lead: "One shared set of MCP servers for every agent (Claude Code, OpenCode and Freebuff): Blender, the ArtCraft apps and connected online services. Every project sandbox gets the same servers."
        tools: [
            Btn { small: true; ghost: true; text: "All"; onClicked: Hub.act({ action: "apps", apps: root.installed.map(x => x.id) }) },
            Btn { small: true; ghost: true; text: "None"; onClicked: Hub.act({ action: "apps", apps: [] }) }
        ]
        GridLayout {
            columns: root.width > 520 ? 2 : 1
            rowSpacing: 2
            columnSpacing: 4
            Layout.fillWidth: true
            Pick { text: "Blender"; letter: true; on: Hub.shared.blender; enabled: false; note: Hub.shared.blender ? "3D · headless MCP" : "not installed" }
            Repeater {
                model: root.installed
                Pick {
                    required property var modelData
                    text: modelData.name
                    letter: true
                    image: Hub.iconOf(modelData)
                    note: modelData.group
                    on: Hub.shared.apps.includes(modelData.id)
                    onClicked: Hub.act({ action: "apps", apps: on ? Hub.shared.apps.filter(x => x !== modelData.id) : [...Hub.shared.apps, modelData.id] })
                }
            }
        }
        T { visible: !root.installed.length; text: "No ArtCraft apps are installed in this container."; font.pixelSize: Theme.sm; color: Theme.fgMuted }
    }
    Section {
        title: "Online services"
        lead: "Remote MCP servers signed in to your accounts, shared by every agent. They can spend your credits."
        tools: Btn {
            small: true
            ghost: true
            text: "Manage"
            onClicked: {
                root.close()
                Hub.go("apps")
            }
        }
        GridLayout {
            columns: root.width > 520 ? 2 : 1
            rowSpacing: 2
            columnSpacing: 4
            Layout.fillWidth: true
            Repeater {
                model: Hub.connectors
                Pick {
                    required property var modelData
                    text: modelData.name
                    enabled: modelData.connected
                    note: modelData.connected ? "connected" : "not connected"
                    on: Hub.shared.connectors.includes(modelData.id)
                    onClicked: Hub.act({ action: "connectors", ids: on ? Hub.shared.connectors.filter(x => x !== modelData.id) : [...Hub.shared.connectors, modelData.id] })
                }
            }
        }
    }
    Section {
        title: "Shared skills"
        lead: Hub.skills.length ? "Every agent (and every project sandbox) can use the same skills:" : "No shared skills found."
        Flow {
            Layout.fillWidth: true
            spacing: 6
            Repeater {
                model: Hub.skills
                Rectangle {
                    required property string modelData
                    width: skill.implicitWidth + 10
                    height: Theme.px(20)
                    radius: 3
                    color: Theme.input
                    border.color: Theme.line
                    T { id: skill; anchors.centerIn: parent; text: modelData; font.family: Theme.mono; font.pixelSize: Theme.px(11) }
                }
            }
        }
    }
    footer: [
        Btn {
            visible: !!root.a.account
            ghost: true
            danger: true
            iconName: "trash"
            text: "Remove account"
            onClicked: Hub.confirm("Remove “" + root.a.name + "” and sign it out? Its chats are kept on the hub but no longer shown.", "Remove", () => Hub.act({ action: "claudeAccountRemove", id: root.aid }, r => {
                if (r.error)
                    root.error = r.error
                else
                    root.close()
            }), true)
        },
        T { text: "Changes apply to the agent’s next message."; font.pixelSize: Theme.xs; color: Theme.fgMuted; Layout.fillWidth: true },
        Btn { primary: true; iconName: "plug"; enabled: !root.testing; text: root.testing ? "Testing…" : "Test connection"; onClicked: root.test() }
    ]
}
