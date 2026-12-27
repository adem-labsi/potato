import QtQuick
import AgentHub

// A Lucide icon, drawn with the font of the `lucide-icons` package (names: src/icons.rs).
Text {
    property string name
    property real size: Theme.px(16)
    width: size
    height: size
    text: Hub.icons[name] || ""
    color: Theme.fg
    font.family: "lucide"
    font.pixelSize: size
    lineHeight: size
    lineHeightMode: Text.FixedHeight
    horizontalAlignment: Text.AlignHCenter
    verticalAlignment: Text.AlignVCenter
    textFormat: Text.PlainText
    Accessible.ignored: true
}
