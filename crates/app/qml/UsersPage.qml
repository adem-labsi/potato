import QtQuick
import QtQuick.Controls.Basic
import QtQuick.Layouts
import AgentHub

// Accounts (admins).
Flickable {
    id: root
    property var users: []
    property alias adder: add
    property alias deleter: del
    readonly property string query: search.text.trim().toLowerCase()
    readonly property var shown: users.filter(u => !query || u.username.includes(query) || u.role.includes(query))
    readonly property int admins: users.filter(u => u.role === "admin").length
    contentHeight: col.implicitHeight + 32
    boundsBehavior: Flickable.StopAtBounds
    clip: true
    ScrollBar.vertical: Bar {}

    function load() { Hub.request("GET", "/api/users", null, r => r.users ? users = r.users : Hub.notice = r.error || "Could not load the users") }
    function op(body, then) { Hub.request("POST", "/api/users", body, r => { load(); then(r) }) }
    Component.onCompleted: load()

    function ago(t) {
        if (!t)
            return "Never"
        const m = Math.round((Date.now() - t) / 60000)
        if (m < 1) return "Just now"
        if (m < 60) return m + " min ago"
        const h = Math.round(m / 60)
        if (h < 24) return h + " h ago"
        const d = Math.round(h / 24)
        return d < 30 ? Hub.plural(d, "day") + " ago" : Qt.formatDate(new Date(t), "MMM d, yyyy")
    }
    readonly property var colors: ["#4074e0", "#7a5af5", "#d9480f", "#2b8a3e", "#c2255c", "#0b7285", "#e67700", "#5f3dc4"]
    function colorOf(n) { return colors[[...n].reduce((h, c) => (h * 31 + c.charCodeAt(0)) >>> 0, 7) % colors.length] }

    ColumnLayout {
        id: col
        x: 16
        y: 16
        width: Math.min(1048, root.width - 32)
        spacing: 12
        RowLayout {
            spacing: 16
            ColumnLayout {
                Layout.fillWidth: true
                spacing: 4
                T { text: "Users"; font.pixelSize: Theme.lg; font.weight: Font.DemiBold }
                T { Layout.fillWidth: true; wrapMode: Text.Wrap; font.pixelSize: Theme.sm; color: Theme.fgMuted; text: "Everyone gets private chats and a private folder (/users/<name>). Admins also manage agents, apps and online services." }
            }
            Btn { primary: true; iconName: "plus"; text: "Add user"; Layout.alignment: Qt.AlignTop; onClicked: add.begin() }
        }
        RowLayout {
            spacing: 8
            component Stat: Rectangle {
                property string n
                property string l
                implicitWidth: Math.max(110, words.implicitWidth + 28)
                implicitHeight: 54
                radius: 5
                color: Theme.card
                border.color: Theme.muted
                Column {
                    id: words
                    x: 14
                    anchors.verticalCenter: parent.verticalCenter
                    T { text: parent.parent.n; font.pixelSize: Theme.px(18); font.weight: Font.DemiBold }
                    T { text: parent.parent.l; font.pixelSize: Theme.xs; color: Theme.fgMuted }
                }
            }
            Stat { n: root.users.length; l: "accounts" }
            Stat { n: root.admins; l: root.admins === 1 ? "admin" : "admins" }
            Stat { n: Hub.size(root.users.reduce((s, u) => s + u.storage.bytes, 0)); l: "in private folders" }
            Item { Layout.fillWidth: true }
            Input { id: search; Layout.preferredWidth: 240; iconName: "search"; placeholderText: "Search users" }
        }
        Panel {
            title: "Accounts"
            Layout.fillWidth: true
            implicitHeight: table.implicitHeight + headHeight
            ColumnLayout {
                id: table
                width: parent.width
                spacing: 0
                readonly property bool narrow: width < 860
                component Head: T { font.pixelSize: Theme.px(11); font.weight: Font.DemiBold; font.letterSpacing: 0.5; color: Theme.fgMuted }
                RowLayout {
                    Layout.fillWidth: true
                    Layout.leftMargin: 12
                    Layout.rightMargin: 12
                    Layout.preferredHeight: 30
                    spacing: 12
                    Head { text: "USER"; Layout.fillWidth: true }
                    Head { text: "ROLE"; Layout.preferredWidth: 112 }
                    Head { text: "LAST SIGN-IN"; Layout.preferredWidth: 100 }
                    Head { text: "ACTIVITY"; visible: !table.narrow; Layout.preferredWidth: 200 }
                    Item { Layout.preferredWidth: 220 }
                }
                Repeater {
                    model: root.shown
                    Rectangle {
                        id: row
                        required property var modelData
                        readonly property var u: modelData
                        readonly property bool self: u.username === Hub.me.username
                        Layout.fillWidth: true
                        implicitHeight: 52
                        color: over.hovered ? Theme.mix(Theme.card, Theme.surface, 0.7) : "transparent"
                        HoverHandler { id: over }
                        Rectangle { width: parent.width; height: 1; color: Theme.line }
                        RowLayout {
                            anchors.fill: parent
                            anchors.leftMargin: 12
                            anchors.rightMargin: 12
                            spacing: 12
                            RowLayout {
                                Layout.fillWidth: true
                                spacing: 10
                                Avatar { text: row.u.username.slice(0, 2).toUpperCase(); color: root.colorOf(row.u.username) }
                                ColumnLayout {
                                    spacing: 0
                                    RowLayout {
                                        spacing: 6
                                        T { text: row.u.username; font.weight: Font.DemiBold; elide: Text.ElideRight }
                                        Badge { visible: row.self; text: "you" }
                                    }
                                    T { text: "since " + Qt.formatDate(new Date(row.u.createdAt), "MMM d, yyyy"); font.pixelSize: Theme.px(11); color: Theme.fgMuted }
                                }
                                Item { Layout.fillWidth: true }
                            }
                            Item {
                                Layout.preferredWidth: 112
                                implicitHeight: Theme.px(28)
                                Badge { visible: row.self; text: "Admin"; tone: "accent"; anchors.verticalCenter: parent.verticalCenter }
                                Sel {
                                    visible: !row.self
                                    width: 108
                                    options: [{ value: "user", label: "User" }, { value: "admin", label: "Admin" }]
                                    value: row.u.role
                                    onPicked: v => root.op({ op: "role", username: row.u.username, role: v }, r => r.error ? Hub.notice = r.error : Hub.saved(String(r.ok)))
                                }
                            }
                            T { text: root.ago(row.u.lastLogin); font.pixelSize: Theme.xs; color: Theme.fgMuted; Layout.preferredWidth: 100 }
                            T { visible: !table.narrow; text: row.u.messages + " msg · " + Hub.plural(row.u.storage.files, "file") + " · " + Hub.size(row.u.storage.bytes); font.pixelSize: Theme.xs; color: Theme.fgMuted; Layout.preferredWidth: 200; elide: Text.ElideRight }
                            Item {
                                Layout.preferredWidth: 220
                                implicitHeight: Theme.px(24)
                                Row {
                                    anchors.right: parent.right
                                    spacing: 2
                                    Btn { small: true; ghost: true; iconName: "key"; text: "Reset password"; onClicked: reset.begin(row.u) }
                                    Btn { visible: !row.self; small: true; ghost: true; danger: true; iconName: "trash"; text: "Delete"; onClicked: del.begin(row.u) }
                                }
                            }
                        }
                    }
                }
                T { visible: root.users.length > 0 && !root.shown.length; text: "No user matches “" + search.text + "”."; color: Theme.fgMuted; padding: 16; Layout.alignment: Qt.AlignHCenter }
                T { visible: root.users.length === 1; text: "Only you so far. Add people with Add user; they sign in with the username and password you give them."; color: Theme.fg2; font.pixelSize: Theme.sm; padding: 12; wrapMode: Text.Wrap; Layout.fillWidth: true }
            }
        }
    }

    // sign-in details to hand over, shown once
    component Creds: ColumnLayout {
        id: creds
        property string user
        property string pass
        property bool created
        property bool copied: false
        spacing: 12
        T { Layout.fillWidth: true; wrapMode: Text.Wrap; font.pixelSize: Theme.sm; color: Theme.fg2; text: (creds.created ? "Share these sign-in details with the person." : "Share the new password with the person.") + " You won't see the password again." }
        Rectangle {
            Layout.fillWidth: true
            implicitHeight: grid.implicitHeight + 24
            radius: 5
            color: Theme.input
            border.color: Theme.lineStrong
            GridLayout {
                id: grid
                x: 12
                y: 12
                width: parent.width - 24
                columns: 2
                rowSpacing: 4
                columnSpacing: 16
                Repeater {
                    model: ["Address", Hub.backend.server, "Username", creds.user, "Password", creds.pass]
                    Rich {
                        required property string modelData
                        required property int index
                        rich: false
                        text: modelData
                        wrapMode: TextEdit.WrapAnywhere
                        Layout.fillWidth: index % 2 === 1
                        color: index % 2 ? Theme.fg : Theme.fgMuted
                        font.family: index % 2 ? Theme.mono : Theme.sans
                        font.pixelSize: index % 2 ? Theme.md : Theme.xs
                    }
                }
            }
        }
        Btn {
            iconName: creds.copied ? "check" : "copy"
            text: creds.copied ? "Copied" : "Copy details"
            onClicked: {
                Hub.backend.copy("Agent Hub\n" + Hub.backend.server + "\nUsername: " + creds.user + "\nPassword: " + creds.pass)
                creds.copied = true
            }
        }
    }

    Modal {
        id: add
        property bool created: false
        property bool busy: false
        property string error
        property string role: "user"
        readonly property bool nameOk: /^[a-z0-9][a-z0-9_-]{1,31}$/.test(nu.text)
        readonly property bool taken: root.users.some(u => u.username === nu.text) && !created
        readonly property bool can: !busy && nameOk && !taken && np.text.length >= 4
        title: created ? "User created" : "Add a user"
        function begin() {
            created = busy = false
            error = nu.text = ""
            role = "user"
            np.clear()
            open()
            nu.forceActiveFocus()
        }
        function submit() {
            if (!can || created)
                return
            busy = true
            error = ""
            root.op({ op: "create", username: nu.text, password: np.text, role: role }, r => {
                busy = false
                error = r.error || ""
                created = !r.error
            })
        }
        Field {
            visible: !add.created
            label: "Username"
            bad: nu.text !== "" && (!add.nameOk || add.taken)
            help: add.taken ? "That username is taken." : nu.text && !add.nameOk ? "2–32 characters: lowercase letters, digits, - or _ (start with a letter or digit)." : "Lowercase letters, digits, - or _. It also names their folder."
            Input { id: nu; Layout.fillWidth: true; bad: parent.parent.bad; onEdited: text = text.toLowerCase(); onAccepted: add.submit() }
        }
        PasswordField { id: np; visible: !add.created; onAccepted: add.submit() }
        Field {
            visible: !add.created
            label: "Role"
            RowLayout {
                spacing: 6
                Repeater {
                    model: [{ id: "user", icon: "user", name: "User", text: "Chats and files" }, { id: "admin", icon: "shield", name: "Admin", text: "Also manages users, agents and apps" }]
                    AbstractButton {
                        id: opt
                        required property var modelData
                        readonly property bool on: add.role === modelData.id
                        Layout.fillWidth: true
                        Layout.fillHeight: true
                        Layout.preferredWidth: 1
                        implicitHeight: words.implicitHeight + 18
                        Accessible.role: Accessible.RadioButton
                        Accessible.name: modelData.name
                        Accessible.checked: on
                        HoverHandler { cursorShape: Qt.PointingHandCursor }
                        onClicked: add.role = modelData.id
                        background: Rectangle { radius: 5; color: Theme.card; border.width: opt.on ? 2 : 1; border.color: opt.on || opt.visualFocus ? Theme.select : Theme.lineStrong }
                        contentItem: Item {
                            Icon { name: opt.modelData.icon; size: Theme.px(14); x: 10; y: 10 }
                            Column {
                                id: words
                                x: 32
                                y: 8
                                width: parent.width - 42
                                T { text: opt.modelData.name; font.weight: Font.DemiBold }
                                T { width: parent.width; text: opt.modelData.text; wrapMode: Text.Wrap; font.pixelSize: Theme.px(11); color: Theme.fgMuted }
                            }
                        }
                    }
                }
            }
        }
        Note { Layout.fillWidth: true; text: add.error }
        Creds { visible: add.created; Layout.fillWidth: true; user: nu.text; pass: np.text; created: true }
        footer: [
            Item { Layout.fillWidth: true },
            Btn { visible: !add.created; ghost: true; text: "Cancel"; onClicked: add.close() },
            Btn { primary: true; enabled: add.created || add.can; text: add.created ? "Done" : add.busy ? "Adding…" : "Add user"; onClicked: add.created ? add.close() : add.submit() }
        ]
    }
    Modal {
        id: reset
        property var user: ({ username: "" })
        property bool finished: false
        property bool busy: false
        property string error
        title: finished ? "Password changed" : "Reset password for " + user.username
        function begin(u) {
            user = u
            finished = busy = false
            error = ""
            rp.clear()
            open()
        }
        function submit() {
            if (busy || finished || rp.text.length < 4)
                return
            busy = true
            error = ""
            root.op({ op: "password", username: user.username, password: rp.text }, r => {
                busy = false
                error = r.error || ""
                finished = !r.error
            })
        }
        T { visible: !reset.finished; Layout.fillWidth: true; wrapMode: Text.Wrap; font.pixelSize: Theme.sm; color: Theme.fg2; text: reset.user.username === Hub.me.username ? "You stay signed in here; your other sessions are signed out." : reset.user.username + " is signed out everywhere and must use the new password." }
        PasswordField { id: rp; visible: !reset.finished; onAccepted: reset.submit() }
        Note { Layout.fillWidth: true; text: reset.error }
        Creds { visible: reset.finished; Layout.fillWidth: true; user: reset.user.username; pass: rp.text; created: false }
        footer: [
            Item { Layout.fillWidth: true },
            Btn { visible: !reset.finished; ghost: true; text: "Cancel"; onClicked: reset.close() },
            Btn { primary: true; enabled: reset.finished || (!reset.busy && rp.text.length >= 4); text: reset.finished ? "Done" : reset.busy ? "Saving…" : "Set password"; onClicked: reset.finished ? reset.close() : reset.submit() }
        ]
    }
    Modal {
        id: del
        property var user: ({ username: "", messages: 0, storage: { files: 0, bytes: 0 } })
        property bool busy: false
        property string error
        title: "Delete " + user.username + "?"
        function begin(u) {
            user = u
            busy = false
            error = ""
            open()
        }
        Repeater {
            model: ["They're signed out and can't sign in again.", "Their chat history (" + Hub.plural(del.user.messages, "message") + ") is removed.", "Their files (" + del.user.storage.files + ", " + Hub.size(del.user.storage.bytes) + ") stay in /users/" + del.user.username + " on the hub."]
            T { required property string modelData; text: "•  " + modelData; Layout.fillWidth: true; wrapMode: Text.Wrap; font.pixelSize: Theme.sm; color: Theme.fg2 }
        }
        Note { Layout.fillWidth: true; text: del.error }
        footer: [
            Item { Layout.fillWidth: true },
            Btn { ghost: true; text: "Cancel"; onClicked: del.close() },
            Btn {
                solidDanger: true
                iconName: "trash"
                enabled: !del.busy
                text: del.busy ? "Deleting…" : "Delete user"
                onClicked: {
                    del.busy = true
                    root.op({ op: "delete", username: del.user.username }, r => {
                        del.busy = false
                        del.error = r.error || ""
                        if (!r.error) {
                            del.close()
                            Hub.saved(String(r.ok))
                        }
                    })
                }
            }
        ]
    }
}
