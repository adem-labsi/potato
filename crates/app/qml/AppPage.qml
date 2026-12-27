import QtQuick
import QtQuick.Layouts
import AgentHub

// An ArtCraft app with the project's files.
ColumnLayout {
    id: root
    spacing: 0
    readonly property var app: Hub.apps.find(a => a.id === Hub.args.id) || null
    property bool ready: false
    property string failed: ""
    property string root_: "me"
    property string current: ""
    property var options: []
    property string status: ""
    property string tone: "ok"
    // the page is made anew per project, so the folder is fixed while it's open
    property string folder
    property string projectId

    function inProject(p) { return folder && p.startsWith(folder + "/") ? p.slice(folder.length + 1) : p }
    function label(r, p) { return r === "shared" ? "/shared/" + p : inProject(p) }
    function flash(text, t) {
        status = text
        tone = t
        if (t !== "err")
            fade.restart()
        else
            fade.stop()
    }
    function loadFiles() {
        if (!app || !app.opens.length)
            return
        Hub.request("GET", "/api/files?root=me&find=" + app.opens.join(","), null, r => {
            options = (r.files || []).map(f => ({ value: "me:" + f.path, label: f.path.split("/").pop(), hint: inProject(f.path).split("/").slice(0, -1).join("/") }))
        })
    }
    function openSpec(spec) {
        const i = spec.indexOf(":")
        const go = () => {
            Hub.dirty = false
            web.item.run("hubGlue.open(" + JSON.stringify(spec.slice(0, i)) + "," + JSON.stringify(spec.slice(i + 1)) + ")")
        }
        if (Hub.dirty)
            Hub.confirm("Discard unsaved changes in the open file?", "Discard", go, true)
        else
            go()
    }
    Component.onCompleted: {
        folder = Hub.projectPath
        projectId = Hub.projectId
        loadFiles()
    }
    Component.onDestruction: Hub.dirty = false
    Connections {
        target: Hub
        function onFilesVersionChanged() { root.loadFiles() }
    }
    Timer {
        id: fade
        interval: 5000
        onTriggered: root.status = ""
    }

    Rectangle {
        Layout.fillWidth: true
        implicitHeight: Theme.px(46)
        color: Theme.surface
        RowLayout {
            anchors.fill: parent
            anchors.leftMargin: 12
            anchors.rightMargin: 12
            spacing: 8
            Btn { ghost: true; iconOnly: true; iconName: "back"; text: "All apps"; onClicked: Hub.go("apps") }
            Image { visible: source != ""; source: Hub.iconOf(root.app); sourceSize: Qt.size(44, 44); Layout.preferredWidth: 22; Layout.preferredHeight: 22 }
            T { text: root.app ? root.app.name : "App"; font.weight: Font.DemiBold }
            T {
                Layout.fillWidth: true
                elide: Text.ElideMiddle
                font.pixelSize: Theme.xs
                font.family: root.current ? Theme.mono : Theme.sans
                color: root.current ? Theme.fg2 : Theme.fgMuted
                text: root.current ? root.label(root.root_, root.current) : !root.ready ? "Starting…" : root.app && (root.app.bridge || root.app.opens.length) ? "New document · saves go to this project" : "Saves from this app are stored in this project."
            }
            T { visible: Hub.dirty; text: "● unsaved"; font.pixelSize: Theme.px(11); color: Theme.warn }
            Sel {
                visible: !!root.app && root.app.opens.length > 0
                Layout.preferredWidth: Math.min(320, root.width * 0.34)
                searchable: true
                options: root.options
                value: root.current ? root.root_ + ":" + root.current : ""
                placeholder: root.options.length ? "Open a file…" : "No matching files yet"
                enabled: root.options.length > 0 && root.ready
                onPicked: v => root.openSpec(v)
            }
            Btn {
                visible: !!root.app && !root.app.bridge && root.current !== ""
                small: true
                ghost: true
                iconName: "refresh"
                text: "Send again"
                tip: "Hand the file to the app again"
                onClicked: root.openSpec(root.root_ + ":" + root.current)
            }
            Btn { small: true; ghost: true; iconName: "external"; text: "In browser"; visible: !!root.app; onClicked: Hub.openHubPage("/artcraft/" + root.app.id + "/") }
        }
        Rectangle { anchors.bottom: parent.bottom; width: parent.width; height: 1; color: Theme.line }
    }
    // messages sit above the app, not on top of it: the web view covers QML items on some systems
    Rectangle {
        visible: root.status !== "" || root.failed !== ""
        Layout.fillWidth: true
        implicitHeight: Theme.px(30)
        color: root.failed || root.tone === "err" ? Theme.mix(Theme.danger, Theme.bg, 0.16) : Theme.card
        RowLayout {
            anchors.fill: parent
            anchors.leftMargin: 12
            anchors.rightMargin: 8
            spacing: 8
            Icon { name: root.failed || root.tone === "err" ? "alert" : root.tone === "ok" ? "check" : "clock"; size: Theme.px(14); color: words.color }
            T { id: words; Layout.fillWidth: true; text: root.failed || root.status; elide: Text.ElideRight; font.pixelSize: Theme.xs; color: root.failed || root.tone === "err" ? "#fecaca" : root.tone === "ok" ? "#bbf7d0" : Theme.fg }
            Btn { small: true; ghost: true; iconOnly: true; iconName: "x"; iconSize: Theme.px(12); text: "Dismiss"; onClicked: { root.status = ""; root.failed = "" } }
        }
    }
    Item {
        Layout.fillWidth: true
        Layout.fillHeight: true
        Loader {
            id: web
            anchors.fill: parent
            active: !!root.app && root.app.webInstalled
            source: active ? "WebApp.qml" : ""
            onLoaded: {
                item.config = {
                    app: root.app, folder: Hub.projectPath, project: Hub.projectId, root: Hub.args.root || "me", file: Hub.args.file || "",
                    src: "/artcraft/" + root.app.id + "/" + (root.app.bridge ? "?host=parent&author=You" : "")
                }
                item.start()
            }
            Connections {
                target: web.item
                ignoreUnknownSignals: true
                function onMessage(m) {
                    if (m.type === "ready") root.ready = true
                    else if (m.type === "status") root.flash(m.text, m.tone)
                    else if (m.type === "opened") { root.root_ = m.root; root.current = m.path }
                    else if (m.type === "dirty") Hub.dirty = m.dirty
                    else if (m.type === "saved") root.loadFiles()
                    else if (m.type === "failed") root.failed = m.error
                }
            }
        }
        Column {
            visible: !web.active || web.status === Loader.Error
            anchors.centerIn: parent
            spacing: 8
            T {
                anchors.horizontalCenter: parent.horizontalCenter
                font.pixelSize: Theme.lg
                font.weight: Font.DemiBold
                text: !root.app ? "Unknown app" : web.status === Loader.Error ? "The app view needs Qt WebEngine" : root.app.name + " has no web build"
            }
            T {
                anchors.horizontalCenter: parent.horizontalCenter
                color: Theme.fgMuted
                text: !root.app ? "Pick an app from the list." : web.status === Loader.Error ? "Install qt6-qtwebengine, or use “In browser”." : "Agents can still use it through MCP."
            }
            Btn { anchors.horizontalCenter: parent.horizontalCenter; iconName: "back"; text: "All apps"; onClicked: Hub.go("apps") }
        }
    }
}
