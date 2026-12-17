import QtQuick
import AgentHub

// Coloured message box: err, ok or warn.
Rectangle {
    id: root
    property string text
    property string tone: "err"
    readonly property color base: tone === "ok" ? Theme.ok : tone === "warn" ? Theme.warn : Theme.danger
    visible: text !== ""
    implicitHeight: t.implicitHeight + 14
    implicitWidth: 200
    radius: 4
    color: Theme.fade(base, 0.16)
    T {
        id: t
        x: 10
        y: 7
        width: parent.width - 20
        text: root.text
        wrapMode: Text.Wrap
        font.pixelSize: Theme.sm
        color: root.tone === "ok" ? "#b8f5d6" : root.tone === "warn" ? "#ffd18a" : "#ffc7c2"
    }
}
