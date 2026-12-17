import QtQuick
import QtQuick.Controls.Basic
import AgentHub

ScrollBar {
    id: root
    padding: 2
    minimumSize: 0.06
    visible: size < 1
    contentItem: Rectangle {
        implicitWidth: 6
        implicitHeight: 6
        radius: 3
        color: root.pressed || root.hovered ? "#7a7a7a" : "#565656"
    }
    background: null
}
