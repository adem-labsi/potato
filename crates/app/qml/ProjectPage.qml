import QtQuick
import QtQuick.Controls.Basic
import QtQuick.Layouts
import AgentHub

// A project's files next to its git state.
Item {
    id: root
    readonly property string pid: Hub.args.id || ""
    readonly property var project: Hub.projects.find(p => p.id === pid && !p.personal) || null
    readonly property bool selected: Hub.projectId === pid
    property var status: null
    property var commits: []
    property string diff: ""
    property string staged: ""
    property bool busy: false
    property string tab: "changes"
    property string error: ""

    function refresh() {
        if (!project)
            return
        Hub.act({ action: "projectStatus", id: pid }, r => { if (r.status) status = r.status })
        Hub.act({ action: "projectLog", id: pid }, r => { if (r.commits) commits = r.commits })
        Hub.act({ action: "projectDiff", id: pid }, r => {
            if (r.diff !== undefined) {
                diff = r.diff
                staged = r.cached || ""
            }
        })
    }
    function run(body, then) {
        busy = true
        error = ""
        Hub.act(Object.assign({ id: pid }, body), r => {
            busy = false
            error = r.error || ""
            if (!r.error && then)
                then()
            refresh()
        })
    }
    function commit() {
        if (message.text.trim() && status && status.files.length && !busy)
            run({ action: "projectCommit", message: message.text }, () => message.text = "")
    }
    function checkout(create) { run({ action: "projectCheckout", branch: branch.text.trim(), create: create }, () => branch.text = "") }
    Component.onCompleted: refresh()
    Connections {
        target: Hub
        function onFilesVersionChanged() { root.refresh() }
    }

    Column {
        visible: !root.project
        anchors.centerIn: parent
        spacing: 8
        Icon { name: "folder"; size: Theme.px(32); color: Theme.fgMuted; anchors.horizontalCenter: parent.horizontalCenter }
        T { text: "Project not found"; font.weight: Font.DemiBold; anchors.horizontalCenter: parent.horizontalCenter }
        T { text: "It may have been deleted."; color: Theme.fgMuted; anchors.horizontalCenter: parent.horizontalCenter }
        Btn { iconName: "back"; text: "Back to projects"; anchors.horizontalCenter: parent.horizontalCenter; onClicked: Hub.go("projects") }
    }

    ColumnLayout {
        visible: !!root.project
        anchors.fill: parent
        anchors.margins: 12
        spacing: 12
        Rectangle {
            Layout.fillWidth: true
            implicitHeight: headRow.implicitHeight + 24
            color: Theme.surface
            border.color: Theme.line
            RowLayout {
                id: headRow
                x: 12
                y: 12
                width: parent.width - 24
                spacing: 8
                Btn { ghost: true; iconOnly: true; iconName: "back"; text: "All projects"; Layout.alignment: Qt.AlignTop; onClicked: Hub.go("projects") }
                ColumnLayout {
                    Layout.fillWidth: true
                    spacing: 4
                    T { text: root.project ? root.project.name : ""; font.weight: Font.DemiBold; Layout.fillWidth: true; elide: Text.ElideRight }
                    T { visible: text !== ""; text: root.project ? root.project.description : ""; font.pixelSize: Theme.sm; color: Theme.fg2; wrapMode: Text.Wrap; Layout.fillWidth: true }
                    Rich {
                        rich: false
                        Layout.fillWidth: true
                        text: root.project ? "/users/" + Hub.me.username + "/projects/" + root.project.slug + (root.project.repoUrl ? "  ·  " + root.project.repoUrl : "") : ""
                        font.family: Theme.mono
                        font.pixelSize: Theme.px(11)
                        color: Theme.fgMuted
                    }
                    Note { Layout.fillWidth: true; text: root.error }
                }
                Row {
                    spacing: 8
                    Layout.alignment: Qt.AlignTop
                    Btn { small: true; primary: !root.selected; iconName: root.selected ? "check" : "bot"; text: root.selected ? "Selected" : "Select project"; onClicked: Hub.selectProject(root.selected ? null : root.pid) }
                    Btn { small: true; iconName: "newchat"; text: "Rename"; onClicked: Hub.prompt("Project name", root.project.name, n => root.run({ action: "projectRename", name: n })) }
                    Btn {
                        small: true
                        ghost: true
                        danger: true
                        iconName: "trash"
                        text: "Delete"
                        onClicked: Hub.confirm("Delete project “" + root.project.name + "” with its folder and chats? This cannot be undone.", "Delete", () => Hub.act({ action: "projectDelete", id: root.pid }, r => { if (!r.error) Hub.go("projects") }), true)
                    }
                }
            }
        }
        RowLayout {
            Layout.fillWidth: true
            Layout.fillHeight: true
            spacing: 12
            Panel {
                title: "Files & filesystem"
                implicitHeight: 200
                Layout.fillWidth: true
                Layout.fillHeight: true
                Layout.horizontalStretchFactor: 12
                Layout.minimumWidth: 240
                Loader {
                    anchors.fill: parent
                    active: root.selected
                    sourceComponent: FileBrowser {
                        border.width: 0
                        basePath: Hub.pathOf(root.project)
                    }
                }
                Column {
                    visible: !root.selected
                    anchors.centerIn: parent
                    spacing: 8
                    T { text: "Select this project to open its files, chat and apps."; color: Theme.fgMuted }
                    Btn { small: true; primary: true; text: "Select project"; anchors.horizontalCenter: parent.horizontalCenter; onClicked: Hub.selectProject(root.pid) }
                }
            }
            Panel {
                implicitHeight: 200
                Layout.preferredWidth: Math.max(380, root.width * 0.4)
                Layout.fillHeight: true
                strip: [
                    Tab { text: "Git status"; on: root.tab === "changes"; Layout.fillHeight: true; onClicked: root.tab = "changes" },
                    Tab { text: "Diff"; on: root.tab === "diff"; Layout.fillHeight: true; onClicked: root.tab = "diff" },
                    Tab { text: "History"; on: root.tab === "history"; Layout.fillHeight: true; onClicked: root.tab = "history" },
                    Item { Layout.fillWidth: true },
                    Btn { small: true; ghost: true; iconOnly: true; iconName: "refresh"; text: "Refresh"; onClicked: root.refresh() }
                ]
                ColumnLayout {
                    anchors.fill: parent
                    spacing: 0
                    Flow {
                        Layout.fillWidth: true
                        Layout.margins: 12
                        Layout.topMargin: 8
                        Layout.bottomMargin: 8
                        spacing: 12
                        visible: !!root.status
                        T { visible: !(root.status && root.status.initialized); text: "Git repository not initialized"; font.pixelSize: Theme.xs; color: Theme.fgMuted }
                        T { visible: !!root.status && root.status.initialized; text: root.status ? root.status.branch || "HEAD" : ""; font.family: Theme.mono; font.pixelSize: Theme.xs }
                        T { visible: !!root.status && !!root.status.upstream; text: root.status ? "→ " + root.status.upstream + " · ↑" + root.status.ahead + " ↓" + root.status.behind : ""; font.pixelSize: Theme.xs; color: Theme.fgMuted }
                        T { visible: !!root.status && root.status.initialized; text: root.status ? (root.status.clean ? "clean" : Hub.plural(root.status.files.length, "change")) : ""; font.pixelSize: Theme.xs; color: Theme.fgMuted }
                    }
                    Rectangle { Layout.fillWidth: true; implicitHeight: 1; color: Theme.line }
                    Flickable {
                        id: pane
                        Layout.fillWidth: true
                        Layout.fillHeight: true
                        contentHeight: paneCol.implicitHeight + 24
                        boundsBehavior: Flickable.StopAtBounds
                        clip: true
                        ScrollBar.vertical: Bar {}
                        ColumnLayout {
                            id: paneCol
                            x: 12
                            y: 12
                            width: pane.width - 24
                            spacing: 12
                            // ---- changes
                            ColumnLayout {
                                visible: root.tab === "changes"
                                Layout.fillWidth: true
                                spacing: 2
                                T { visible: !root.status || !root.status.files.length; text: root.status ? "Working tree is clean." : "Loading…"; color: Theme.fgMuted; font.pixelSize: Theme.sm }
                                Repeater {
                                    model: root.status ? root.status.files : []
                                    RowLayout {
                                        required property var modelData
                                        spacing: 8
                                        T { text: modelData.status; font.family: Theme.mono; font.pixelSize: Theme.px(11); font.weight: Font.DemiBold; color: Theme.warn; Layout.preferredWidth: 22; Layout.alignment: Qt.AlignTop }
                                        T { text: modelData.path; font.family: Theme.mono; font.pixelSize: Theme.px(12); wrapMode: Text.WrapAnywhere; Layout.fillWidth: true }
                                    }
                                }
                            }
                            Field {
                                visible: root.tab === "changes"
                                label: "Commit message"
                                RowLayout {
                                    spacing: 8
                                    Input { id: message; Layout.fillWidth: true; placeholderText: "Describe the change"; onAccepted: root.commit() }
                                    Btn { primary: true; text: "Commit all"; enabled: !root.busy && message.text.trim() !== "" && !!root.status && root.status.files.length > 0; onClicked: root.commit() }
                                }
                            }
                            Field {
                                visible: root.tab === "changes"
                                label: "Branch"
                                Input { id: branch; Layout.fillWidth: true; placeholderText: "new-branch" }
                                RowLayout {
                                    spacing: 8
                                    Btn { text: "Create & switch"; enabled: !root.busy && branch.text.trim() !== ""; onClicked: root.checkout(true) }
                                    Btn { text: "Switch"; enabled: !root.busy && branch.text.trim() !== ""; onClicked: root.checkout(false) }
                                    Item { Layout.fillWidth: true }
                                    Btn { iconName: "download"; text: "Pull"; tip: "git pull --ff-only"; enabled: !root.busy; onClicked: root.run({ action: "projectPull" }) }
                                }
                            }
                            // ---- diff
                            component Head: T { font.pixelSize: Theme.px(11); font.weight: Font.DemiBold; font.letterSpacing: 0.6; color: Theme.fgMuted }
                            Head { visible: root.tab === "diff" && root.staged !== ""; text: "STAGED" }
                            DiffView { visible: root.tab === "diff" && root.staged !== ""; text: root.staged; Layout.fillWidth: true }
                            Head { visible: root.tab === "diff"; text: "WORKING TREE" }
                            DiffView { visible: root.tab === "diff" && root.diff !== ""; text: root.diff; Layout.fillWidth: true }
                            T { visible: root.tab === "diff" && root.diff === ""; text: "No unstaged changes."; color: Theme.fgMuted; font.pixelSize: Theme.sm }
                            // ---- history
                            ColumnLayout {
                                visible: root.tab === "history"
                                Layout.fillWidth: true
                                spacing: 8
                                T { visible: !root.commits.length; text: "No commits yet."; color: Theme.fgMuted; font.pixelSize: Theme.sm }
                                Repeater {
                                    model: root.commits
                                    Rectangle {
                                        id: commit
                                        required property var modelData
                                        Layout.fillWidth: true
                                        implicitHeight: lines.implicitHeight + 16
                                        radius: 4
                                        color: Theme.card
                                        border.color: Theme.line
                                        ColumnLayout {
                                            id: lines
                                            x: 8
                                            y: 8
                                            width: parent.width - 16
                                            spacing: 2
                                            RowLayout {
                                                spacing: 8
                                                T { text: commit.modelData.hash; font.family: Theme.mono; font.pixelSize: Theme.px(11); color: Theme.accentSoft }
                                                T { text: commit.modelData.subject; font.weight: Font.Medium; wrapMode: Text.Wrap; Layout.fillWidth: true }
                                            }
                                            T { text: commit.modelData.author + " · " + Hub.when(commit.modelData.date); font.pixelSize: Theme.px(11); color: Theme.fgMuted }
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
    }
}
