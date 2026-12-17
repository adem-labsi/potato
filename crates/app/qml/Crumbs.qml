import QtQuick
import AgentHub

// Clickable folder path.
Flow {
    id: root
    property string base
    property string path
    signal went(string path)
    readonly property var parts: path ? path.split("/") : []
    spacing: 2
    component Crumb: T {
        id: c
        property bool here: false
        signal hit()
        padding: 3
        color: here ? Theme.fg : Theme.accentSoft
        font.family: Theme.mono
        font.pixelSize: Theme.xs
        font.underline: area.containsMouse
        MouseArea {
            id: area
            anchors.fill: parent
            hoverEnabled: true
            cursorShape: Qt.PointingHandCursor
            onClicked: c.hit()
        }
    }
    Crumb { text: root.base; here: root.parts.length === 0; onHit: root.went("") }
    Repeater {
        model: root.parts
        Row {
            id: part
            required property string modelData
            required property int index
            T { text: "/"; color: Theme.fgMuted; padding: 3; font.pixelSize: Theme.xs }
            Crumb {
                text: part.modelData
                here: part.index === root.parts.length - 1
                onHit: root.went(root.parts.slice(0, part.index + 1).join("/"))
            }
        }
    }
}
