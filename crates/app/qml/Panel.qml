import QtQuick
import QtQuick.Layouts
import AgentHub

// Tab strip over a body.
Rectangle {
    id: root
    property string title
    property alias strip: stripRow.data
    default property alias body: bodyItem.data
    property alias bodyItem: bodyItem
    color: Theme.surface
    border.color: Theme.line
    implicitHeight: bodyItem.childrenRect.height + 32
    Rectangle {
        id: head
        x: 1
        y: 1
        width: parent.width - 2
        height: 30
        color: Theme.strip
        RowLayout {
            id: stripRow
            anchors.fill: parent
            anchors.rightMargin: 4
            spacing: 2
            Tab {
                visible: root.title !== ""
                text: root.title
                fixed: true
                Layout.fillHeight: true
            }
        }
    }
    Item {
        id: bodyItem
        x: 1
        y: 31
        width: parent.width - 2
        height: parent.height - 32
        clip: true
    }
}
