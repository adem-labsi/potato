import QtQuick
import QtQuick.Controls.Basic
import AgentHub

// What a subagent or another agent answered, set apart from the agent's own words.
Rectangle {
    id: root
    property var b: ({})
    readonly property bool running: b.status === "running"
    readonly property bool failed: b.status === "error"
    readonly property bool mate: b.kind === "relay"
    readonly property color tone: failed ? Theme.danger : mate ? Theme.relay : Theme.agentTone
    readonly property var blocks: b.blocks || []
    readonly property var steps: b.steps || []
    property bool open: !!Hub.openSteps["agent:" + b.id]
    readonly property bool long: body.implicitHeight > 150
    implicitHeight: head.height + (steps.length ? work.height + 8 : 0) + (blocks.length ? clip.height + 14 : 6) + (more.visible ? more.height : 0)
    radius: 6
    color: Theme.mix(tone, Theme.bg, 0.08)
    border.color: Theme.fade(tone, 0.35)

    Rectangle { x: 0; width: 3; height: parent.height; radius: 2; color: root.tone }
    Item {
        id: head
        x: 12
        width: parent.width - 24
        height: Theme.px(28)
        Row {
            anchors.verticalCenter: parent.verticalCenter
            spacing: 6
            Spinner { visible: root.running; color: root.tone; anchors.verticalCenter: parent.verticalCenter }
            Icon { visible: !root.running; name: root.failed ? "alert" : "bot"; size: Theme.px(13); color: root.tone; anchors.verticalCenter: parent.verticalCenter }
            T {
                text: root.mate ? "Other agent" : "Subagent"
                font.pixelSize: Theme.px(11)
                font.weight: Font.DemiBold
                color: root.tone
                anchors.verticalCenter: parent.verticalCenter
            }
            T {
                width: Math.min(implicitWidth, head.width - 170)
                elide: Text.ElideRight
                text: root.b.title || ""
                font.pixelSize: Theme.xs
                color: Theme.fg2
                anchors.verticalCenter: parent.verticalCenter
            }
        }
        T {
            anchors.right: parent.right
            anchors.verticalCenter: parent.verticalCenter
            text: Hub.elapsed((root.b.endedAt || Hub.now) - root.b.startedAt)
            font.pixelSize: Theme.px(11)
            color: Theme.fgMuted
        }
    }
    // what the sub-agent is doing (or did): open while it works
    Steps {
        id: work
        visible: root.steps.length > 0
        x: 12
        y: head.height
        width: parent.width - 24
        height: visible ? implicitHeight : 0
        b: ({ steps: root.steps, live: root.running })
    }
    Item {
        id: clip
        x: 12
        y: head.height + (root.steps.length ? work.height + 8 : 0)
        width: parent.width - 24
        height: root.long && !root.open ? 140 : body.implicitHeight
        clip: true
        Column {
            id: body
            width: parent.width
            spacing: 8
            Repeater {
                model: root.blocks
                Block {
                    required property var modelData
                    width: body.width
                    b: modelData
                }
            }
        }
    }
    Btn {
        id: more
        visible: root.long
        x: 4
        y: clip.y + clip.height + 4
        small: true
        ghost: true
        iconName: root.open ? "up" : "down"
        text: root.open ? "Show less" : "Show all"
        onClicked: {
            root.open = !root.open
            Hub.openSteps["agent:" + root.b.id] = root.open
        }
    }
}
