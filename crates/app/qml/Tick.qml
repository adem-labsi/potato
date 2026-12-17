import QtQuick
import AgentHub

// The box of a check box.
Rectangle {
    property bool on: false
    width: 16
    height: 16
    radius: 3
    color: on ? Theme.select : Theme.input
    border.color: on ? Theme.select : Theme.fgMuted
    Icon {
        visible: parent.on
        anchors.centerIn: parent
        name: "check"
        size: 12
        color: "#ffffff"
    }
}
