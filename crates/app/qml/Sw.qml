import QtQuick
import QtQuick.Controls.Basic
import AgentHub

// Switch that shows `on` and only changes when the hub says so; `flip` asks for the change.
AbstractButton {
    id: root
    property bool on: false
    property string tip
    property bool bold: false
    signal flip(bool on)
    implicitHeight: Theme.px(22)
    implicitWidth: 34 + (text ? 8 + label.implicitWidth : 0)
    opacity: enabled ? 1 : 0.5
    Accessible.role: Accessible.CheckBox
    Accessible.name: text
    Accessible.checked: on
    onClicked: flip(!on)
    HoverHandler { cursorShape: root.enabled ? Qt.PointingHandCursor : Qt.ArrowCursor }
    ToolTip.visible: hovered && tip !== ""
    ToolTip.text: tip
    contentItem: Item {
        Rectangle {
            id: track
            width: 34
            height: 20
            radius: 10
            anchors.verticalCenter: parent.verticalCenter
            color: root.on ? Theme.select : Theme.muted
            border.color: root.visualFocus ? Theme.ring : root.on ? Theme.select : Theme.lineStrong
            border.width: root.visualFocus ? 2 : 1
            Behavior on color { ColorAnimation { duration: Theme.fast } }
            Rectangle {
                width: 14
                height: 14
                radius: 7
                y: 3
                x: root.on ? 17 : 3
                color: root.on ? Theme.accentText : Theme.fg2
                Behavior on x { NumberAnimation { duration: Theme.fast; easing.type: Easing.OutCubic } }
            }
        }
        T {
            id: label
            text: root.text
            font.pixelSize: Theme.sm
            font.weight: root.bold ? Font.DemiBold : Font.Normal
            x: 42
            anchors.verticalCenter: parent.verticalCenter
        }
    }
}
