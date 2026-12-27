import QtQuick
import AgentHub

// The box of a check box.
Rectangle {
    property bool on: false
    width: Theme.px(16)
    height: Theme.px(16)
    radius: 3
    color: on ? Theme.select : Theme.input
    border.color: on ? Theme.select : Theme.fgMuted
    Icon {
        visible: parent.on
        anchors.centerIn: parent
        name: "check"
        size: Theme.px(12)
        color: Theme.accentText
    }
}
