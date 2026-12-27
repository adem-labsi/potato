import QtQuick
import AgentHub

// Two letters on a colour: people and services without a picture.
Rectangle {
    id: root
    property string text
    property bool service: false
    width: Theme.px(32)
    height: Theme.px(32)
    radius: service ? 4 : width / 2
    gradient: service ? blue : null
    Gradient {
        id: blue
        GradientStop { position: 0; color: Theme.accent }
        GradientStop { position: 1; color: "#7a5af5" }
    }
    T {
        anchors.centerIn: parent
        text: root.text
        font.pixelSize: Theme.px(12)
        font.weight: Font.Bold
        color: "#ffffff"
    }
}
