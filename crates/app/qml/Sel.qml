import QtQuick
import QtQuick.Controls.Basic
import AgentHub

// Drop-down over [{value, label, hint?}]. `value` is what is chosen; `picked` fires on a user's choice.
ComboBox {
    id: root
    property var options: []
    property string value
    property string placeholder: ""
    property bool searchable: false
    property string query: ""
    signal picked(string value)

    readonly property var current: options.find(o => o.value === value) || null
    readonly property var shown: query === "" ? options : options.filter(o => (o.label + " " + (o.hint || "")).toLowerCase().includes(query.toLowerCase()))

    implicitHeight: Theme.px(28)
    implicitWidth: 220
    model: shown
    currentIndex: -1
    displayText: current ? current.label : placeholder
    opacity: enabled ? 1 : 0.55
    font.family: Theme.sans
    font.pixelSize: Theme.sm
    Accessible.name: displayText
    HoverHandler { cursorShape: Qt.PointingHandCursor }
    function choose(o) {
        popup.close()
        if (o && o.value !== value)
            picked(o.value)
    }
    onActivated: i => choose(shown[i])

    contentItem: T {
        leftPadding: 9
        rightPadding: 24
        text: root.displayText
        color: root.current ? Theme.fg : Theme.fgMuted
        font: root.font
        elide: Text.ElideRight
        verticalAlignment: Text.AlignVCenter
    }
    indicator: Icon {
        name: "down"
        size: Theme.px(14)
        color: Theme.fgMuted
        x: root.width - width - 6
        y: (root.height - height) / 2
    }
    background: Rectangle {
        radius: 4
        color: Theme.input
        border.width: root.activeFocus || root.popup.visible ? 2 : 1
        border.color: root.activeFocus || root.popup.visible ? Theme.select : Theme.lineStrong
    }
    delegate: ItemDelegate {
        id: item
        required property var modelData
        required property int index
        width: ListView.view ? ListView.view.width : 0
        height: Theme.px(28)
        highlighted: root.highlightedIndex === index
        contentItem: Row {
            spacing: 8
            T {
                id: name
                text: item.modelData.label
                font.pixelSize: Theme.sm
                width: Math.min(implicitWidth, parent.width - (hint.text ? 70 : 24))
                elide: Text.ElideRight
                anchors.verticalCenter: parent.verticalCenter
            }
            T {
                id: hint
                text: item.modelData.hint || ""
                font.pixelSize: Theme.px(11)
                color: item.highlighted ? Theme.fg2 : Theme.fgMuted
                width: Math.max(0, parent.width - name.width - 30)
                elide: Text.ElideMiddle
                anchors.verticalCenter: parent.verticalCenter
            }
        }
        Icon {
            visible: item.modelData.value === root.value
            name: "check"
            size: Theme.px(14)
            x: parent.width - 22
            y: 7
        }
        background: Rectangle {
            radius: 4
            color: item.highlighted ? Theme.select : "transparent"
        }
        onClicked: root.choose(modelData)
    }
    popup: Popup {
        y: root.height + 4
        width: Math.max(root.width, 180)
        padding: 4
        implicitHeight: Math.min(340, list.contentHeight + (search.visible ? search.height + 4 : 0) + 8)
        onOpened: {
            root.query = ""
            search.text = ""
            if (search.visible)
                search.forceActiveFocus()
        }
        contentItem: Item {
            Input {
                id: search
                visible: root.searchable && root.options.length > 8
                width: parent.width
                placeholderText: "Search"
                onEdited: root.query = text
                Keys.onReturnPressed: root.choose(root.shown[Math.max(0, root.highlightedIndex)])
            }
            ListView {
                id: list
                anchors.fill: parent
                anchors.topMargin: search.visible ? search.height + 4 : 0
                clip: true
                model: root.delegateModel
                currentIndex: root.highlightedIndex
                ScrollBar.vertical: Bar {}
            }
            T {
                visible: root.shown.length === 0
                anchors.horizontalCenter: parent.horizontalCenter
                y: search.visible ? 40 : 6
                text: "Nothing matches"
                color: Theme.fgMuted
            }
        }
        background: Rectangle {
            color: Theme.raised
            radius: 5
            border.color: Theme.dialogLine
        }
    }
}
