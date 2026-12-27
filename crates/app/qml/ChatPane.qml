import QtQuick
import QtQuick.Controls.Basic
import QtQuick.Layouts
import AgentHub

// One agent's chat.
Rectangle {
    id: root
    property string agentId
    readonly property var a: Hub.agents[agentId] || ({ name: "" })
    readonly property var s: Hub.status(a)
    readonly property bool leads: agentId === Hub.activeId
    readonly property bool task: !!a.task
    /// one of several side by side
    property bool framed: false
    signal pastChats()
    /// side by side: the column's width, and asking to change it (1 wider, -1 narrower)
    property string sizeLabel: ""
    signal resize(int d)
    color: Theme.bg
    border.width: framed ? 1 : 0
    border.color: agentId === Hub.current ? Theme.select : Theme.line
    clip: true
    TapHandler { enabled: root.framed; onTapped: Hub.show(root.agentId) }

    ColumnLayout {
        anchors.fill: parent
        anchors.margins: 1
        spacing: 0
        Rectangle {
            Layout.fillWidth: true
            implicitHeight: Theme.px(30)
            color: Theme.surface
            RowLayout {
                anchors.fill: parent
                anchors.leftMargin: 12
                anchors.rightMargin: 6
                spacing: 8
                T { text: root.a.name; font.weight: Font.DemiBold; font.pixelSize: Theme.sm }
                Badge { visible: root.task; text: "Background task" }
                Status { tone: root.s.tone; text: root.s.label }
                Badge { visible: root.leads && root.framed && root.width > 460; text: "Active"; tone: "accent" }
                Item { Layout.fillWidth: true }
                Btn {
                    visible: root.framed && root.sizeLabel !== ""
                    small: true
                    ghost: true
                    text: root.sizeLabel
                    implicitWidth: 40
                    tip: "Column width: click for wider, right-click for narrower (Ctrl+Alt+R)"
                    onClicked: root.resize(1)
                    TapHandler { acceptedButtons: Qt.RightButton; onTapped: root.resize(-1) }
                }
                Btn {
                    visible: !!root.a.busy && !root.task && root.a.kind !== "freebuff"
                    small: true
                    ghost: true
                    iconName: "background"
                    iconOnly: root.width < 560
                    text: "To background"
                    tip: "Let what it waits on (a command, a sub-agent) run in the background; it carries on here and hears back when that ends (Ctrl+B)"
                    onClicked: Hub.toBackground(root.agentId)
                }
                Btn {
                    visible: !!root.a.busy
                    small: true
                    danger: true
                    iconName: "stop"
                    text: "Stop"
                    tip: "Stop " + root.a.name + " (ends its current run and any renders it started)"
                    onClicked: Hub.act({ action: "stop", id: root.agentId })
                }
                Btn {
                    visible: root.task
                    small: true
                    ghost: true
                    text: "Continue as chat"
                    tip: "Make this the current chat of " + root.a.name + "; the current one stays under past chats"
                    enabled: !root.a.busy
                    onClicked: Hub.act({ action: "taskOpen", id: root.agentId }, r => { if (r.ok) Hub.show(root.agentId.split("~")[0]) })
                }
                Btn {
                    visible: root.task
                    small: true
                    ghost: true
                    iconName: "x"
                    text: "Close"
                    tip: "Close this task; it stays under past chats"
                    enabled: !root.a.busy
                    onClicked: Hub.act({ action: "taskClose", id: root.agentId })
                }
                Btn {
                    visible: !root.task
                    small: true
                    ghost: true
                    iconName: "history"
                    iconOnly: root.width < 560
                    text: "Past chats"
                    onClicked: root.pastChats()
                }
                Btn {
                    visible: !root.task
                    small: true
                    ghost: true
                    iconName: "newchat"
                    text: "New chat"
                    tip: "Start a new chat; this one stays under past chats"
                    enabled: !root.a.busy
                    onClicked: Hub.act({ action: "reset", id: root.agentId })
                }
                Btn {
                    readonly property int n: (root.a.work || []).filter(w => w.status === "running").length + (root.a.procs || []).length
                    visible: !Hub.activity && root.agentId === Hub.current
                    small: true
                    ghost: true
                    iconName: "clock"
                    iconOnly: root.width < 560
                    text: n ? "Activity · " + n : "Activity"
                    tip: "Show the to-do list, sub-agents, background commands and renders"
                    onClicked: Hub.activity = true
                }
            }
        }
        Connections {
            target: Hub
            function onRevealAsked(agent, messageId) {
                if (agent !== root.agentId)
                    return
                const c = Hub.chatOf(root.agentId)
                for (let i = c.count - 1; i >= 0; i--)
                    if (c.get(i).mid === messageId) {
                        list.stick = false
                        list.positionViewAtIndex(i, ListView.Beginning)
                        return
                    }
            }
        }
        ActivityBar {
            visible: !!root.a.activity
            Layout.fillWidth: true
            activity: root.a.activity || ({})
            steps: {
                void Hub.now
                if (!root.a.activity)
                    return 0
                const c = Hub.chatOf(root.agentId)
                for (let i = c.count - 1; i >= 0; i--)
                    if (c.get(i).mid === root.a.activity.messageId)
                        return JSON.parse(c.get(i).meta).stepCount
                return 0
            }
        }
        ListView {
            id: list
            objectName: "chat:" + root.agentId
            Layout.fillWidth: true
            Layout.fillHeight: true
            model: Hub.chatOf(root.agentId)
            clip: true
            spacing: 14
            topMargin: 12
            bottomMargin: 12
            boundsBehavior: Flickable.StopAtBounds
            cacheBuffer: 1600
            // stay at the newest message unless the user scrolled up
            property bool stick: true
            readonly property real below: contentHeight + bottomMargin - height - (contentY - originY)
            function end() {
                if (stick && count > 0)
                    positionViewAtEnd()
                if (stick)
                    contentY = Math.max(originY - topMargin, originY + contentHeight + bottomMargin - height)
            }
            onContentYChanged: if (moving || bar.pressed) stick = below < 80
            onContentHeightChanged: Qt.callLater(end)
            onHeightChanged: Qt.callLater(end)
            property string newest: ""
            onCountChanged: {
                // sending a message goes to it, wherever the user was reading
                const mine = Hub.mine(root.agentId)[0] || ""
                if (mine !== newest)
                    stick = true
                newest = mine
                Qt.callLater(end)
            }
            Component.onCompleted: Qt.callLater(end)
            ScrollBar.vertical: Bar { id: bar }
            delegate: Message {
                agentId: root.agentId
                width: ListView.view.width
            }
            Column {
                visible: list.count === 0
                anchors.centerIn: parent
                width: Math.min(560, parent.width - 32)
                spacing: 10
                T {
                    width: parent.width
                    horizontalAlignment: Text.AlignHCenter
                    wrapMode: Text.Wrap
                    text: "What should " + root.a.name + " do in " + (Hub.project ? Hub.project.name : "this project") + "?"
                    font.pixelSize: Theme.px(20)
                    font.weight: Font.DemiBold
                }
                T {
                    width: parent.width
                    horizontalAlignment: Text.AlignHCenter
                    wrapMode: Text.Wrap
                    text: "Type / for commands and skills, @ to mention a file."
                    color: Theme.fgMuted
                    font.pixelSize: Theme.sm
                }
                Flow {
                    readonly property real used: children.length ? childrenRect.width : 0
                    x: (parent.width - used) / 2
                    width: parent.width
                    spacing: 8
                    Repeater {
                        model: ["Explain what is in this project", "Plan the next steps", "Find and fix a problem"]
                        Btn {
                            required property string modelData
                            text: modelData
                            onClicked: {
                                Hub.show(root.agentId)
                                Hub.editAsked(modelData)
                            }
                        }
                    }
                }
            }
            Btn {
                visible: !list.stick && list.below > 200
                anchors.right: parent.right
                anchors.bottom: parent.bottom
                anchors.margins: 12
                iconName: "down"
                iconOnly: true
                text: "Newest message"
                onClicked: {
                    list.stick = true
                    list.end()
                }
            }
        }
    }
}
