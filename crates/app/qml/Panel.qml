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
    /// the height of the tab strip, which grows with the text size
    readonly property int headHeight: head.height + 2
    implicitHeight: bodyItem.childrenRect.height + headHeight
    Rectangle {
        id: head
        x: 1
        y: 1
        width: parent.width - 2
        height: Theme.px(30)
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
        y: head.height + 1
        width: parent.width - 2
        height: parent.height - root.headHeight
        clip: true
    }
}
