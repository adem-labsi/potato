import QtQuick
import QtQuick.Controls.Basic
import QtQuick.Layouts
import AgentHub

Flickable {
    id: root
    property string error: ""
    property string done: ""
    property bool busy: false
    contentHeight: col.implicitHeight + 32
    boundsBehavior: Flickable.StopAtBounds
    function submit() {
        if (!button.enabled)
            return
        busy = true
        error = done = ""
        Hub.request("POST", "/api/account/password", { current: cur.text, next: next.text, confirm: again.text }, r => {
            busy = false
            if (r.error) {
                error = r.error
            } else {
                done = typeof r.ok === "string" ? r.ok : "Password changed."
                cur.text = next.text = again.text = ""
            }
        })
    }
    ColumnLayout {
        id: col
        x: 16
        y: 16
        width: Math.min(Theme.px(448), root.width - 32)
        spacing: 12
        T { text: "Account and settings"; font.pixelSize: Theme.lg; font.weight: Font.DemiBold }
        T {
            Layout.fillWidth: true
            wrapMode: Text.Wrap
            color: Theme.fg2
            textFormat: Text.StyledText
            text: "Signed in as <b>" + Hub.me.username + "</b> (" + Hub.me.role + "). Your private folder is <font face='" + Theme.mono + "'>/users/" + Hub.me.username + "</font>."
        }
        Panel {
            objectName: "appearance"
            title: "Appearance"
            Layout.fillWidth: true
            implicitHeight: look.implicitHeight + 24 + headHeight
            ColumnLayout {
                id: look
                x: 12
                y: 12
                width: parent.width - 24
                spacing: 8
                T { text: "Text size"; font.weight: Font.DemiBold }
                Flow {
                    Layout.fillWidth: true
                    spacing: 6
                    Repeater {
                        model: Theme.textScales
                        Btn {
                            required property real modelData
                            small: true
                            primary: Math.abs(Theme.textScale - modelData) < 0.001
                            text: Math.round(modelData * 100) + " %"
                            onClicked: Theme.setTextScale(modelData)
                        }
                    }
                }
                T {
                    Layout.fillWidth: true
                    wrapMode: Text.Wrap
                    color: Theme.fgMuted
                    font.pixelSize: Theme.xs
                    text: "Also Ctrl + and Ctrl − anywhere in the app, Ctrl 0 for 100 %. Kept on this computer."
                }
            }
        }
        Panel {
            title: "Change password"
            Layout.fillWidth: true
            implicitHeight: form.implicitHeight + 24 + headHeight
            ColumnLayout {
                id: form
                x: 12
                y: 12
                width: parent.width - 24
                spacing: 12
                Note { Layout.fillWidth: true; text: root.error }
                Note { Layout.fillWidth: true; tone: "ok"; text: root.done }
                Field { label: "Current password"; Input { id: cur; Layout.fillWidth: true; echoMode: TextInput.Password; onAccepted: root.submit() } }
                Field { label: "New password"; help: next.text && next.text.length < 4 ? "At least 4 characters." : ""; bad: true; Input { id: next; Layout.fillWidth: true; echoMode: TextInput.Password; onAccepted: root.submit() } }
                Field { label: "Repeat new password"; help: again.text && again.text !== next.text ? "The two passwords differ." : ""; bad: true; Input { id: again; Layout.fillWidth: true; echoMode: TextInput.Password; onAccepted: root.submit() } }
                Btn { id: button; primary: true; text: root.busy ? "Saving…" : "Change password"; enabled: !root.busy && cur.text !== "" && next.text.length >= 4 && again.text === next.text; onClicked: root.submit() }
            }
        }
    }
}
