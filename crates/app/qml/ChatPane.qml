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
    color: Theme.surface
    border.color: leads ? Theme.select : Theme.line
    clip: true

    ColumnLayout {
        anchors.fill: parent
        anchors.margins: 1
        spacing: 0
        Rectangle {
            Layout.fillWidth: true
            implicitHeight: 30
            color: Theme.strip
            RowLayout {
                anchors.fill: parent
                anchors.rightMargin: 4
                spacing: 8
                Tab { text: root.a.name; fixed: true; Layout.fillHeight: true }
                Status { tone: root.s.tone; text: root.s.label }
                Badge { visible: root.leads && root.width > 380; text: "Active"; tone: "accent" }
                Item { Layout.fillWidth: true }
                Btn {
                    visible: !!root.a.busy
                    small: true
                    danger: true
                    iconName: "x"
                    text: "Stop"
                    tip: "Stop " + root.a.name + " (ends its current run and any renders it started)"
                    onClicked: Hub.act({ action: "stop", id: root.agentId })
                }
                Btn {
                    small: true
                    ghost: true
                    iconName: "newchat"
                    text: "New chat"
                    tip: "Clear this chat and start a new session"
                    enabled: !root.a.busy
                    onClicked: Hub.act({ action: "reset", id: root.agentId })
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
            Layout.fillWidth: true
            Layout.fillHeight: true
            model: Hub.chatOf(root.agentId)
            clip: true
            spacing: 8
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
            onCountChanged: Qt.callLater(end)
            Component.onCompleted: Qt.callLater(end)
            ScrollBar.vertical: Bar { id: bar }
            delegate: Message {
                agentId: root.agentId
                width: ListView.view.width
            }
            T {
                visible: list.count === 0
                anchors.centerIn: parent
                width: parent.width - 32
                horizontalAlignment: Text.AlignHCenter
                wrapMode: Text.Wrap
                text: "No messages in " + (Hub.project ? Hub.project.name : "this project") + " yet. Type below to start."
                color: Theme.fgMuted
                font.pixelSize: Theme.sm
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
