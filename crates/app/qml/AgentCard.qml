import QtQuick
import QtQuick.Layouts
import AgentHub

// An agent in the list: order, state, switch, settings.
Rectangle {
    id: root
    property string agentId
    property int index
    readonly property var a: Hub.agents[agentId] || ({ name: "", apps: [] })
    readonly property var s: Hub.status(a)
    readonly property bool leads: agentId === Hub.activeId
    implicitHeight: col.implicitHeight + 24
    radius: 5
    color: Theme.card
    border.color: leads ? Theme.select : Theme.line
    function move(d) {
        const o = Hub.order.slice(), j = index + d
        const x = o[index]
        o[index] = o[j]
        o[j] = x
        Hub.order = o
        Hub.act({ action: "order", order: o })
    }
    Rectangle {
        visible: root.leads
        width: 3
        height: parent.height
        topLeftRadius: 5
        bottomLeftRadius: 5
        color: Theme.select
    }
    ColumnLayout {
        id: col
        x: 12
        y: 12
        width: parent.width - 24
        spacing: 6
        RowLayout {
            spacing: 8
            T {
                text: Hub.ordinal(root.index).toUpperCase()
                font.pixelSize: Theme.px(11)
                font.weight: Font.DemiBold
                font.letterSpacing: 0.6
                color: Theme.accentSoft
            }
            Badge { visible: root.leads; text: "Active"; tone: "accent" }
            Item { Layout.fillWidth: true; implicitHeight: Theme.px(24) }
            Row {
                visible: Hub.admin
                Btn { small: true; ghost: true; iconOnly: true; iconName: "up"; text: "Move " + root.a.name + " up"; enabled: root.index > 0; onClicked: root.move(-1) }
                Btn { small: true; ghost: true; iconOnly: true; iconName: "down"; text: "Move " + root.a.name + " down"; enabled: root.index < Hub.order.length - 1; onClicked: root.move(1) }
            }
        }
        T { text: root.a.name; font.weight: Font.DemiBold }
        T {
            Layout.fillWidth: true
            text: root.a.model || "default model"
            wrapMode: Text.WrapAnywhere
            font.family: Theme.mono
            font.pixelSize: Theme.xs
            color: Theme.fgMuted
        }
        Status { tone: root.s.tone; text: root.s.label }
        RowLayout {
            visible: !!root.a.activity
            spacing: 6
            Spinner {}
            T {
                Layout.fillWidth: true
                text: root.a.activity ? root.a.activity.label : ""
                elide: Text.ElideRight
                font.pixelSize: Theme.xs
                color: Theme.info
            }
        }
        T {
            visible: root.a.apps.length > 0
            Layout.fillWidth: true
            text: Hub.plural(root.a.apps.length, "app") + " · " + root.a.apps.slice(0, 3).map(Hub.appName).join(", ") + (root.a.apps.length > 3 ? "…" : "")
            elide: Text.ElideRight
            font.pixelSize: Theme.xs
            color: Theme.fgMuted
        }
        RowLayout {
            visible: Hub.admin
            Layout.topMargin: 2
            Sw {
                on: !!root.a.enabled
                enabled: !!root.a.connected
                text: root.a.enabled ? "Enabled" : "Disabled"
                onFlip: on => Hub.act({ action: "enable", id: root.agentId, enabled: on })
            }
            Item { Layout.fillWidth: true }
            Btn {
                small: true
                primary: !root.a.connected
                iconName: root.a.connected ? "settings" : "plug"
                text: root.a.connected ? "Settings" : "Connect"
                onClicked: Hub.agentDialog = root.agentId
            }
        }
        Btn {
            visible: Hub.admin && root.s.tone === "limit"
            small: true
            ghost: true
            iconName: "clock"
            text: "Clear limit"
            onClicked: Hub.act({ action: "clearLimit", id: root.agentId })
        }
    }
}
