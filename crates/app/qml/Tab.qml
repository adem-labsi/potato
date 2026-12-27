import QtQuick
import QtQuick.Controls.Basic
import AgentHub

AbstractButton {
    id: root
    property bool on: false
    property bool fixed: false
    implicitHeight: Theme.px(30)
    implicitWidth: t.implicitWidth + 24
    enabled: !fixed
    Accessible.role: Accessible.PageTab
    HoverHandler { cursorShape: root.fixed ? Qt.ArrowCursor : Qt.PointingHandCursor }
    background: Rectangle {
        color: root.on || root.fixed ? Theme.tabActive : "transparent"
        border.width: root.visualFocus ? 2 : 0
        border.color: Theme.ring
    }
    contentItem: T {
        id: t
        text: root.text
        font.pixelSize: Theme.sm
        font.weight: Font.Medium
        color: root.on || root.fixed || root.hovered ? Theme.fg : Theme.fg2
        horizontalAlignment: Text.AlignHCenter
        verticalAlignment: Text.AlignVCenter
    }
}
