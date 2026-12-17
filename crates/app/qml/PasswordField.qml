import QtQuick
import QtQuick.Controls.Basic
import QtQuick.Layouts
import AgentHub

Field {
    id: root
    property alias text: input.text
    property bool shown: false
    signal accepted()
    function clear() { input.text = ""; shown = false }
    label: "Password"
    bad: input.text !== "" && input.text.length < 4
    help: bad ? "At least 4 characters." : "At least 4 characters. Generate makes a 12-character one you can copy afterwards."
    RowLayout {
        spacing: 4
        Input { id: input; Layout.fillWidth: true; font.family: Theme.mono; echoMode: root.shown ? TextInput.Normal : TextInput.Password; onAccepted: root.accepted() }
        Btn { ghost: true; iconOnly: true; iconName: root.shown ? "eyeoff" : "eye"; text: root.shown ? "Hide password" : "Show password"; onClicked: root.shown = !root.shown }
        Btn { iconName: "refresh"; text: "Generate"; onClicked: { input.text = Hub.backend.password(); root.shown = true } }
    }
}
