import QtQuick
import QtQuick.Controls.Basic
import QtQuick.Layouts
import AgentHub

// Before the hub is there: starting, an error, or the sign-in form.
Item {
    id: root
    property string error: ""
    property bool busy: false
    property bool other: false
    readonly property bool local: /^https?:\/\/(localhost|127\.0\.0\.1)(:|$)/.test(Hub.backend.server)
    function submit() {
        if (busy || !user.text.trim() || !pass.text)
            return
        busy = true
        error = ""
        Hub.later(Hub.backend.login(server.text, user.text.trim(), pass.text), r => {
            busy = false
            pass.text = ""
            if (r.error) {
                error = r.error
                pass.forceActiveFocus()
            }
        })
    }
    Connections {
        target: Hub
        function onStageChanged() { if (Hub.stage === "login") user.forceActiveFocus() }
    }

    Column {
        visible: Hub.stage === "starting"
        anchors.centerIn: parent
        spacing: 14
        Rectangle {
            width: Theme.px(48)
            height: Theme.px(48)
            radius: 11
            color: Theme.accent
            anchors.horizontalCenter: parent.horizontalCenter
            Icon { name: "bot"; size: Theme.px(28); color: "#ffffff"; anchors.centerIn: parent }
        }
        Row {
            spacing: 8
            anchors.horizontalCenter: parent.horizontalCenter
            Spinner { anchors.verticalCenter: parent.verticalCenter }
            T { text: "Starting Agent Hub…"; color: Theme.fg2 }
        }
    }

    Rectangle {
        visible: Hub.stage === "error"
        anchors.centerIn: parent
        width: Math.min(620, parent.width - 32)
        height: problem.implicitHeight + 48
        radius: 6
        color: Theme.card
        border.color: Theme.muted
        ColumnLayout {
            id: problem
            x: 24
            y: 24
            width: parent.width - 48
            spacing: 14
            RowLayout {
                spacing: 8
                Icon { name: "alert"; size: Theme.px(18); color: Theme.danger }
                T { text: "Agent Hub isn't running"; font.pixelSize: Theme.lg; font.weight: Font.DemiBold }
            }
            Rectangle {
                Layout.fillWidth: true
                implicitHeight: Math.min(300, log.implicitHeight + 16)
                radius: 4
                color: Theme.input
                border.color: Theme.line
                Flickable {
                    anchors.fill: parent
                    anchors.margins: 1
                    contentHeight: log.implicitHeight + 14
                    boundsBehavior: Flickable.StopAtBounds
                    clip: true
                    ScrollBar.vertical: Bar {}
                    Rich { id: log; x: 8; y: 7; width: parent.width - 20; rich: false; wrapMode: TextEdit.WrapAnywhere; text: Hub.stageDetail; font.family: Theme.mono; font.pixelSize: Theme.px(12) }
                }
            }
            RowLayout {
                spacing: 8
                Btn { primary: true; iconName: "refresh"; text: "Try again"; onClicked: Hub.backend.start() }
                Btn { text: "Use another server"; onClicked: { root.other = true; Hub.stage = "login" } }
            }
        }
    }

    Rectangle {
        visible: Hub.stage === "login"
        anchors.centerIn: parent
        width: Math.min(340, parent.width - 32)
        height: form.implicitHeight + 48
        radius: 6
        color: Theme.card
        border.color: Theme.muted
        ColumnLayout {
            id: form
            x: 24
            y: 24
            width: parent.width - 48
            spacing: 16
            RowLayout {
                spacing: 8
                Rectangle {
                    implicitWidth: 26
                    implicitHeight: Theme.px(26)
                    radius: 6
                    color: Theme.accent
                    Icon { name: "bot"; size: Theme.px(16); color: "#ffffff"; anchors.centerIn: parent }
                }
                T { text: "Agent Hub"; font.pixelSize: Theme.lg; font.weight: Font.DemiBold }
            }
            Field { label: "Username"; Input { id: user; Layout.fillWidth: true; inputMethodHints: Qt.ImhNoAutoUppercase | Qt.ImhNoPredictiveText; Accessible.name: "Username"; onAccepted: pass.forceActiveFocus() } }
            Field {
                label: "Password"
                Input { id: pass; Layout.fillWidth: true; echoMode: TextInput.Password; bad: root.error !== ""; Accessible.name: "Password"; onAccepted: root.submit() }
                T { visible: root.error !== ""; text: root.error; color: "#ff9b94"; font.pixelSize: Theme.xs; wrapMode: Text.Wrap; Layout.fillWidth: true }
            }
            Field {
                visible: root.other || !root.local
                label: "Server"
                help: "The address of your Agent Hub."
                Input { id: server; Layout.fillWidth: true; text: Hub.backend.server; placeholderText: "http://localhost:4629"; onAccepted: root.submit() }
            }
            Btn { Layout.fillWidth: true; primary: true; enabled: !root.busy && user.text.trim() !== "" && pass.text !== ""; text: root.busy ? "Signing in…" : "Sign in"; onClicked: root.submit() }
            Btn { visible: !root.other && root.local; Layout.alignment: Qt.AlignHCenter; small: true; ghost: true; text: "Use another server"; onClicked: root.other = true }
        }
    }
}
