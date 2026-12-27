import QtQuick
import QtQuick.Controls.Basic
import QtQuick.Layouts
import AgentHub

// Background uploads, bottom right.
Rectangle {
    id: root
    readonly property var u: Hub.uploads
    readonly property bool busy: (u.pending || 0) > 0
    readonly property int percent: u.size ? Math.round(u.loaded / u.size * 100) : 100
    property bool open: false
    visible: u.count > 0
    width: 360
    height: col.implicitHeight
    radius: 6
    color: Theme.raised
    border.color: Theme.dialogLine
    // out of the way once everything went well
    Timer {
        interval: 8000
        running: root.visible && !root.busy && !root.u.failed
        onTriggered: Hub.backend.uploadAct("clear", 0)
    }
    MouseArea { anchors.fill: parent } // not through to the page
    ColumnLayout {
        id: col
        width: parent.width
        spacing: 0
        RowLayout {
            Layout.margins: 4
            Layout.leftMargin: 12
            spacing: 8
            AbstractButton {
                id: head
                Layout.fillWidth: true
                implicitHeight: Theme.px(28)
                Accessible.name: title.text
                HoverHandler { cursorShape: Qt.PointingHandCursor }
                onClicked: root.open = !root.open
                contentItem: RowLayout {
                    spacing: 8
                    Spinner { visible: root.busy }
                    Icon { visible: !root.busy; name: root.u.failed ? "alert" : "check"; size: Theme.px(14) }
                    T {
                        id: title
                        Layout.fillWidth: true
                        elide: Text.ElideRight
                        font.pixelSize: Theme.sm
                        font.weight: Font.DemiBold
                        text: root.busy ? "Uploading " + (root.u.done + 1) + " of " + root.u.count : root.u.failed ? Hub.plural(root.u.failed, "upload") + " failed" : "Uploaded " + Hub.plural(root.u.done || 0, "file")
                    }
                    T { text: root.percent + "%"; color: Theme.fg2; font.pixelSize: Theme.sm }
                    Icon { name: root.open ? "down" : "up"; size: Theme.px(14) }
                }
            }
            Btn {
                small: true
                ghost: true
                iconOnly: true
                iconName: "x"
                text: root.busy ? "Cancel all uploads" : "Close"
                onClicked: Hub.backend.uploadAct(root.busy ? "cancelAll" : "clear", 0)
            }
        }
        component Progress: Rectangle {
            property real value
            property color fill: Theme.accent
            implicitHeight: 4
            radius: 2
            color: Theme.input
            Rectangle { width: parent.width * Math.min(1, parent.value); height: parent.height; radius: 2; color: parent.fill }
        }
        Progress {
            Layout.fillWidth: true
            Layout.leftMargin: 12
            Layout.rightMargin: 12
            value: root.percent / 100
            fill: !root.busy && root.u.failed ? Theme.danger : Theme.accent
        }
        T {
            Layout.margins: 12
            Layout.topMargin: 4
            Layout.bottomMargin: 10
            font.pixelSize: Theme.xs
            color: Theme.fgMuted
            text: Hub.size(root.u.loaded || 0) + " of " + Hub.size(root.u.size || 0) + (root.busy ? " · you can keep working" : "")
        }
        ListView {
            visible: root.open
            Layout.fillWidth: true
            Layout.margins: 4
            Layout.topMargin: 0
            Layout.preferredHeight: Math.min(260, count * 28)
            clip: true
            boundsBehavior: Flickable.StopAtBounds
            model: root.open ? root.u.items.length : 0
            ScrollBar.vertical: Bar {}
            delegate: RowLayout {
                id: it
                required property int index
                readonly property var d: JSON.parse(root.u.items[index] || "{}")
                width: ListView.view.width
                height: Theme.px(28)
                spacing: 8
                T {
                    Layout.fillWidth: true
                    Layout.leftMargin: 8
                    text: it.d.name || ""
                    elide: Text.ElideMiddle
                    font.pixelSize: Theme.xs
                    font.strikeout: it.d.status === "canceled"
                    color: it.d.status === "canceled" ? Theme.fgMuted : Theme.fg
                }
                Progress { visible: it.d.status === "uploading"; Layout.preferredWidth: 90; value: it.d.size ? it.d.loaded / it.d.size : 0 }
                T {
                    visible: it.d.status !== "uploading"
                    Layout.preferredWidth: 90
                    horizontalAlignment: Text.AlignRight
                    elide: Text.ElideRight
                    font.pixelSize: Theme.xs
                    color: it.d.status === "error" ? "#ffb1ab" : it.d.status === "done" ? "#9ff0c9" : Theme.fgMuted
                    text: it.d.status === "error" ? it.d.error || "failed" : it.d.status === "done" ? Hub.size(it.d.size) : it.d.status || ""
                }
                Btn {
                    readonly property bool going: it.d.status === "uploading" || it.d.status === "queued"
                    small: true
                    ghost: true
                    iconOnly: true
                    iconSize: Theme.px(12)
                    opacity: it.d.status === "done" ? 0 : 1
                    enabled: it.d.status !== "done"
                    iconName: going ? "x" : "refresh"
                    text: (going ? "Cancel " : "Retry ") + it.d.name
                    onClicked: Hub.backend.uploadAct(going ? "cancel" : "retry", it.d.id)
                }
            }
        }
    }
}
