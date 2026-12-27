import QtQuick
import QtQuick.Controls.Basic
import QtQuick.Layouts
import AgentHub

// Tab of an agent's chat or of a background task.
AbstractButton {
    id: root
    property string agentId
    readonly property var a: Hub.agents[agentId] || ({ name: "" })
    readonly property bool on: agentId === Hub.current
    readonly property int waiting: a.queue ? a.queue.length : 0
    height: Theme.px(32)
    width: Math.min(240, row.implicitWidth + 24)
    text: a.task || a.name
    Accessible.role: Accessible.PageTab
    Accessible.name: (a.task ? "Background task: " : "") + text
    HoverHandler { cursorShape: Qt.PointingHandCursor }
    onClicked: Hub.show(agentId)
    ToolTip.visible: hovered && !!a.task
    ToolTip.text: "Background task of " + a.name + ": " + (a.task || "")
    ToolTip.delay: 600
    background: Rectangle {
        color: root.on ? Theme.bg : root.hovered ? Theme.muted : "transparent"
        border.width: root.visualFocus ? 2 : 0
        border.color: Theme.ring
        Rectangle { visible: root.on; width: parent.width; height: 2; color: root.a.task ? Theme.agentTone : Theme.select }
    }
    contentItem: Item {
        RowLayout {
            id: row
            anchors.centerIn: parent
            width: Math.min(implicitWidth, root.width - 24)
            spacing: 6
            Spinner { visible: !!root.a.busy }
            Icon { visible: !root.a.busy && !!root.a.task; name: root.a.failed ? "alert" : "check"; size: Theme.px(13); color: root.a.failed ? Theme.danger : Theme.ok }
            T { text: root.text; elide: Text.ElideRight; Layout.fillWidth: true; font.pixelSize: Theme.sm; font.weight: Font.Medium; color: root.on ? Theme.fg : Theme.fg2 }
            T { visible: root.waiting > 0; text: "+" + root.waiting; font.pixelSize: Theme.px(11); color: Theme.warn }
        }
    }
}
