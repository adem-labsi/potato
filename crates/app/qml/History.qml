import QtQuick
import QtQuick.Controls.Basic
import QtQuick.Layouts
import AgentHub

// An agent's past chats in this project: open or delete one.
Modal {
    id: root
    title: "Past chats" + (agentId && Hub.agents[agentId] ? " · " + Hub.agents[agentId].name : "")
    width: Math.min(620, parent.width - 24)
    pad: 0
    property string agentId: ""
    property var chats: []
    property bool loading: false
    property string error: ""
    readonly property var shown: chats.filter(c => (c.title || "").toLowerCase().includes(search.text.trim().toLowerCase()))

    function show(id) {
        agentId = id.split("~")[0]
        search.text = ""
        chats = []
        load()
        open()
    }
    function load() {
        loading = true
        Hub.request("POST", "/api/action", { action: "history", id: agentId }, r => {
            loading = false
            error = r.error || ""
            chats = r.chats || []
        })
    }
    function pick(c) {
        Hub.act({ action: "historyOpen", id: agentId, chat: c.id }, r => {
            if (r.ok) {
                Hub.show(agentId)
                close()
            }
        })
    }
    onOpened: search.forceActiveFocus()

    ColumnLayout {
        Layout.fillWidth: true
        spacing: 0
        Input {
            id: search
            Layout.fillWidth: true
            Layout.margins: 10
            iconName: "search"
            placeholderText: "Search past chats"
            onAccepted: if (root.shown.length) root.pick(root.shown[0])
        }
        ListView {
            id: list
            Layout.fillWidth: true
            Layout.preferredHeight: Math.max(160, Math.min(420, root.parent ? root.parent.height - 260 : 400))
            clip: true
            boundsBehavior: Flickable.StopAtBounds
            model: root.shown
            ScrollBar.vertical: Bar {}
            Rectangle { anchors.fill: parent; z: -1; color: Theme.surface }
            delegate: AbstractButton {
                id: row
                required property var modelData
                width: ListView.view.width
                height: Theme.px(46)
                text: modelData.title || "Chat"
                Accessible.name: "Open " + text
                HoverHandler { cursorShape: Qt.PointingHandCursor }
                onClicked: root.pick(modelData)
                background: Rectangle {
                    anchors.fill: parent
                    anchors.leftMargin: 4
                    anchors.rightMargin: 4
                    radius: 4
                    color: row.hovered || row.visualFocus ? Theme.card : "transparent"
                }
                contentItem: RowLayout {
                    spacing: 10
                    Icon { name: "history"; size: Theme.px(14); color: Theme.fgMuted; Layout.leftMargin: 12 }
                    ColumnLayout {
                        spacing: 1
                        Layout.fillWidth: true
                        T { text: row.text; elide: Text.ElideRight; Layout.fillWidth: true; font.weight: Font.Medium }
                        T { text: Hub.when(row.modelData.at) + " · " + Hub.plural(row.modelData.count, "message"); font.pixelSize: Theme.xs; color: Theme.fgMuted }
                    }
                    Btn {
                        Layout.rightMargin: 10
                        small: true
                        ghost: true
                        iconOnly: true
                        iconName: "trash"
                        text: "Delete this chat"
                        onClicked: Hub.confirm("Delete the chat “" + row.text + "”? This cannot be undone.", "Delete", () => Hub.act({ action: "historyDelete", id: root.agentId, chat: row.modelData.id }, () => root.load()), true)
                    }
                }
            }
            T {
                visible: root.shown.length === 0
                anchors.centerIn: parent
                color: Theme.fgMuted
                text: root.loading ? "Loading…" : root.error || (search.text ? "Nothing matches “" + search.text + "”." : "No past chats yet. “New chat” puts the current one here.")
            }
        }
    }
    footer: [
        T { text: "The current chat is kept here when you open another one."; font.pixelSize: Theme.xs; color: Theme.fgMuted; Layout.fillWidth: true },
        Btn { ghost: true; text: "Close"; onClicked: root.close() }
    ]
}
