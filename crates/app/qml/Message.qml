import QtQuick
import QtQuick.Controls.Basic
import AgentHub

// One message in a chat, across the whole pane. Colours and a label say what it is: you, another agent, a notice,
// an error; parts of an agent's reply (final result, plan, subagents) are marked in Block and AgentReply.
Item {
    id: root
    required property int index
    required property string mid
    required property string meta
    required property var rows
    property string agentId
    readonly property var m: JSON.parse(meta)
    readonly property var agent: Hub.agents[agentId] || ({ name: "" })
    readonly property bool mine: m.role === "user"
    readonly property bool system: m.role === "system"
    readonly property bool failed: m.role === "error"
    readonly property bool last: mid === agent.lastId
    readonly property bool idle: !m.pending && !agent.busy
    readonly property color tone: m.from ? Theme.relay : mine ? Theme.info : system ? Theme.warn : failed ? Theme.danger : Theme.fgMuted
    readonly property bool plain: !mine && !system && !failed

    implicitHeight: bubble.height

    Rectangle {
        id: bubble
        x: 12
        width: root.width - 24
        height: col.y + col.height + (root.plain ? 4 : 10)
        radius: 8
        color: root.m.from ? Theme.relayBubble : root.mine ? Theme.userBubble : root.system ? Theme.mix(Theme.warn, Theme.bg, 0.12) : root.failed ? Theme.mix(Theme.danger, Theme.bg, 0.12) : "transparent"
        border.width: root.system || root.failed ? 1 : 0
        border.color: Theme.fade(root.tone, 0.4)
        HoverHandler { id: over }

        Item {
            id: head
            x: root.plain ? 0 : 12
            y: root.plain ? 0 : 5
            width: parent.width - 2 * x
            height: Theme.px(22)
            Row {
                anchors.verticalCenter: parent.verticalCenter
                spacing: 8
                T {
                    text: root.m.from ? "From " + root.m.from : root.mine ? "You" : root.system ? "Notice" : root.failed ? "Error" : root.agent.name
                    font.pixelSize: Theme.px(11)
                    font.weight: Font.DemiBold
                    color: root.tone
                }
                T {
                    text: Hub.time(root.m.at) + (root.plain && root.m.run && root.m.run.model ? " · " + root.m.run.model : "")
                    font.pixelSize: Theme.px(11)
                    color: Theme.fgMuted
                }
            }
            Row {
                visible: over.hovered && !root.m.pending || copy.activeFocus || again.activeFocus || edit.activeFocus
                anchors.right: parent.right
                anchors.verticalCenter: parent.verticalCenter
                Btn {
                    id: edit
                    visible: root.mine && !root.m.from
                    small: true
                    ghost: true
                    text: "Edit"
                    tip: "Put this text in the message box to change and send it again"
                    onClicked: Hub.editAsked(Hub.backend.messageText(root.agentId, root.mid))
                }
                Btn {
                    id: again
                    visible: !root.mine && root.last && root.idle && !!Hub.mine(root.agentId).length
                    small: true
                    ghost: true
                    iconName: "refresh"
                    iconSize: Theme.px(12)
                    text: "Try again"
                    tip: "Send your last message again"
                    onClicked: Hub.retry(root.agentId)
                }
                Btn {
                    id: copy
                    property bool done: false
                    small: true
                    ghost: true
                    iconName: done ? "check" : "copy"
                    iconSize: Theme.px(12)
                    text: done ? "Copied" : "Copy"
                    onClicked: {
                        Hub.backend.copyMessage(root.agentId, root.mid)
                        done = true
                        back.restart()
                    }
                    Timer {
                        id: back
                        interval: 1500
                        onTriggered: copy.done = false
                    }
                }
            }
        }

        Column {
            id: col
            x: head.x
            y: head.y + head.height + 2
            width: head.width
            spacing: 8
            Repeater {
                model: root.rows
                Block {
                    required property string row
                    width: col.width
                    b: JSON.parse(row)
                }
            }
            Loader {
                active: !!(root.m.questions && root.m.questions.length)
                visible: active
                width: col.width
                sourceComponent: QuestionCard {
                    m: root.m
                    agentId: root.agentId
                }
            }
            Loader {
                active: root.plain && root.m.mode === "plan" && root.last && root.idle && !root.m.note
                visible: active
                width: col.width
                sourceComponent: Row {
                    spacing: 8
                    Btn {
                        primary: true
                        iconName: "check"
                        text: "Approve and run"
                        onClicked: Hub.act({ action: "chatOptions", id: root.agentId, mode: "" }, r => {
                            if (r.ok)
                                Hub.act({ action: "send", agentId: root.agentId, projectId: Hub.projectId, text: "The plan is approved. Carry it out." })
                        })
                    }
                    Btn { text: "Change the plan"; onClicked: Hub.editAsked("") }
                }
            }
            Loader {
                active: !!(root.m.files && root.m.files.length)
                visible: active
                width: col.width
                sourceComponent: FileChips {
                    files: root.m.files
                    compact: root.mine
                }
            }
            Note {
                tone: "warn"
                text: root.m.note || ""
                width: col.width
            }
        }
    }
}
