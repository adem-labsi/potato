import QtQuick
import QtQuick.Controls.Basic
import AgentHub

TextField {
    id: root
    property bool bad: false
    property string iconName
    signal edited()
    implicitHeight: Theme.px(30)
    leftPadding: iconName ? 28 : 9
    rightPadding: 9
    topPadding: 4
    bottomPadding: 4
    color: Theme.fg
    placeholderTextColor: Theme.fgMuted
    selectionColor: Theme.select
    selectedTextColor: Theme.accentText
    selectByMouse: true
    font.family: Theme.sans
    font.pixelSize: Theme.md
    Accessible.name: placeholderText
    onTextEdited: edited()
    background: Rectangle {
        radius: 4
        color: Theme.input
        border.width: root.activeFocus ? 2 : 1
        border.color: root.bad ? Theme.danger : root.activeFocus ? Theme.select : Theme.lineStrong
        Icon {
            visible: root.iconName !== ""
            name: root.iconName
            size: Theme.px(14)
            color: Theme.fgMuted
            x: 8
            anchors.verticalCenter: parent.verticalCenter
        }
    }
}
