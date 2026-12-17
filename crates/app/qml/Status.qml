import QtQuick
import AgentHub

// Coloured dot and text. Tones: ok, busy, limit, off, idle.
Row {
    id: root
    property string tone
    property string text
    property color color: tone === "limit" ? Theme.warn : Theme.fg2
    spacing: 6
    Rectangle {
        id: dot
        width: 8
        height: 8
        radius: 4
        anchors.verticalCenter: parent.verticalCenter
        color: ({ ok: Theme.ok, busy: Theme.info, limit: Theme.warn, off: Theme.danger })[root.tone] || Theme.fgMuted
        SequentialAnimation on opacity {
            running: root.tone === "busy" && root.visible
            loops: Animation.Infinite
            onRunningChanged: if (!running) dot.opacity = 1
            NumberAnimation { to: 0.35; duration: 600 }
            NumberAnimation { to: 1; duration: 600 }
        }
    }
    T {
        text: root.text
        font.pixelSize: Theme.xs
        color: root.color
        anchors.verticalCenter: parent.verticalCenter
    }
}
