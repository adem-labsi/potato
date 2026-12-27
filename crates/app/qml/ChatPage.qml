import QtQuick
import QtQuick.Controls.Basic
import QtQuick.Layouts
import AgentHub

// Agents on the left; a tab per agent and background task; the message box below.
RowLayout {
    id: root
    spacing: 0
    readonly property var shown: Hub.split ? Hub.tabs : Hub.tabs.filter(id => id === Hub.current)
    /// side by side: columns on a strip that scrolls sideways (like the niri window manager), each with its own width
    readonly property var sizes: [1 / 3, 1 / 2, 2 / 3, 1]
    property var widths: ({})
    readonly property int gap: 8
    function sizeOf(id) { return widths[id] === undefined ? 1 / 2 : widths[id] }
    function colWidth(id) { return Math.max(340, Math.round((strip.width - 2 * gap) * sizeOf(id) - (sizeOf(id) < 1 ? gap / 2 : 0))) }
    function resize(id, d) {
        const i = sizes.indexOf(sizeOf(id))
        const w = Object.assign({}, widths)
        w[id] = sizes[(i + d + sizes.length) % sizes.length]
        widths = w
        Qt.callLater(reveal)
    }
    function sizeLabel(id) { return ["⅓", "½", "⅔", "Full"][sizes.indexOf(sizeOf(id))] }
    /// focus the column to the left (-1) or right (1)
    function move(d) {
        const i = Hub.tabs.indexOf(Hub.current)
        if (i >= 0 && Hub.tabs[i + d])
            Hub.show(Hub.tabs[i + d])
    }
    /// scrolls just enough to show the focused column whole
    function reveal() {
        if (!Hub.split)
            return
        let x = gap
        for (const id of Hub.tabs) {
            if (id === Hub.current)
                break
            x += colWidth(id) + gap
        }
        const w = colWidth(Hub.current), max = Math.max(0, strip.contentWidth - strip.width)
        let to = strip.contentX
        if (x - gap < to)
            to = x - gap
        else if (x + w + gap > to + strip.width)
            to = x + w + gap - strip.width
        slide.to = Math.max(0, Math.min(max, to))
        slide.restart()
    }
    function scrollBy(dx) {
        slide.stop()
        strip.contentX = Math.max(0, Math.min(Math.max(0, strip.contentWidth - strip.width), strip.contentX + dx))
    }
    Connections {
        target: Hub
        function onCurrentChanged() { Qt.callLater(root.reveal) }
        function onSplitChanged() { Qt.callLater(root.reveal) }
    }
    Shortcut { sequences: ["Ctrl+Alt+Left"]; enabled: Hub.split; onActivated: root.move(-1) }
    Shortcut { sequences: ["Ctrl+Alt+Right"]; enabled: Hub.split; onActivated: root.move(1) }
    Shortcut { sequences: ["Ctrl+Alt+R"]; enabled: Hub.split; onActivated: root.resize(Hub.current, 1) }
    Shortcut { sequences: ["Ctrl+Alt+F"]; enabled: Hub.split; onActivated: { const w = Object.assign({}, root.widths); w[Hub.current] = root.sizeOf(Hub.current) === 1 ? 1 / 2 : 1; root.widths = w; Qt.callLater(root.reveal) } }
    property alias refPicker: composer.refPicker
    property alias composer: composer

    function focusBox() { composer.slash() }

    History { id: past }
    Connections {
        target: Hub
        function onEditAsked(text) { text ? composer.write(text) : composer.focusBox() }
    }

    Rectangle {
        Layout.fillHeight: true
        Layout.preferredWidth: root.width < 820 ? 220 : Math.min(Theme.px(280), Math.max(280, root.width * 0.28))
        color: Theme.surface
        Rectangle { anchors.right: parent.right; width: 1; height: parent.height; color: Theme.line; z: 1 }
        ColumnLayout {
            anchors.fill: parent
            spacing: 0
            Rectangle {
                Layout.fillWidth: true
                implicitHeight: Theme.px(30)
                color: Theme.strip
                Tab { text: "Agents"; fixed: true }
            }
            Flickable {
                id: side
                Layout.fillWidth: true
                Layout.fillHeight: true
                contentHeight: agents.implicitHeight + 24
                boundsBehavior: Flickable.StopAtBounds
                clip: true
                ScrollBar.vertical: Bar {}
                ColumnLayout {
                    id: agents
                    x: 12
                    y: 12
                    width: side.width - 24
                    spacing: 8
                    Rectangle {
                        Layout.fillWidth: true
                        implicitHeight: team.implicitHeight + 16
                        radius: 5
                        color: Hub.teamMode ? Theme.mix(Theme.select, Theme.card, 0.12) : Theme.card
                        border.color: Hub.teamMode ? Theme.select : Theme.lineStrong
                        ColumnLayout {
                            id: team
                            x: 12
                            y: 8
                            width: parent.width - 24
                            spacing: 6
                            Sw {
                                text: "Team mode"
                                bold: true
                                on: Hub.teamMode
                                enabled: Hub.admin
                                onFlip: on => Hub.act({ action: "teamMode", on: on })
                            }
                            T {
                                Layout.fillWidth: true
                                wrapMode: Text.Wrap
                                font.pixelSize: Theme.xs
                                color: Theme.fg2
                                text: Hub.teamMode ? "Every message: the first agent leads, splits the work among all available agents and combines their results." : "Off: messages go to the first available agent, which works alone unless you ask for help."
                            }
                        }
                    }
                    T {
                        Layout.fillWidth: true
                        Layout.topMargin: 4
                        Layout.bottomMargin: 4
                        wrapMode: Text.Wrap
                        font.pixelSize: Theme.xs
                        color: Theme.fgMuted
                        text: "Order sets who leads: the first agent that is enabled, connected and under its limit."
                    }
                    Repeater {
                        model: Hub.order
                        AgentCard {
                            required property string modelData
                            required index
                            agentId: modelData
                            Layout.fillWidth: true
                        }
                    }
                    // more Claude accounts, each with its own limits, working as more agents
                    Btn {
                        visible: Hub.admin
                        Layout.fillWidth: true
                        Layout.topMargin: 2
                        ghost: true
                        iconName: "plus"
                        text: "Add a Claude account"
                        tip: "Another Claude account works as one more agent: in team mode the leader shares work out among all accounts, and when one reaches its limit the next takes over."
                        onClicked: Hub.act({ action: "claudeAccountAdd" }, r => {
                            if (r.error)
                                Hub.notice = r.error
                            else
                                Hub.agentDialog = r.id
                        })
                    }
                }
            }
        }
    }

    ColumnLayout {
        spacing: 0
        Layout.fillWidth: true
        Layout.fillHeight: true
        Rectangle {
            visible: Hub.tabs.length > 1
            Layout.fillWidth: true
            implicitHeight: Theme.px(32)
            color: Theme.strip
            RowLayout {
                anchors.fill: parent
                anchors.rightMargin: 6
                spacing: 0
                ListView {
                    Layout.fillWidth: true
                    Layout.fillHeight: true
                    orientation: ListView.Horizontal
                    clip: true
                    boundsBehavior: Flickable.StopAtBounds
                    model: Hub.tabs
                    delegate: ChatTab {
                        required property string modelData
                        agentId: modelData
                    }
                }
                Btn {
                    small: true
                    ghost: true
                    iconName: "split"
                    text: Hub.split ? "One chat" : "Side by side"
                    tip: Hub.split ? "Show only the selected chat" : "Chats as columns you scroll through sideways: Shift+wheel or a sideways swipe scrolls, Ctrl+Alt+←/→ moves between them, Ctrl+Alt+R changes the width"
                    onClicked: Hub.split = !Hub.split
                }
            }
        }
        Rectangle {
            Layout.fillWidth: true
            Layout.fillHeight: true
            color: Theme.bg
            ChatPane {
                visible: !Hub.split && Hub.tabs.length > 0
                anchors.fill: parent
                agentId: Hub.split ? "" : Hub.current
                onPastChats: past.show(agentId)
            }
            Flickable {
                id: strip
                objectName: "strip"
                visible: Hub.split
                anchors.fill: parent
                contentWidth: lane.width
                contentHeight: height
                flickableDirection: Flickable.HorizontalFlick
                boundsBehavior: Flickable.StopAtBounds
                // dragging would fight text selection; the wheel, a swipe and the keys scroll instead
                interactive: false
                clip: true
                onWidthChanged: Qt.callLater(root.reveal)
                ScrollBar.horizontal: Bar {}
                NumberAnimation { id: slide; target: strip; property: "contentX"; duration: 240; easing.type: Easing.OutCubic }
                Row {
                    id: lane
                    padding: root.gap
                    spacing: root.gap
                    height: strip.height
                    Repeater {
                        model: Hub.split ? Hub.tabs : []
                        ChatPane {
                            required property string modelData
                            agentId: modelData
                            framed: true
                            width: root.colWidth(modelData)
                            height: lane.height - 2 * root.gap
                            sizeLabel: root.sizeLabel(modelData)
                            onResize: d => { Hub.show(modelData); root.resize(modelData, d) }
                            onPastChats: past.show(modelData)
                        }
                    }
                }
            }
            // sideways swipes, and Shift with the wheel, move the strip; the plain wheel still scrolls each chat
            WheelHandler {
                enabled: Hub.split
                orientation: Qt.Horizontal
                acceptedDevices: PointerDevice.Mouse | PointerDevice.TouchPad
                onWheel: e => root.scrollBy(-(e.pixelDelta.x || e.angleDelta.x / 2))
            }
            WheelHandler {
                enabled: Hub.split
                acceptedModifiers: Qt.ShiftModifier
                acceptedDevices: PointerDevice.Mouse | PointerDevice.TouchPad
                onWheel: e => root.scrollBy(-(e.pixelDelta.y || e.angleDelta.y / 2) * 1.5)
            }
            Column {
                visible: Hub.tiles.length === 0
                anchors.centerIn: parent
                spacing: 8
                Icon { name: "bot"; size: Theme.px(32); color: Theme.fgMuted; anchors.horizontalCenter: parent.horizontalCenter }
                T { text: "No agent enabled"; font.pixelSize: Theme.lg; font.weight: Font.DemiBold; anchors.horizontalCenter: parent.horizontalCenter }
                T {
                    width: Theme.px(320)
                    horizontalAlignment: Text.AlignHCenter
                    wrapMode: Text.Wrap
                    color: Theme.fgMuted
                    text: Hub.admin ? "Connect an agent from the list, then switch it on. Enabled agents appear here as tiles." : "An admin needs to connect and enable an agent first."
                }
                Btn {
                    visible: Hub.admin && Hub.order.length > 0
                    anchors.horizontalCenter: parent.horizontalCenter
                    primary: true
                    iconName: "plug"
                    text: Hub.order.length ? "Connect " + Hub.agents[Hub.order[0]].name : ""
                    onClicked: Hub.agentDialog = Hub.order[0]
                }
            }
        }

        Composer {
            id: composer
            Layout.fillWidth: true
            room: root.height
            onPastChats: past.show(Hub.current)
        }
    }

    ActivityPanel {
        visible: Hub.activity && Hub.current !== "" && root.width >= 900
        Layout.fillHeight: true
        Layout.preferredWidth: Math.min(Theme.px(root.width < 1200 ? 280 : 330), Math.max(280, root.width * 0.3))
        agentId: Hub.current
    }
}
