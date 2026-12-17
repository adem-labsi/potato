import QtQuick
import AgentHub

// One message in a chat.
Item {
    id: root
    required property string mid
    required property string meta
    required property var rows
    property string agentId
    readonly property var m: JSON.parse(meta)
    readonly property bool mine: m.role === "user"
    readonly property bool system: m.role === "system"
    readonly property real most: system ? (width - 24) * 0.96 : Math.min((width - 24) * 0.92, 760)
    readonly property bool wide: !mine || !!(m.files && m.files.length) || !!(m.questions && m.questions.length)

    implicitHeight: bubble.height

    Text {
        id: probe
        visible: false
        textFormat: Text.RichText
        font.family: Theme.sans
        font.pixelSize: Theme.md
        text: root.mine && root.rows.count ? JSON.parse(root.rows.get(0).row).html : ""
    }

    Rectangle {
        id: bubble
        width: root.wide ? root.most : Math.min(root.most, Math.max(70, Math.ceil(probe.implicitWidth) + 26))
        height: col.height + 26
        x: root.mine ? root.width - 12 - width : root.system ? (root.width - width) / 2 : 12
        radius: 5
        color: root.m.from ? Theme.relayBubble : root.mine ? Theme.userBubble : root.system ? Theme.mix(Theme.warn, Theme.bg, 0.12) : root.m.role === "error" ? Theme.mix(Theme.danger, Theme.bg, 0.12) : Theme.card
        border.width: root.mine ? 0 : 1
        border.color: root.system ? Theme.fade(Theme.warn, 0.4) : root.m.role === "error" ? Theme.fade(Theme.danger, 0.4) : Theme.line
        HoverHandler { id: over }

        Column {
            id: col
            x: 12
            y: 8
            width: parent.width - 24
            spacing: 8
            T {
                visible: !!root.m.from
                text: "from " + (root.m.from || "")
                font.pixelSize: 11
                font.weight: Font.DemiBold
                color: Theme.relay
            }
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
        T {
            anchors.right: parent.right
            anchors.rightMargin: 8
            anchors.bottom: parent.bottom
            anchors.bottomMargin: 3
            text: Hub.time(root.m.at)
            font.pixelSize: 10
            color: Theme.fgMuted
        }
        T {
            visible: over.hovered && !root.m.pending
            x: 12
            anchors.bottom: parent.bottom
            anchors.bottomMargin: 3
            text: tap.done ? "Copied" : "Copy text"
            font.pixelSize: 10
            color: area.containsMouse ? Theme.fg : Theme.fgMuted
            MouseArea {
                id: area
                anchors.fill: parent
                anchors.margins: -3
                hoverEnabled: true
                cursorShape: Qt.PointingHandCursor
                onClicked: {
                    Hub.backend.copyMessage(root.agentId, root.mid)
                    tap.done = true
                    tap.restart()
                }
            }
            Timer {
                id: tap
                property bool done: false
                interval: 1500
                onTriggered: done = false
            }
        }
    }
}
