import QtQuick
import QtQuick.Controls.Basic
import AgentHub

// Questions an agent asks: options and a free answer each.
Rectangle {
    id: root
    property var m
    property string agentId
    readonly property var agent: Hub.agents[agentId] || ({})
    /// still answerable: the agent is done and nothing was sent since
    readonly property bool open: !m.pending && !m.answered && !agent.busy && m.id === agent.lastId
    property bool sending: false
    /// answers being written; kept by the hub object so scrolling away doesn't lose them
    property var draft: Hub.openSteps["ask:" + m.id] || ({ picked: {}, typed: {} })
    readonly property var questions: m.questions || []
    readonly property bool ready: questions.every((q, i) => answerOf(i))

    function answerOf(i) { return [...(draft.picked[i] || []), (draft.typed[i] || "").trim()].filter(x => x).join(", ") }
    function change(f) {
        const d = JSON.parse(JSON.stringify(draft))
        f(d)
        Hub.openSteps["ask:" + m.id] = d
        draft = d
    }
    function pick(i, label, multi) {
        change(d => {
            const have = d.picked[i] || [], on = have.includes(label)
            if (multi) {
                d.picked[i] = on ? have.filter(x => x !== label) : [...have, label]
            } else {
                d.picked[i] = on ? [] : [label]
                d.typed[i] = ""
            }
        })
    }
    function submit() {
        if (!ready || sending || !open)
            return
        sending = true
        Hub.act({ action: "answer", id: agentId, messageId: m.id, answers: questions.map((q, i) => answerOf(i)) }, () => sending = false)
    }

    implicitHeight: col.height + 24
    radius: 5
    color: Theme.surface
    border.color: open ? Theme.select : Theme.lineStrong

    Column {
        id: col
        x: 12
        y: 12
        width: parent.width - 24
        spacing: 12
        Repeater {
            model: root.questions.length
            Column {
                id: q
                required property int index
                readonly property var d: root.questions[index]
                width: col.width
                spacing: 6
                Badge { visible: !!q.d.header; text: q.d.header || "" }
                T {
                    width: parent.width
                    text: q.d.question
                    wrapMode: Text.Wrap
                    font.weight: Font.DemiBold
                }
                Column {
                    width: parent.width
                    spacing: 4
                    Repeater {
                        model: q.d.options
                        AbstractButton {
                            id: opt
                            required property var modelData
                            text: modelData.label
                            readonly property bool on: (root.draft.picked[q.index] || []).includes(modelData.label)
                            width: parent.width
                            implicitHeight: words.height + 14
                            enabled: root.open && !root.sending
                            opacity: enabled ? 1 : 0.7
                            Accessible.role: q.d.multi ? Accessible.CheckBox : Accessible.RadioButton
                            Accessible.name: modelData.label
                            Accessible.checked: on
                            HoverHandler { cursorShape: opt.enabled ? Qt.PointingHandCursor : Qt.ArrowCursor }
                            onClicked: root.pick(q.index, modelData.label, q.d.multi)
                            background: Rectangle {
                                radius: 4
                                color: opt.on ? Theme.mix(Theme.select, Theme.card, 0.18) : opt.hovered ? Theme.muted : Theme.card
                                border.color: opt.on || opt.visualFocus ? Theme.select : Theme.lineStrong
                            }
                            contentItem: Item {
                                Rectangle {
                                    x: 10
                                    y: 7 + Math.max(0, (Theme.px(18) - height) / 2)
                                    width: Theme.px(15)
                                    height: Theme.px(15)
                                    radius: q.d.multi ? 3 : height / 2
                                    color: opt.on ? Theme.select : "transparent"
                                    border.color: opt.on ? Theme.select : Theme.fgMuted
                                    Icon { visible: opt.on; name: "check"; size: Theme.px(11); color: Theme.accentText; anchors.centerIn: parent }
                                }
                                Column {
                                    id: words
                                    x: 18 + Theme.px(15)
                                    y: 7
                                    width: parent.width - 28 - Theme.px(15)
                                    T { width: parent.width; text: opt.modelData.label; wrapMode: Text.Wrap; font.weight: Font.Medium }
                                    T { visible: text !== ""; width: parent.width; text: opt.modelData.description || ""; wrapMode: Text.Wrap; font.pixelSize: Theme.xs; color: Theme.fgMuted }
                                }
                            }
                        }
                    }
                }
                Input {
                    visible: root.open
                    width: parent.width
                    placeholderText: q.d.options.length ? "Or type your own answer…" : "Type your answer…"
                    Component.onCompleted: text = root.draft.typed[q.index] || ""
                    // picking an option clears the typed answer
                    readonly property string kept: root.draft.typed[q.index] || ""
                    onKeptChanged: if (text !== kept) text = kept
                    onEdited: root.change(d => {
                        d.typed[q.index] = text
                        if (!q.d.multi && text.trim())
                            d.picked[q.index] = []
                    })
                    onAccepted: root.submit()
                }
            }
        }
        Btn {
            visible: root.open
            primary: true
            small: true
            iconName: "send"
            text: root.questions.length > 1 ? "Send answers" : "Send answer"
            enabled: root.ready && !root.sending
            onClicked: root.submit()
        }
        T {
            visible: !root.open
            text: root.m.answered ? "Answered" : root.m.pending || root.agent.busy ? "You can answer as soon as the agent finishes this turn…" : "Not answered here"
            font.pixelSize: Theme.xs
            color: Theme.fgMuted
        }
    }
}
