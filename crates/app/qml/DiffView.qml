import QtQuick
import QtQuick.Controls.Basic
import AgentHub

// A git diff; added and removed lines coloured.
Rectangle {
    id: root
    property string text
    implicitHeight: Math.min(420, edit.implicitHeight + 18)
    radius: 4
    color: Theme.bg
    border.color: Theme.line
    function paint(s) {
        const lines = s.split("\n").slice(0, 4000).map(l => {
            const e = l.replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;")
            const c = /^(\+\+\+|---|diff |index )/.test(l) ? "#9a9a9a" : l[0] === "+" ? "#7ee2b0" : l[0] === "-" ? "#ff9b94" : l[0] === "@" ? "#7992f0" : ""
            return c ? "<font color='" + c + "'>" + e + "</font>" : e
        })
        return "<pre style=\"font-family:'" + Theme.mono + "'\">" + lines.join("\n") + "</pre>"
    }
    Flickable {
        anchors.fill: parent
        anchors.margins: 1
        contentWidth: edit.implicitWidth + 16
        contentHeight: edit.implicitHeight + 16
        boundsBehavior: Flickable.StopAtBounds
        clip: true
        ScrollBar.vertical: Bar {}
        ScrollBar.horizontal: Bar {}
        Rich {
            id: edit
            x: 8
            y: 8
            wrapMode: TextEdit.NoWrap
            text: root.visible ? root.paint(root.text) : ""
            font.family: Theme.mono
            font.pixelSize: Theme.px(11)
        }
    }
}
