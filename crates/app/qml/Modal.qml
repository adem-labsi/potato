import QtQuick
import QtQuick.Controls.Basic
import QtQuick.Layouts
import AgentHub

// Dialog with a title bar; content goes into a column, `footer` into the bottom bar.
Popup {
    id: root
    property string title
    property string subtitle
    property string tone: ""
    property bool scrolls: false
    property int pad: 16
    default property alias content: col.data
    property alias footer: foot.data
    property bool hasFooter: true

    parent: Overlay.overlay
    anchors.centerIn: parent
    width: Math.min(480, parent.width - 32)
    modal: true
    focus: true
    padding: 0
    closePolicy: Popup.CloseOnEscape
    Overlay.modal: Rectangle { color: "#99000000" }
    enter: Transition {
        NumberAnimation { property: "opacity"; from: 0; to: 1; duration: 180 }
        NumberAnimation { property: "scale"; from: 0.96; to: 1; duration: 180; easing.type: Easing.OutCubic }
    }
    background: Rectangle {
        color: Theme.raised
        radius: 6
        border.color: Theme.dialogLine
    }
    contentItem: ColumnLayout {
        spacing: 0
        Rectangle {
            Layout.fillWidth: true
            Layout.margins: 1
            implicitHeight: root.subtitle ? 50 : 40
            topLeftRadius: 5
            topRightRadius: 5
            color: Theme.dialogHead
            RowLayout {
                anchors.fill: parent
                anchors.leftMargin: 16
                anchors.rightMargin: 6
                ColumnLayout {
                    spacing: 2
                    Layout.fillWidth: true
                    T {
                        text: root.title
                        font.pixelSize: root.subtitle ? Theme.lg : Theme.md
                        font.weight: Font.DemiBold
                        elide: Text.ElideRight
                        Layout.fillWidth: true
                    }
                    Status {
                        visible: root.subtitle !== ""
                        text: root.subtitle
                        tone: root.tone
                    }
                }
                Btn {
                    text: "Close"
                    iconName: "x"
                    iconOnly: true
                    ghost: true
                    onClicked: root.close()
                }
            }
        }
        Flickable {
            id: flick
            Layout.fillWidth: true
            Layout.fillHeight: true
            implicitHeight: Math.min(col.implicitHeight + root.pad * 2, root.parent ? root.parent.height - 160 : 600)
            contentHeight: col.implicitHeight + root.pad * 2
            clip: true
            boundsBehavior: Flickable.StopAtBounds
            interactive: contentHeight > height
            ScrollBar.vertical: Bar {}
            ColumnLayout {
                id: col
                x: root.pad
                y: root.pad
                width: flick.width - root.pad * 2
                spacing: 12
            }
        }
        Rectangle {
            visible: root.hasFooter
            Layout.fillWidth: true
            implicitHeight: 1
            color: Theme.lineStrong
        }
        RowLayout {
            id: foot
            visible: root.hasFooter
            spacing: 8
            Layout.fillWidth: true
            Layout.margins: 12
            Layout.leftMargin: 16
            Layout.rightMargin: 16
        }
    }
}
