import QtQuick
import QtQuick.Controls.Basic
import QtQuick.Layouts
import AgentHub

// Beside a chat: the agent's to-do list, what runs for it (sub-agents, background commands, renders, the
// programs they started, with a picture of the frame a render or encode is at) and what finished lately.
// A click opens one: a sub-agent's chat or a command's output.
Rectangle {
    id: root
    property string agentId
    readonly property var a: Hub.agents[agentId] || ({})
    readonly property var todos: a.todos || []
    readonly property var work: a.work || []
    readonly property var procs: a.procs || []
    readonly property var running: work.filter(w => w.status === "running")
    readonly property var recent: work.filter(w => w.status !== "running").reverse()
    readonly property int doneTodos: todos.filter(t => t.status === "completed").length
    /// the step shown whole, "" for the overview
    property string openId: ""
    onAgentIdChanged: openId = ""
    color: Theme.surface

    function iconOf(w) { return w.kind === "agent" ? "bot" : w.kind === "render" ? "film" : "play" }
    function stop(w) { Hub.act({ action: "stopStep", id: root.agentId, step: w.id }) }

    Rectangle { width: 1; height: parent.height; color: Theme.line; z: 1 }

    component Section: RowLayout {
        property string title
        property string count: ""
        Layout.fillWidth: true
        Layout.topMargin: 6
        spacing: 6
        T { text: parent.title; font.pixelSize: Theme.px(11); font.weight: Font.DemiBold; color: Theme.fgMuted; font.capitalization: Font.AllUppercase }
        T { text: parent.count; font.pixelSize: Theme.px(11); color: Theme.fgMuted }
        Item { Layout.fillWidth: true }
    }
    component Meter: Item {
        property real value: 0
        property color tone: Theme.info
        implicitHeight: 4
        Rectangle { anchors.fill: parent; radius: 2; color: Theme.muted }
        Rectangle {
            width: parent.width * Math.max(0, Math.min(1, parent.value))
            height: parent.height
            radius: 2
            color: parent.tone
            Behavior on width { NumberAnimation { duration: 300 } }
        }
    }
    // one sub-agent, command or render
    component WorkCard: AbstractButton {
        id: card
        property var w: ({})
        readonly property bool live: w.status === "running"
        readonly property bool failed: w.status === "error"
        readonly property var p: w.progress || null
        Layout.fillWidth: true
        implicitHeight: col.implicitHeight + 14
        HoverHandler { cursorShape: Qt.PointingHandCursor }
        onClicked: root.openId = w.id
        Accessible.name: w.kind === "agent" ? (w.detail || w.label || "Sub-agent") : (w.label || "")
        background: Rectangle {
            radius: 5
            color: card.hovered ? Theme.raised : Theme.card
            border.color: card.failed ? Theme.fade(Theme.danger, 0.5) : card.live ? Theme.lineStrong : Theme.line
        }
        contentItem: Item {
            ColumnLayout {
                id: col
                x: 10
                y: 7
                width: parent.width - 20
                spacing: 4
                RowLayout {
                    Layout.fillWidth: true
                    spacing: 6
                    Item {
                        implicitWidth: 14
                        implicitHeight: 14
                        Spinner { visible: card.live; anchors.centerIn: parent }
                        Icon {
                            visible: !card.live
                            anchors.centerIn: parent
                            name: card.failed ? "x" : "check"
                            size: Theme.px(12)
                            color: card.failed ? Theme.danger : Theme.ok
                        }
                    }
                    Icon { name: root.iconOf(card.w); size: Theme.px(12); color: card.w.kind === "agent" ? Theme.agentTone : card.w.kind === "render" ? Theme.warn : Theme.fg2 }
                    T {
                        Layout.fillWidth: true
                        text: card.w.kind === "agent" ? (card.w.detail || card.w.label || "Sub-agent") : (card.w.label || "")
                        elide: Text.ElideRight
                        font.pixelSize: Theme.xs
                        font.weight: Font.DemiBold
                    }
                    T {
                        text: Hub.elapsed((card.w.endedAt || Hub.now) - card.w.startedAt)
                        font.pixelSize: Theme.px(11)
                        color: Theme.fgMuted
                    }
                    Btn {
                        visible: card.live
                        small: true
                        ghost: true
                        iconOnly: true
                        iconName: "stop"
                        text: "Stop this one (the rest goes on)"
                        implicitWidth: 22
                        implicitHeight: Theme.px(20)
                        onClicked: root.stop(card.w)
                    }
                }
                // a command's text, or what a sub-agent is doing now
                T {
                    Layout.fillWidth: true
                    visible: text !== ""
                    text: card.w.kind === "agent" ? (card.w.doing || "") : (card.w.detail || "")
                    elide: Text.ElideRight
                    maximumLineCount: 2
                    wrapMode: Text.Wrap
                    font.pixelSize: Theme.px(11)
                    font.family: card.w.kind === "agent" ? Theme.sans : Theme.mono
                    color: Theme.fgMuted
                }
                Meter {
                    Layout.fillWidth: true
                    visible: card.live && !!card.p && card.p.value !== undefined && card.p.value !== null
                    value: card.p ? card.p.value || 0 : 0
                    tone: card.w.kind === "render" ? Theme.warn : Theme.info
                }
                T {
                    Layout.fillWidth: true
                    visible: card.live && !!card.p && !!card.p.text
                    text: card.p ? card.p.text || "" : ""
                    elide: Text.ElideRight
                    font.pixelSize: Theme.px(11)
                    color: Theme.fg2
                }
                // the last lines a background command wrote
                T {
                    Layout.fillWidth: true
                    visible: card.live && card.w.kind !== "agent" && text !== ""
                    text: (card.w.tail || "").trim().split("\n").slice(-2).join("\n")
                    elide: Text.ElideLeft
                    maximumLineCount: 2
                    wrapMode: Text.WrapAnywhere
                    font.pixelSize: Theme.px(11)
                    font.family: Theme.mono
                    color: Theme.fgMuted
                }
                T {
                    visible: card.w.kind === "agent" && card.w.steps > 0
                    text: Hub.plural(card.w.steps, "step") + (card.w.background ? " · in the background" : "")
                    font.pixelSize: Theme.px(11)
                    color: Theme.fgMuted
                }
                T {
                    visible: card.w.kind !== "agent" && card.w.background
                    text: card.live ? "In the background" : "Ran in the background"
                    font.pixelSize: Theme.px(11)
                    color: Theme.fgMuted
                }
            }
        }
    }

    ColumnLayout {
        anchors.fill: parent
        anchors.leftMargin: 1
        spacing: 0
        Rectangle {
            Layout.fillWidth: true
            implicitHeight: Theme.px(30)
            color: Theme.strip
            RowLayout {
                anchors.fill: parent
                anchors.leftMargin: 6
                anchors.rightMargin: 6
                spacing: 4
                Btn {
                    visible: root.openId !== ""
                    small: true
                    ghost: true
                    iconOnly: true
                    iconName: "left"
                    text: "Back"
                    onClicked: root.openId = ""
                }
                Tab { text: "Activity"; fixed: true }
                Badge { visible: root.running.length > 0; text: root.running.length + " running"; tone: "ok" }
                Item { Layout.fillWidth: true }
                Btn {
                    visible: root.openId === "" && (root.running.length > 0 || !!root.a.busy)
                    small: true
                    ghost: true
                    danger: true
                    iconName: "stop"
                    text: "Stop all"
                    tip: "Stop " + (root.a.name || "the agent") + " and everything it runs: sub-agents, background commands and renders"
                    onClicked: Hub.confirm("Stop " + (root.a.name || "the agent") + " and everything it runs in the background?", "Stop all", () => Hub.act({ action: "stopAll", id: root.agentId }), true)
                }
                Btn {
                    small: true
                    ghost: true
                    iconOnly: true
                    iconName: "x"
                    text: "Hide the activity panel"
                    onClicked: Hub.activity = false
                }
            }
        }

        // ---- the overview
        Flickable {
            id: over
            visible: root.openId === ""
            Layout.fillWidth: true
            Layout.fillHeight: true
            contentHeight: body.implicitHeight + 24
            boundsBehavior: Flickable.StopAtBounds
            clip: true
            ScrollBar.vertical: Bar {}
            ColumnLayout {
                id: body
                x: 12
                y: 10
                width: over.width - 24
                spacing: 6

                Section { visible: root.todos.length > 0; title: "To do"; count: root.doneTodos + "/" + root.todos.length }
                Meter {
                    Layout.fillWidth: true
                    visible: root.todos.length > 0
                    value: root.todos.length ? root.doneTodos / root.todos.length : 0
                    tone: Theme.ok
                }
                Repeater {
                    model: root.todos
                    RowLayout {
                        required property var modelData
                        readonly property bool now: modelData.status === "in_progress"
                        readonly property bool done: modelData.status === "completed"
                        Layout.fillWidth: true
                        spacing: 8
                        Item {
                            Layout.alignment: Qt.AlignTop
                            Layout.topMargin: 1
                            implicitWidth: 14
                            implicitHeight: 14
                            Spinner { visible: parent.parent.now; anchors.centerIn: parent }
                            Icon { visible: parent.parent.done; name: "check"; size: Theme.px(12); color: Theme.ok; anchors.centerIn: parent }
                            Rectangle {
                                visible: !parent.parent.now && !parent.parent.done
                                anchors.centerIn: parent
                                width: 10
                                height: 10
                                radius: 5
                                color: "transparent"
                                border.color: Theme.fgMuted
                            }
                        }
                        T {
                            Layout.fillWidth: true
                            text: parent.now && parent.modelData.activeForm ? parent.modelData.activeForm : parent.modelData.content
                            wrapMode: Text.Wrap
                            font.pixelSize: Theme.xs
                            font.weight: parent.now ? Font.DemiBold : Font.Normal
                            font.strikeout: parent.done
                            color: parent.done ? Theme.fgMuted : Theme.fg
                        }
                    }
                }

                Section { visible: root.running.length > 0; title: "Running"; count: String(root.running.length) }
                Repeater {
                    model: root.running
                    WorkCard { required property var modelData; w: modelData }
                }

                Section { visible: root.procs.length > 0; title: "Programs"; count: String(root.procs.length) }
                Repeater {
                    model: root.procs
                    Rectangle {
                        id: pr
                        required property var modelData
                        readonly property var p: modelData.progress || null
                        /// the frame it is at: a new address each time the hub has a new picture
                        readonly property var shot: modelData.preview || null
                        readonly property string shotUrl: shot ? "/api/preview?pid=" + modelData.pid + "&v=" + shot.v : ""
                        Layout.fillWidth: true
                        implicitHeight: pc.implicitHeight + 14
                        radius: 5
                        color: Theme.card
                        border.color: Theme.line
                        ColumnLayout {
                            id: pc
                            x: 10
                            y: 7
                            width: parent.width - 20
                            spacing: 4
                            RowLayout {
                                Layout.fillWidth: true
                                spacing: 6
                                Icon { name: pr.p ? "film" : "settings"; size: Theme.px(12); color: pr.p ? Theme.warn : Theme.fg2 }
                                T { text: pr.modelData.name || ""; font.pixelSize: Theme.xs; font.weight: Font.DemiBold }
                                T {
                                    Layout.fillWidth: true
                                    text: pr.modelData.cpu !== undefined && pr.modelData.cpu !== null ? Math.round(pr.modelData.cpu) + "% CPU" : ""
                                    font.pixelSize: Theme.px(11)
                                    color: Theme.fgMuted
                                }
                                T {
                                    text: pr.modelData.startedAt ? Hub.elapsed(Hub.now - pr.modelData.startedAt) : ""
                                    font.pixelSize: Theme.px(11)
                                    color: Theme.fgMuted
                                }
                            }
                            T {
                                Layout.fillWidth: true
                                text: pr.modelData.command || ""
                                elide: Text.ElideRight
                                font.pixelSize: Theme.px(11)
                                font.family: Theme.mono
                                color: Theme.fgMuted
                            }
                            Meter {
                                Layout.fillWidth: true
                                visible: !!pr.p && pr.p.value !== undefined && pr.p.value !== null
                                value: pr.p ? pr.p.value || 0 : 0
                                tone: Theme.warn
                            }
                            T {
                                Layout.fillWidth: true
                                visible: text !== ""
                                text: pr.p ? (pr.p.value !== undefined && pr.p.value !== null ? Math.round(pr.p.value * 100) + "% · " : "") + (pr.p.text || "") : pr.modelData.text || ""
                                elide: Text.ElideRight
                                font.pixelSize: Theme.px(11)
                                color: Theme.fg2
                            }
                            // the frame being rendered or encoded; the last one stays until the next has loaded
                            Rectangle {
                                id: frame
                                objectName: "renderPreview"
                                visible: !!pr.shot
                                Layout.fillWidth: true
                                Layout.topMargin: 2
                                implicitHeight: Math.round(Math.min(width * (shown.ratio || 0.5625), 320))
                                radius: 4
                                color: Theme.bg
                                border.color: Theme.line
                                clip: true
                                Image {
                                    id: shown
                                    property real ratio: 0
                                    anchors.fill: parent
                                    anchors.margins: 1
                                    fillMode: Image.PreserveAspectFit
                                    asynchronous: true
                                    cache: false
                                    onStatusChanged: if (status === Image.Ready && implicitWidth > 0) ratio = implicitHeight / implicitWidth
                                }
                                Image {
                                    id: next
                                    visible: false
                                    asynchronous: true
                                    cache: false
                                    source: pr.shotUrl ? Hub.media(pr.shotUrl) : ""
                                    onStatusChanged: if (status === Image.Ready) shown.source = source
                                }
                                Spinner { visible: shown.status !== Image.Ready; anchors.centerIn: parent }
                                HoverHandler { id: over2; cursorShape: Qt.PointingHandCursor }
                                TapHandler { onTapped: Hub.viewerAsked([{ url: pr.shotUrl, name: pr.shot.name || pr.modelData.name }], 0) }
                                Rectangle {
                                    visible: over2.hovered
                                    anchors.right: parent.right
                                    anchors.bottom: parent.bottom
                                    anchors.margins: 6
                                    width: Theme.px(22)
                                    height: Theme.px(22)
                                    radius: 4
                                    color: Theme.fade(Theme.bg, 0.7)
                                    Icon { name: "image"; size: Theme.px(12); anchors.centerIn: parent }
                                }
                            }
                            T {
                                Layout.fillWidth: true
                                visible: !!pr.shot && text !== ""
                                text: pr.shot ? pr.shot.name || "" : ""
                                elide: Text.ElideMiddle
                                font.pixelSize: Theme.px(11)
                                color: Theme.fgMuted
                            }
                        }
                    }
                }

                Section { visible: root.recent.length > 0; title: "Finished"; count: String(root.recent.length) }
                Repeater {
                    model: root.recent.slice(0, 12)
                    WorkCard { required property var modelData; w: modelData }
                }

                Column {
                    visible: !root.todos.length && !root.work.length && !root.procs.length
                    Layout.fillWidth: true
                    Layout.topMargin: 30
                    spacing: 8
                    Icon { name: "clock"; size: Theme.px(24); color: Theme.fgMuted; anchors.horizontalCenter: parent.horizontalCenter }
                    T {
                        width: parent.width
                        horizontalAlignment: Text.AlignHCenter
                        wrapMode: Text.Wrap
                        font.pixelSize: Theme.xs
                        color: Theme.fgMuted
                        text: "The agent's to-do list, its sub-agents, background commands and renders show up here while it works."
                    }
                }
            }
        }

        // ---- one item, whole: a sub-agent's chat, or a command's output as it comes
        Flickable {
            id: detail
            visible: root.openId !== ""
            Layout.fillWidth: true
            Layout.fillHeight: true
            readonly property var d: {
                void Hub.now
                void root.a
                const t = root.openId ? Hub.backend.stepDetail(root.agentId, root.openId) : "null"
                return JSON.parse(t || "null")
            }
            readonly property var s: d ? d.step : ({})
            readonly property bool sub: s.kind === "agent"
            readonly property bool live: s.status === "running"
            contentHeight: dc.implicitHeight + 24
            boundsBehavior: Flickable.StopAtBounds
            clip: true
            ScrollBar.vertical: Bar {}
            // follow new output while it runs, unless the user scrolled up
            property bool stick: true
            onMovementEnded: stick = contentY >= contentHeight - height - 40
            onContentHeightChanged: if (live && stick && contentHeight > height) contentY = contentHeight - height
            ColumnLayout {
                id: dc
                x: 12
                y: 10
                width: detail.width - 24
                spacing: 8
                T {
                    visible: !detail.d
                    Layout.fillWidth: true
                    wrapMode: Text.Wrap
                    text: "This is no longer in the chat."
                    color: Theme.fgMuted
                    font.pixelSize: Theme.xs
                }
                RowLayout {
                    visible: !!detail.d
                    Layout.fillWidth: true
                    spacing: 6
                    Spinner { visible: detail.live }
                    Icon { visible: !detail.live; name: detail.s.status === "error" ? "x" : "check"; size: Theme.px(12); color: detail.s.status === "error" ? Theme.danger : Theme.ok }
                    T {
                        Layout.fillWidth: true
                        text: detail.sub ? "Sub-agent" : (detail.s.label || "")
                        font.weight: Font.DemiBold
                        font.pixelSize: Theme.sm
                        color: detail.sub ? Theme.agentTone : Theme.fg
                        elide: Text.ElideRight
                    }
                    T { text: detail.d ? Hub.elapsed((detail.s.endedAt || Hub.now) - detail.s.startedAt) : ""; font.pixelSize: Theme.px(11); color: Theme.fgMuted }
                    Btn {
                        visible: detail.live
                        small: true
                        danger: true
                        ghost: true
                        iconName: "stop"
                        text: "Stop"
                        onClicked: root.stop(detail.s)
                    }
                }
                T {
                    visible: !!detail.d && !!detail.s.detail && detail.s.detail !== detail.s.input
                    Layout.fillWidth: true
                    text: detail.s.detail || ""
                    wrapMode: Text.Wrap
                    font.pixelSize: Theme.xs
                    font.family: detail.sub ? Theme.sans : Theme.mono
                    color: Theme.fg2
                }
                Meter {
                    Layout.fillWidth: true
                    visible: detail.live && !!detail.s.progress && detail.s.progress.value !== undefined && detail.s.progress.value !== null
                    value: detail.s.progress ? detail.s.progress.value || 0 : 0
                    tone: Theme.warn
                }
                T {
                    visible: detail.live && !!detail.s.progress && !!detail.s.progress.text
                    text: detail.s.progress ? detail.s.progress.text || "" : ""
                    font.pixelSize: Theme.px(11)
                    color: Theme.fg2
                }
                // the task the sub-agent was given, or the command that runs
                Section { visible: !!detail.s.input; title: detail.sub ? "Task" : "Command" }
                Rectangle {
                    visible: !!detail.s.input
                    Layout.fillWidth: true
                    implicitHeight: inp.implicitHeight + 12
                    radius: 4
                    color: Theme.input
                    border.color: Theme.line
                    Rich {
                        id: inp
                        rich: false
                        x: 7
                        y: 6
                        width: parent.width - 14
                        wrapMode: TextEdit.Wrap
                        text: detail.s.input || ""
                        font.family: Theme.mono
                        font.pixelSize: Theme.px(12)
                        color: Theme.fg2
                    }
                }
                // what the sub-agent said and did, in order
                Section { visible: detail.sub && (detail.d ? detail.d.steps.length : 0) > 0; title: "Its work"; count: detail.d ? String(detail.d.steps.length) : "" }
                Steps {
                    visible: detail.sub && (detail.d ? detail.d.steps.length : 0) > 0
                    Layout.fillWidth: true
                    b: ({ steps: detail.d ? detail.d.steps : [], live: true })
                }
                Section { visible: !!detail.s.output; title: detail.sub ? "Its answer" : detail.live ? "Output so far" : "Output" }
                Rectangle {
                    visible: !!detail.s.output
                    Layout.fillWidth: true
                    implicitHeight: out.implicitHeight + 12
                    radius: 4
                    color: Theme.input
                    border.color: detail.s.status === "error" ? Theme.fade(Theme.danger, 0.5) : Theme.line
                    Rich {
                        id: out
                        rich: false
                        x: 7
                        y: 6
                        width: parent.width - 14
                        wrapMode: TextEdit.WrapAnywhere
                        text: detail.s.output || ""
                        font.family: detail.sub ? Theme.sans : Theme.mono
                        font.pixelSize: Theme.px(12)
                        color: Theme.fg2
                    }
                }
                T {
                    visible: !!detail.d && !detail.s.output && !detail.sub
                    text: detail.live ? "No output yet." : "No output."
                    font.pixelSize: Theme.xs
                    color: Theme.fgMuted
                }
                Btn {
                    visible: !!detail.d
                    small: true
                    ghost: true
                    iconName: "right"
                    text: "Show in the chat"
                    onClicked: Hub.reveal(root.agentId, detail.d.messageId)
                }
            }
        }
    }
}
