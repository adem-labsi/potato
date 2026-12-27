import QtQuick
import QtQuick.Controls.Basic
import AgentHub

// Flat grey button; `primary` is the blue pill for the main action.
AbstractButton {
    id: root
    property string iconName
    property string image
    property real iconSize: Theme.px(small ? 14 : 16)
    property bool primary: false
    property bool ghost: false
    property bool danger: false
    property bool solidDanger: false
    property bool small: false
    property bool pill: primary || solidDanger
    property string tip: iconOnly ? text : ""
    property bool iconOnly: false
    property color fg: primary ? Theme.accentText : solidDanger ? "#ffffff" : danger ? "#ff9b94" : ghost && !hovered ? Theme.fg2 : Theme.fg

    implicitHeight: Theme.px(small ? 24 : 28)
    implicitWidth: iconOnly ? implicitHeight : row.implicitWidth + (pill ? 28 : 20)
    opacity: enabled ? 1 : 0.45
    scale: down ? 0.97 : 1
    focusPolicy: Qt.StrongFocus
    Accessible.role: Accessible.Button
    Accessible.name: text || tip
    Keys.onReturnPressed: click()
    Keys.onEnterPressed: click()
    Behavior on scale { NumberAnimation { duration: 120 } }
    HoverHandler { cursorShape: root.enabled ? Qt.PointingHandCursor : Qt.ArrowCursor }

    ToolTip.visible: hovered && tip !== ""
    ToolTip.text: tip
    ToolTip.delay: 600

    background: Rectangle {
        radius: root.pill ? height / 2 : 4
        color: root.solidDanger ? (root.hovered ? "#f06a62" : Theme.danger)
             : root.primary ? (root.hovered ? Theme.accentHover : Theme.accent)
             : root.hovered && root.enabled ? Theme.muted : root.ghost ? "transparent" : Theme.card
        border.width: root.ghost || root.pill ? 0 : 1
        border.color: Theme.lineStrong
        Behavior on color { ColorAnimation { duration: Theme.fast } }
        Rectangle {
            visible: root.visualFocus
            anchors.fill: parent
            anchors.margins: -2
            radius: parent.radius + 2
            color: "transparent"
            border.width: 2
            border.color: Theme.ring
        }
    }
    contentItem: Item {
        Row {
            id: row
            anchors.centerIn: parent
            spacing: 6
            Image {
                visible: root.image !== ""
                source: root.image
                width: 14
                height: 14
                sourceSize: Qt.size(28, 28)
                anchors.verticalCenter: parent.verticalCenter
            }
            Icon {
                visible: root.iconName !== ""
                name: root.iconName
                size: root.iconSize
                color: root.fg
                anchors.verticalCenter: parent.verticalCenter
            }
            T {
                visible: !root.iconOnly && root.text !== ""
                text: root.text
                color: root.fg
                font.pixelSize: root.small ? Theme.xs : Theme.sm
                font.weight: root.pill ? Font.DemiBold : Font.Medium
                anchors.verticalCenter: parent.verticalCenter
            }
        }
    }
}
