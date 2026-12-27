import QtQuick
import QtQuick.Controls.Basic
import QtQuick.Layouts
import AgentHub

// Choose, create or clone a project.
Flickable {
    id: root
    property string error: ""
    property bool creating: false
    property bool more: false
    contentHeight: box.implicitHeight + box.y + 24
    boundsBehavior: Flickable.StopAtBounds
    clip: true
    ScrollBar.vertical: Bar {}

    function create() {
        if (!name.text.trim() || creating)
            return
        creating = true
        error = ""
        Hub.act({ action: "projectCreate", name: name.text, description: description.text, repoUrl: repo.text, branch: branch.text }, r => {
            creating = false
            if (r.project) {
                if (r.state)
                    Hub.setView(r.state)
                Hub.go("chat")
            } else
                error = r.error || "Could not create the project."
        })
    }
    ColumnLayout {
        id: box
        width: Math.min(520, root.width - 32)
        x: (root.width - width) / 2
        y: Math.max(24, root.height * 0.1)
        spacing: 12
        T {
            Layout.alignment: Qt.AlignHCenter
            text: Hub.projects.length ? "Select a project" : "Create your first project"
            font.pixelSize: Theme.px(18)
            font.weight: Font.DemiBold
        }
        ColumnLayout {
            visible: Hub.projects.length > 0
            Layout.fillWidth: true
            spacing: 6
            Repeater {
                model: Hub.projects
                AbstractButton {
                    id: card
                    required property var modelData
                    Layout.fillWidth: true
                    implicitHeight: Math.max(44, words.implicitHeight + 24)
                    Accessible.name: "Open project " + modelData.name
                    HoverHandler { cursorShape: Qt.PointingHandCursor }
                    onClicked: Hub.selectProject(modelData.id, () => Hub.go("chat"))
                    background: Rectangle {
                        radius: 5
                        color: Theme.card
                        border.width: card.visualFocus ? 2 : 1
                        border.color: card.hovered || card.visualFocus || card.modelData.id === Hub.projectId ? Theme.select : Theme.lineStrong
                    }
                    contentItem: RowLayout {
                        spacing: 2
                        Icon { name: card.modelData.personal ? "user" : "folder"; size: Theme.px(18); Layout.leftMargin: 12; Layout.rightMargin: 10 }
                        ColumnLayout {
                            id: words
                            Layout.fillWidth: true
                            spacing: 0
                            T { text: card.modelData.name; font.weight: Font.DemiBold; wrapMode: Text.Wrap; Layout.fillWidth: true }
                            T { visible: text !== ""; text: card.modelData.description || ""; font.pixelSize: Theme.px(11); color: Theme.fgMuted; wrapMode: Text.Wrap; Layout.fillWidth: true }
                        }
                        Row {
                            visible: !card.modelData.personal
                            Layout.rightMargin: 8
                            Btn { small: true; ghost: true; iconOnly: true; iconName: "settings"; text: "Git"; onClicked: Hub.go("project", { id: card.modelData.id }) }
                            Btn {
                                small: true
                                ghost: true
                                iconOnly: true
                                iconName: "newchat"
                                text: "Rename"
                                onClicked: Hub.prompt("Project name", card.modelData.name, n => Hub.act({ action: "projectRename", id: card.modelData.id, name: n }))
                            }
                            Btn {
                                small: true
                                ghost: true
                                danger: true
                                iconOnly: true
                                iconName: "trash"
                                text: "Delete"
                                onClicked: Hub.confirm("Delete project “" + card.modelData.name + "” with its folder and chats? This cannot be undone.", "Delete", () => Hub.act({ action: "projectDelete", id: card.modelData.id }), true)
                            }
                        }
                    }
                }
            }
        }
        RowLayout {
            spacing: 8
            Input { id: name; Layout.fillWidth: true; placeholderText: "New project name"; maximumLength: 100; onAccepted: root.create() }
            Btn { primary: true; iconName: "plus"; text: root.creating ? "Creating…" : "Create"; enabled: !root.creating && name.text.trim() !== ""; onClicked: root.create() }
        }
        Btn {
            ghost: true
            small: true
            iconName: root.more ? "down" : "right"
            text: "More options"
            onClicked: root.more = !root.more
        }
        Input { id: description; visible: root.more; Layout.fillWidth: true; placeholderText: "Description"; onAccepted: root.create() }
        Input { id: repo; visible: root.more; Layout.fillWidth: true; placeholderText: "Clone a git repository: https://github.com/user/repo.git"; onAccepted: root.create() }
        Input { id: branch; visible: root.more && repo.text.trim() !== ""; Layout.fillWidth: true; placeholderText: "Branch (default: main branch)"; onAccepted: root.create() }
        Note { Layout.fillWidth: true; text: root.error }
    }
}
