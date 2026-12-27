import QtQuick
import QtQuick.Controls.Basic
import AgentHub

// Quiet button that opens a short list upwards: [{ value, label, short?, hint? }].
Btn {
    id: root
    property var options: []
    property string value
    property string name
    signal picked(string value)
    readonly property var current: options.find(o => o.value === value) || null
    small: true
    ghost: true
    text: current ? current.short || current.label : value || name
    tip: name
    Accessible.name: name + ": " + text
    function choose(o) {
        menu.close()
        if (o && o.value !== value)
            picked(o.value)
    }
    onClicked: {
        if (menu.opened)
            return menu.close()
        list.currentIndex = Math.max(0, options.findIndex(o => o.value === value))
        menu.open()
    }
    Popup {
        id: menu
        y: -height - 6
        width: 270
        padding: 4
        focus: true
        closePolicy: Popup.CloseOnEscape | Popup.CloseOnPressOutsideParent
        implicitHeight: Math.min(360, list.contentHeight + 8)
        onOpened: list.forceActiveFocus()
        background: Rectangle { color: Theme.raised; radius: 8; border.color: Theme.dialogLine }
        contentItem: ListView {
            id: list
            clip: true
            model: root.options
            boundsBehavior: Flickable.StopAtBounds
            keyNavigationEnabled: true
            highlightMoveDuration: 0
            Keys.onReturnPressed: root.choose(root.options[currentIndex])
            Keys.onEnterPressed: root.choose(root.options[currentIndex])
            ScrollBar.vertical: Bar {}
            delegate: ItemDelegate {
                id: item
                required property var modelData
                required property int index
                width: ListView.view.width
                height: modelData.hint ? 42 : 30
                text: modelData.label
                Accessible.name: modelData.label
                onHoveredChanged: if (hovered) list.currentIndex = index
                onClicked: root.choose(modelData)
                background: Rectangle { radius: 5; color: item.ListView.isCurrentItem ? Theme.select : "transparent" }
                contentItem: Item {
                    Column {
                        anchors.verticalCenter: parent.verticalCenter
                        width: parent.width - 20
                        T { text: item.modelData.label; font.weight: Font.Medium; font.pixelSize: Theme.sm }
                        T {
                            visible: text !== ""
                            width: parent.width
                            elide: Text.ElideRight
                            text: item.modelData.hint || ""
                            font.pixelSize: Theme.px(11)
                            color: item.ListView.isCurrentItem ? Theme.fg : Theme.fgMuted
                        }
                    }
                    Icon { visible: item.modelData.value === root.value; name: "check"; size: Theme.px(14); anchors.right: parent.right; anchors.verticalCenter: parent.verticalCenter }
                }
            }
        }
    }
}
