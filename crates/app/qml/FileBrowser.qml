import QtQuick
import QtQuick.Controls.Basic
import QtQuick.Dialogs
import QtQuick.Layouts
import AgentHub

// The project's files: folders, upload, preview, open in an app.
Rectangle {
    id: root
    property string basePath: Hub.projectPath
    property int version: Hub.filesVersion
    property string path: ""
    property var entries: []
    property string error: ""
    property bool loading: false
    property real loadedAt: Date.now()
    property int seq: 0
    readonly property var hubDirs: [".git", ".agent-hub", ".agents", ".claude", ".codex", ".opencode"]
    readonly property var images: entries.filter(e => !e.dir && Hub.kindOf(e.name) === "image")
    color: Theme.surface
    border.color: drop.containsDrag ? Theme.accent : Theme.line
    border.width: drop.containsDrag ? 2 : 1

    function full(rel) { return [basePath, rel].filter(x => x).join("/") }
    function join(n) { return path ? path + "/" + n : n }
    function fresh(e) { return !e.dir && (loadedAt - e.mtime < 6000 || e.name.includes(".part-")) }
    function load() {
        loading = true
        const mine = ++seq
        Hub.request("GET", "/api/files?root=me&path=" + Hub.enc(full(path)), null, r => {
            if (mine !== seq)
                return
            loading = false
            if (r.error) {
                error = r.error
                if (path)
                    path = "" // the folder vanished: back to the top
                else
                    entries = []
                return
            }
            error = ""
            loadedAt = Date.now()
            // the hub's own folders in a project aren't the user's files
            entries = path ? r.entries : r.entries.filter(e => !hubDirs.includes(e.name))
            // look again soon, so "writing…" goes away once a file stops changing
            if (entries.some(fresh))
                again.restart()
        })
    }
    function view(e) {
        Hub.viewerAsked(images.map(i => ({ root: "me", path: full(join(i.name)), name: i.name, size: i.size })), images.findIndex(i => i.name === e.name))
    }
    function openEntry(e) {
        if (e.dir)
            path = join(e.name)
        else if (Hub.kindOf(e.name) === "image")
            view(e)
        else
            Hub.openFile("me", full(join(e.name)))
    }
    function remove(e) {
        const at = full(join(e.name)), project = Hub.projectId
        Hub.confirm(e.dir ? "Delete the folder “" + e.name + "” and everything in it? This cannot be undone." : "Delete “" + e.name + "”? This cannot be undone.", "Delete", () => {
            Hub.request("DELETE", "/api/files?root=me&project=" + Hub.enc(project) + "&path=" + Hub.enc(at), null, r => {
                if (r.error)
                    Hub.notice = r.error
                load()
            })
        }, true)
    }
    function upload(urls) {
        const files = urls.map(String).filter(u => u.startsWith("file:"))
        if (files.length)
            Hub.backend.upload(files.join("\n"), full(path), Hub.projectId)
    }
    onPathChanged: load()
    onVersionChanged: load()
    onBasePathChanged: {
        path = ""
        load()
    }
    Component.onCompleted: load()
    Connections {
        target: Hub
        function onLandedChanged() { root.load() }
    }
    Timer {
        id: again
        interval: 6000
        onTriggered: root.load()
    }
    FileDialog {
        id: files
        title: "Upload files"
        fileMode: FileDialog.OpenFiles
        onAccepted: root.upload(selectedFiles)
    }
    FolderDialog {
        id: folder
        title: "Upload a folder"
        onAccepted: root.upload([selectedFolder])
    }

    ColumnLayout {
        anchors.fill: parent
        anchors.margins: 1
        spacing: 0
        RowLayout {
            Layout.margins: 8
            Layout.leftMargin: 12
            Layout.rightMargin: 12
            spacing: 8
            Crumbs {
                Layout.fillWidth: true
                base: Hub.project ? Hub.project.name : "Files"
                path: root.path
                onWent: p => root.path = p
            }
            Btn {
                id: up
                small: true
                iconName: "upload"
                text: "Upload"
                onClicked: menu.open()
                Menu {
                    id: menu
                    y: up.height + 4
                    x: up.width - width
                    width: 200
                    padding: 4
                    background: Rectangle { color: Theme.raised; border.color: Theme.dialogLine; radius: 5 }
                    component Entry: MenuItem {
                        id: entry
                        property string iconName
                        implicitHeight: Theme.px(32)
                        background: Rectangle { radius: 4; color: entry.highlighted ? Theme.select : "transparent" }
                        contentItem: Row {
                            spacing: 8
                            Icon { name: entry.iconName; size: Theme.px(14); anchors.verticalCenter: parent.verticalCenter }
                            T { text: entry.text; anchors.verticalCenter: parent.verticalCenter }
                        }
                    }
                    Entry { text: "Files…"; iconName: "file"; onTriggered: files.open() }
                    Entry { text: "Folder…"; iconName: "folder"; onTriggered: folder.open() }
                    T { text: "or drop files and folders here"; font.pixelSize: Theme.px(11); color: Theme.fgMuted; leftPadding: 12; topPadding: 4; bottomPadding: 4 }
                }
            }
            Btn { small: true; ghost: true; iconOnly: true; iconName: "refresh"; text: "Refresh"; enabled: !root.loading; onClicked: root.load() }
        }
        Rectangle { Layout.fillWidth: true; implicitHeight: 1; color: Theme.line }
        T {
            visible: root.error !== ""
            Layout.margins: 12
            Layout.fillWidth: true
            text: root.error
            wrapMode: Text.Wrap
            color: Theme.error
            font.pixelSize: Theme.sm
        }
        Item {
            id: table
            Layout.fillWidth: true
            Layout.fillHeight: true
            readonly property bool narrow: width < 620
            readonly property int sizeW: 70
            readonly property int dateW: narrow ? 0 : 110
            readonly property int actW: narrow ? 132 : 282
            component Head: T {
                font.pixelSize: Theme.px(11)
                font.weight: Font.DemiBold
                font.letterSpacing: 0.6
                color: Theme.fgMuted
            }
            RowLayout {
                id: heads
                x: 16
                y: 8
                width: parent.width - 32
                height: Theme.px(22)
                spacing: 12
                Head { text: "NAME"; Layout.fillWidth: true }
                Head { text: "SIZE"; Layout.preferredWidth: table.sizeW }
                Head { text: "MODIFIED"; visible: !table.narrow; Layout.preferredWidth: table.dateW }
                Item { Layout.preferredWidth: table.actW }
            }
            ListView {
                id: list
                anchors.fill: parent
                anchors.topMargin: 34
                anchors.leftMargin: 4
                anchors.rightMargin: 4
                clip: true
                boundsBehavior: Flickable.StopAtBounds
                model: root.path ? [{ up: true, name: "..", dir: true }, ...root.entries] : root.entries
                reuseItems: true
                ScrollBar.vertical: Bar {}
                delegate: Rectangle {
                    id: row
                    required property var modelData
                    readonly property var e: modelData
                    readonly property var app: e.dir ? null : Hub.openers(e.name)[0] || null
                    width: ListView.view.width
                    height: Theme.px(40)
                    radius: 4
                    color: hover.hovered ? Theme.card : "transparent"
                    activeFocusOnTab: true
                    border.width: activeFocus ? 2 : 0
                    border.color: Theme.ring
                    Accessible.role: Accessible.ListItem
                    Accessible.name: e.name
                    function hit() { e.up ? root.path = root.path.split("/").slice(0, -1).join("/") : root.openEntry(e) }
                    Keys.onReturnPressed: hit()
                    Keys.onDeletePressed: if (!e.up) root.remove(e)
                    HoverHandler { id: hover }
                    MouseArea {
                        anchors.fill: parent
                        enabled: !!row.e.dir
                        cursorShape: Qt.PointingHandCursor
                        onClicked: row.hit()
                    }
                    RowLayout {
                        anchors.fill: parent
                        anchors.leftMargin: 12
                        anchors.rightMargin: 12
                        spacing: 12
                        RowLayout {
                            Layout.fillWidth: true
                            spacing: 8
                            Icon {
                                readonly property string kind: row.e.dir ? "" : Hub.kindOf(row.e.name)
                                name: row.e.up ? "back" : row.e.dir ? "folder" : ({ image: "image", video: "film", audio: "music" })[kind] || "file"
                                color: row.e.dir && !row.e.up ? Theme.folder : Theme.fgMuted
                            }
                            T {
                                id: name
                                Layout.fillWidth: true
                                text: row.e.name
                                elide: Text.ElideMiddle
                                font.underline: link.containsMouse
                                MouseArea {
                                    id: link
                                    enabled: !row.e.dir
                                    hoverEnabled: true
                                    width: Math.min(name.implicitWidth, name.width)
                                    height: parent.height
                                    cursorShape: Qt.PointingHandCursor
                                    onClicked: row.hit()
                                }
                            }
                            Spinner { visible: root.fresh(row.e) && !row.e.up }
                            T { visible: root.fresh(row.e) && !row.e.up; text: "writing…"; font.pixelSize: Theme.px(11); color: Theme.info }
                        }
                        T { text: row.e.up ? "" : row.e.dir ? "—" : Hub.size(row.e.size); color: Theme.fgMuted; font.pixelSize: Theme.xs; Layout.preferredWidth: table.sizeW }
                        T { visible: !table.narrow; text: row.e.up ? "" : Hub.when(row.e.mtime); color: Theme.fgMuted; font.pixelSize: Theme.xs; Layout.preferredWidth: table.dateW }
                        Item {
                            Layout.preferredWidth: table.actW
                            implicitHeight: Theme.px(24)
                            Row {
                                anchors.right: parent.right
                                spacing: 4
                                Btn { visible: !row.e.dir && Hub.kindOf(row.e.name) === "image" && !table.narrow; small: true; ghost: true; text: "View"; onClicked: root.view(row.e) }
                                Btn {
                                    visible: !!row.app
                                    small: true
                                    image: Hub.iconOf(row.app)
                                    text: row.app ? (table.narrow ? "Open" : "Open in " + row.app.name) : ""
                                    onClicked: Hub.openInApp(row.app, "me", root.full(root.join(row.e.name)))
                                }
                                Btn {
                                    visible: !row.e.up
                                    small: true
                                    ghost: true
                                    iconOnly: true
                                    iconName: "download"
                                    text: (row.e.dir ? "Download the folder " : "Download ") + row.e.name
                                    onClicked: row.e.dir ? Hub.downloadFolder("me", root.full(root.join(row.e.name))) : Hub.download("me", root.full(root.join(row.e.name)))
                                }
                                Btn { visible: !row.e.up; small: true; ghost: true; iconOnly: true; iconName: "trash"; text: "Delete " + row.e.name; onClicked: root.remove(row.e) }
                                Icon { visible: !!row.e.dir && !row.e.up; name: "right"; size: Theme.px(14); height: Theme.px(24); color: Theme.fgMuted }
                            }
                        }
                    }
                }
            }
            Column {
                visible: root.entries.length === 0 && !root.loading && !root.error
                anchors.horizontalCenter: parent.horizontalCenter
                y: 90
                spacing: 8
                Icon { name: "folder"; size: Theme.px(28); color: Theme.fgMuted; anchors.horizontalCenter: parent.horizontalCenter }
                T {
                    width: Math.min(360, table.width - 40)
                    horizontalAlignment: Text.AlignHCenter
                    wrapMode: Text.Wrap
                    font.pixelSize: Theme.sm
                    color: Theme.fgMuted
                    text: "Nothing here yet. Only you (and admins) can see this project’s folder. Agents save their work here; drop files to upload."
                }
            }
        }
    }
    // over everything, so no row or button can take the drag first. Any drag that carries files counts,
    // whatever it calls them, and it is always a copy (Dolphin offers a move, which would delete the originals)
    DropArea {
        id: drop
        anchors.fill: parent
        z: 10
        onEntered: d => {
            if (Hub.carriesFiles(d))
                d.accept(Qt.CopyAction)
            else
                d.accepted = false
        }
        onPositionChanged: d => { if (Hub.carriesFiles(d)) d.accept(Qt.CopyAction) }
        onDropped: d => {
            const urls = Hub.droppedUrls(d)
            if (!urls.length)
                return
            d.accept(Qt.CopyAction)
            root.upload(urls)
        }
    }
}
