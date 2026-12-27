import QtQuick
import QtQuick.Controls.Basic
import QtQuick.Layouts
import AgentHub

// Pick project files to mention in a message.
Modal {
    id: root
    title: "Reference files"
    width: Math.min(640, parent.width - 24)
    pad: 0
    property string path: ""
    property var entries: []
    property var chosen: ({})
    property string error: ""
    property bool loading: false
    readonly property var picks: Object.values(chosen)
    readonly property var shown: entries.filter(e => !search.text.trim() || e.name.toLowerCase().includes(search.text.trim().toLowerCase()))
    signal picked(var files)

    function full(p) { return [Hub.projectPath, p].filter(x => x).join("/") }
    function join(n) { return path ? path + "/" + n : n }
    function load() {
        loading = true
        const at = path
        Hub.request("GET", "/api/files?root=me&path=" + Hub.enc(full(path)), null, r => {
            if (at !== path)
                return
            loading = false
            error = r.error || ""
            entries = (r.entries || []).filter(e => !e.name.startsWith("."))
        })
    }
    function toggle(e) {
        const p = full(join(e.name)), next = Object.assign({}, chosen)
        if (next[p])
            delete next[p]
        else
            next[p] = { root: "me", path: p, name: e.name, size: e.size, mtime: e.mtime }
        chosen = next
    }
    function done() {
        if (!picks.length)
            return
        picked(picks)
        close()
    }
    onPathChanged: if (opened) load()
    onAboutToShow: {
        chosen = {}
        search.text = ""
        load()
    }
    onOpened: search.forceActiveFocus()

    ColumnLayout {
        Layout.fillWidth: true
        spacing: 0
        Rectangle {
            Layout.fillWidth: true
            implicitHeight: Theme.px(42)
            color: Theme.surface
            RowLayout {
                anchors.fill: parent
                anchors.leftMargin: 12
                anchors.rightMargin: 12
                Crumbs {
                    Layout.fillWidth: true
                    base: Hub.project ? Hub.project.name : "Project files"
                    path: root.path
                    onWent: p => root.path = p
                }
                Input {
                    id: search
                    Layout.preferredWidth: 180
                    iconName: "search"
                    placeholderText: "Filter"
                    Keys.onPressed: e => {
                        if ((e.key === Qt.Key_Return || e.key === Qt.Key_Enter) && e.modifiers & Qt.ControlModifier)
                            root.done()
                    }
                }
            }
        }
        ListView {
            id: list
            Layout.fillWidth: true
            Layout.preferredHeight: Math.max(160, Math.min(430, root.parent ? root.parent.height - 260 : 400))
            clip: true
            boundsBehavior: Flickable.StopAtBounds
            model: root.path ? [{ up: true, dir: true, name: ".." }, ...root.shown] : root.shown
            ScrollBar.vertical: Bar {}
            Rectangle { anchors.fill: parent; z: -1; color: Theme.surface }
            delegate: AbstractButton {
                id: row
                required property var modelData
                readonly property bool on: !!root.chosen[root.full(root.join(modelData.name))]
                width: ListView.view.width
                height: Theme.px(36)
                Accessible.role: modelData.dir ? Accessible.Button : Accessible.CheckBox
                Accessible.name: modelData.name
                Accessible.checked: on
                HoverHandler { cursorShape: Qt.PointingHandCursor }
                onClicked: modelData.up ? root.path = root.path.split("/").slice(0, -1).join("/") : modelData.dir ? root.path = root.join(modelData.name) : root.toggle(modelData)
                background: Rectangle {
                    anchors.fill: parent
                    anchors.leftMargin: 4
                    anchors.rightMargin: 4
                    radius: 4
                    color: row.on ? Theme.fade(Theme.select, 0.22) : row.hovered || row.visualFocus ? Theme.card : "transparent"
                }
                contentItem: RowLayout {
                    spacing: 8
                    Item { implicitWidth: 6 }
                    Tick { visible: !row.modelData.dir; on: row.on }
                    Icon { name: row.modelData.up ? "back" : row.modelData.dir ? "folder" : "file"; color: row.modelData.dir && !row.modelData.up ? Theme.folder : Theme.fgMuted }
                    T { text: row.modelData.name; elide: Text.ElideMiddle; Layout.fillWidth: true }
                    T { visible: !row.modelData.dir; text: row.modelData.dir ? "" : Hub.size(row.modelData.size); font.pixelSize: Theme.xs; color: Theme.fgMuted }
                    Icon { visible: !!row.modelData.dir && !row.modelData.up; name: "right"; size: Theme.px(14); color: Theme.fgMuted }
                    Item { implicitWidth: 6 }
                }
            }
            T {
                visible: root.shown.length === 0
                anchors.centerIn: parent
                color: Theme.fgMuted
                text: root.loading ? "Loading…" : root.error || (search.text ? "Nothing matches “" + search.text + "”." : "This folder is empty.")
            }
        }
    }
    footer: [
        T {
            text: root.picks.length ? root.picks.length + " selected" : "Select files to reference in your message"
            font.pixelSize: Theme.sm
            font.weight: root.picks.length ? Font.DemiBold : Font.Normal
            color: root.picks.length ? Theme.fg : Theme.fgMuted
        },
        Btn { visible: root.picks.length > 0; small: true; ghost: true; text: "Clear"; onClicked: root.chosen = ({}) },
        Item { Layout.fillWidth: true },
        Btn { ghost: true; text: "Cancel"; onClicked: root.close() },
        Btn { primary: true; enabled: root.picks.length > 0; text: root.picks.length ? "Reference " + Hub.plural(root.picks.length, "file") : "Reference files"; onClicked: root.done() }
    ]
}
