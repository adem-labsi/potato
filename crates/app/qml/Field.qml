import QtQuick
import QtQuick.Layouts
import AgentHub

// Label above a control, help text below.
ColumnLayout {
    id: root
    property string label
    property string help
    property bool bad: false
    default property alias content: slot.data
    spacing: 4
    Layout.fillWidth: true
    T {
        visible: root.label !== ""
        text: root.label
        font.pixelSize: Theme.xs
        font.weight: Font.DemiBold
        color: Theme.fg2
    }
    ColumnLayout {
        id: slot
        spacing: 4
        Layout.fillWidth: true
    }
    T {
        visible: root.help !== ""
        text: root.help
        wrapMode: Text.Wrap
        font.pixelSize: Theme.xs
        color: root.bad ? "#ffb1ab" : Theme.fgMuted
        Layout.fillWidth: true
    }
}
