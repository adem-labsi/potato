import QtQuick
import QtQuick.Controls.Basic
import QtQuick.Layouts
import AgentHub

// What an agent did between two paragraphs: thoughts, commands, tools. Open while it's happening.
Column {
    id: root
    property var b
    readonly property var steps: b.steps || []
    readonly property bool live: !!b.live
    readonly property string key: steps.length ? steps[0].id + ":all" : ""
    property var forced: Hub.openSteps[key]
    readonly property bool open: forced === undefined ? live : forced
    spacing: 6

    function count(f) { return steps.filter(f).length }
    readonly property int thoughts: count(s => s.kind === "thought")
    readonly property int commands: count(s => s.kind === "command")
    readonly property int renders: count(s => s.kind === "render")
    readonly property int failed: count(s => s.status === "error")
    readonly property int busy: count(s => s.status === "running")
    readonly property int said: count(s => s.kind === "said")
    readonly property int others: steps.length - thoughts - commands - said
    readonly property real total: steps.length ? (live ? Hub.now : Math.max(...steps.map(s => s.endedAt || s.startedAt))) - Math.min(...steps.map(s => s.startedAt)) : 0

    component Pre: Rectangle {
        id: pre
        property string text
        property bool shell: false
        property bool bad: false
        property color fg: Theme.fg
        width: parent ? parent.width - 32 : 0
        x: 26
        height: Math.min(260, t.implicitHeight + 12)
        radius: 4
        color: Theme.input
        border.color: bad ? Theme.fade(Theme.danger, 0.5) : Theme.line
        Flickable {
            anchors.fill: parent
            anchors.margins: 1
            contentHeight: t.implicitHeight + 10
            boundsBehavior: Flickable.StopAtBounds
            interactive: contentHeight > height
            clip: true
            ScrollBar.vertical: Bar {}
            T {
                visible: pre.shell
                x: 7
                y: 5
                text: "$"
                color: Theme.ok
                font.family: Theme.mono
                font.pixelSize: Theme.px(12)
            }
            Rich {
                id: t
                rich: false
                x: pre.shell ? 21 : 7
                y: 5
                width: pre.width - x - 12
                wrapMode: TextEdit.WrapAnywhere
                text: pre.text
                color: pre.fg
                font.family: Theme.mono
                font.pixelSize: Theme.px(12)
            }
        }
    }

    AbstractButton {
        id: sum
        width: root.width
        implicitHeight: Theme.px(20)
        Accessible.name: "Steps: " + line.text
        HoverHandler { cursorShape: Qt.PointingHandCursor }
        onClicked: {
            Hub.openSteps[root.key] = !root.open
            root.forced = !root.open
        }
        contentItem: RowLayout {
            spacing: 6
            Icon {
                name: "right"
                size: Theme.px(12)
                color: Theme.fgMuted
                rotation: root.open ? 90 : 0
                Behavior on rotation { NumberAnimation { duration: Theme.fast } }
            }
            T {
                id: line
                text: [[root.said, "message"], [root.thoughts, "thought"], [root.commands, "command"], [root.others, "step"]].filter(x => x[0]).map(x => Hub.plural(x[0], x[1])).join(" · ")
                color: sum.hovered ? Theme.fg2 : Theme.fgMuted
                font.pixelSize: Theme.xs
            }
            Badge { visible: root.renders > 0; text: Hub.plural(root.renders, "render"); tone: "warn" }
            Badge { visible: root.failed > 0; text: root.failed + " failed"; tone: "err" }
            // background work goes on after the agent moved on, when this group is closed
            Badge { visible: !root.live && root.busy > 0; text: root.busy + " running"; tone: "ok" }
            Item { Layout.fillWidth: true }
            T {
                text: Hub.elapsed(root.total)
                color: Theme.fgMuted
                font.pixelSize: Theme.xs
            }
        }
    }

    Item {
        visible: root.open
        width: root.width
        height: visible ? Math.min(420, list.height) : 0
        Rectangle {
            width: 1
            height: parent.height
            color: Theme.lineStrong
        }
        Flickable {
            id: flick
            x: 4
            width: parent.width - 4
            height: parent.height
            contentHeight: list.height
            boundsBehavior: Flickable.StopAtBounds
            interactive: contentHeight > height
            clip: true
            ScrollBar.vertical: Bar {}
            // the newest step stays in view while the agent works
            onContentHeightChanged: if (root.live && contentHeight > height) contentY = contentHeight - height
            Column {
                id: list
                width: flick.width
                spacing: 2
                Repeater {
                    model: root.open ? root.steps.length : 0
                    Column {
                        id: item
                        required property int index
                        readonly property var s: root.steps[index] || ({})
                        readonly property bool thought: s.kind === "thought"
                        // a sub-agent's own words, shown as they are
                        readonly property bool said: s.kind === "said"
                        readonly property var progress: s.status === "running" && s.progress ? s.progress : null
                        readonly property bool more: !said && !!(s.input || s.output)
                        property bool open: !!Hub.openSteps[s.id]
                        width: list.width
                        spacing: 4
                        AbstractButton {
                            id: head
                            width: parent.width
                            implicitHeight: Math.max(20, texts.implicitHeight + 4)
                            enabled: item.more
                            Accessible.name: item.s.label || ""
                            HoverHandler { cursorShape: item.more ? Qt.PointingHandCursor : Qt.ArrowCursor }
                            onClicked: {
                                item.open = !item.open
                                Hub.openSteps[item.s.id] = item.open
                            }
                            background: Rectangle {
                                radius: 3
                                color: head.hovered && item.more ? Theme.muted : "transparent"
                            }
                            contentItem: Item {
                                Item {
                                    x: 6
                                    y: 2
                                    width: 14
                                    height: 16
                                    Spinner { visible: item.s.status === "running"; anchors.centerIn: parent }
                                    Icon { visible: item.s.status === "error"; name: "x"; size: Theme.px(12); color: Theme.danger; anchors.centerIn: parent }
                                    Icon { visible: item.s.status === "done" && !item.thought && !item.said; name: "check"; size: Theme.px(12); color: Theme.ok; anchors.centerIn: parent }
                                    Rectangle { visible: item.s.status === "done" && (item.thought || item.said); width: 5; height: 5; radius: 3; color: item.said ? Theme.agentTone : Theme.relay; anchors.centerIn: parent }
                                }
                                Column {
                                    id: texts
                                    x: 26
                                    y: 2
                                    width: parent.width - 32 - dur.width - 6
                                    T {
                                        width: parent.width
                                        text: item.said ? item.s.input || "" : (item.s.label || "") + (item.said ? "" : item.s.background ? (item.s.status === "running" ? " · in the background" : " · ran in the background") : "")
                                        wrapMode: Text.Wrap
                                        font.pixelSize: Theme.xs
                                        font.italic: item.thought
                                        color: item.said ? Theme.fg2 : item.thought ? Theme.fgMuted : item.s.kind === "render" ? "#ffd18a" : item.s.status === "running" ? Theme.fg : Theme.fg2
                                    }
                                    T {
                                        visible: !item.open && !item.said && text !== ""
                                        width: parent.width
                                        text: (item.thought ? item.s.input : item.s.detail) || ""
                                        wrapMode: Text.Wrap
                                        maximumLineCount: 2
                                        elide: Text.ElideRight
                                        font.pixelSize: item.thought ? Theme.xs : Theme.px(11)
                                        font.family: item.thought ? Theme.sans : Theme.mono
                                        color: Theme.fgMuted
                                    }
                                    // how far a render (or anything that says so) got
                                    Item {
                                        visible: !!item.progress
                                        width: parent.width
                                        height: visible ? 16 : 0
                                        readonly property var v: item.progress && item.progress.value !== undefined && item.progress.value !== null ? item.progress.value : -1
                                        Rectangle {
                                            visible: parent.v >= 0
                                            y: 5
                                            width: Math.min(160, parent.width * 0.4)
                                            height: 4
                                            radius: 2
                                            color: Theme.muted
                                            Rectangle { width: parent.width * Math.max(0, Math.min(1, parent.parent.v)); height: 4; radius: 2; color: item.s.kind === "render" ? Theme.warn : Theme.info }
                                        }
                                        T {
                                            x: parent.v >= 0 ? Math.min(160, parent.width * 0.4) + 8 : 0
                                            width: parent.width - x
                                            text: item.progress ? (parent.v >= 0 ? Math.round(parent.v * 100) + "%" : "") + (item.progress.text ? (parent.v >= 0 ? " · " : "") + item.progress.text : "") : ""
                                            elide: Text.ElideRight
                                            font.pixelSize: Theme.px(11)
                                            color: Theme.fg2
                                        }
                                    }
                                }
                                T {
                                    id: dur
                                    anchors.right: parent.right
                                    anchors.rightMargin: 8
                                    y: 2
                                    text: item.thought || item.said ? "" : Hub.elapsed((item.s.endedAt || Hub.now) - item.s.startedAt)
                                    font.pixelSize: Theme.xs
                                    color: Theme.fgMuted
                                }
                            }
                        }
                        Rich {
                            visible: item.open && item.thought
                            rich: false
                            x: 26
                            width: parent.width - 32
                            text: item.thought ? item.s.input || "" : ""
                            color: Theme.fg2
                            font.pixelSize: Theme.xs
                        }
                        Pre {
                            visible: item.open && !item.thought && !!item.s.input
                            text: visible ? item.s.input : ""
                            shell: item.s.kind === "command" || (item.s.kind === "render" && !(item.s.input || "").startsWith("{"))
                        }
                        Pre {
                            visible: item.open && !item.thought && !!item.s.output
                            text: visible ? item.s.output : ""
                            fg: Theme.fg2
                            bad: item.s.status === "error"
                        }
                        T {
                            visible: item.open && !item.thought && !item.s.output && item.s.status !== "running"
                            x: 26
                            text: "No output"
                            font.pixelSize: Theme.xs
                            color: Theme.fgMuted
                        }
                    }
                }
            }
        }
    }
}
