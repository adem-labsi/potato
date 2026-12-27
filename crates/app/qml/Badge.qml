import QtQuick
import AgentHub

Rectangle {
    id: root
    property string text
    property string tone // accent, ok, warn, err
    implicitHeight: Theme.px(18)
    implicitWidth: t.implicitWidth + 14
    radius: 9
    color: tone === "accent" ? Theme.accent : "transparent"
    border.color: tone === "accent" ? Theme.accent : tone === "ok" ? Theme.fade(Theme.ok, 0.6) : tone === "warn" ? Theme.fade(Theme.warn, 0.6) : tone === "err" ? Theme.fade(Theme.danger, 0.6) : Theme.lineStrong
    T {
        id: t
        anchors.centerIn: parent
        text: root.text
        font.pixelSize: Theme.px(11)
        font.weight: Font.DemiBold
        color: root.tone === "accent" ? Theme.accentText : root.tone === "ok" ? "#9ff0c9" : root.tone === "warn" ? "#ffd18a" : root.tone === "err" ? "#ffb1ab" : Theme.fg2
    }
}
