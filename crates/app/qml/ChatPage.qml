import QtQuick
import QtQuick.Controls.Basic
import QtQuick.Dialogs
import QtQuick.Layouts
import AgentHub

// Agents on the left, a chat per enabled agent, the message box below.
RowLayout {
    id: root
    spacing: 0
    readonly property int cols: Hub.tiles.length <= 1 ? 1 : Hub.tiles.length <= 4 ? 2 : 3
    readonly property var active: Hub.active
    readonly property var helpers: Hub.order.map(id => Hub.agents[id]).filter(a => a && a.id !== Hub.activeId && a.enabled && a.connected && !(a.limitedUntil && a.limitedUntil > Hub.now))
    property alias refPicker: refs
    property var attached: []
    property int uploading: 0
    property bool sending: false
    readonly property string draftKey: "draft:" + Hub.projectId

    function focusBox() { box.forceActiveFocus() }
    function attach(urls) {
        const dir = (Hub.projectPath ? Hub.projectPath + "/.agent-hub/" : "") + "uploads"
        const day = new Date().toISOString().slice(0, 10)
        for (const u of urls) {
            const url = String(u)
            const name = decodeURIComponent(url.split("/").pop()).replace(/[\/\\]/g, "_") || "file"
            const path = dir + "/" + day + "/" + Date.now().toString(36) + Math.floor(Math.random() * 1296).toString(36) + "-" + name
            uploading++
            Hub.later(Hub.backend.attach(url, path, Hub.projectId), r => {
                uploading--
                if (r.error || !r.ok)
                    Hub.notice = "Upload of " + name + " failed: " + (r.error || "the hub refused it")
                else
                    attached = [...attached, { root: "me", path: path, name: name, size: r.size || 0 }]
            })
        }
    }
    function addRefs(files) {
        const have = attached.map(f => f.root + ":" + f.path)
        attached = [...attached, ...files.filter(f => !have.includes(f.root + ":" + f.path))]
        focusBox()
    }
    function send() {
        const text = box.text.trim()
        if ((!text && !attached.length) || sending || uploading || !active || active.busy)
            return
        sending = true
        Hub.act({ action: "send", text: text, files: attached.map(f => ({ root: f.root, path: f.path })), projectId: Hub.projectId }, r => {
            sending = false
            if (r.ok) {
                box.text = ""
                attached = []
            }
            focusBox()
        })
    }

    FileDialog {
        id: picker
        title: "Attach files"
        fileMode: FileDialog.OpenFiles
        onAccepted: root.attach(selectedFiles)
    }
    RefPicker {
        id: refs
        onPicked: files => root.addRefs(files)
    }

    Rectangle {
        Layout.fillHeight: true
        Layout.preferredWidth: root.width < 820 ? 220 : 280
        color: Theme.surface
        Rectangle { anchors.right: parent.right; width: 1; height: parent.height; color: Theme.line; z: 1 }
        ColumnLayout {
            anchors.fill: parent
            spacing: 0
            Rectangle {
                Layout.fillWidth: true
                implicitHeight: 30
                color: Theme.strip
                Tab { text: "Agents"; fixed: true }
            }
            Flickable {
                id: side
                Layout.fillWidth: true
                Layout.fillHeight: true
                contentHeight: agents.implicitHeight + 24
                boundsBehavior: Flickable.StopAtBounds
                clip: true
                ScrollBar.vertical: Bar {}
                ColumnLayout {
                    id: agents
                    x: 12
                    y: 12
                    width: side.width - 24
                    spacing: 8
                    Rectangle {
                        Layout.fillWidth: true
                        implicitHeight: team.implicitHeight + 16
                        radius: 5
                        color: Hub.teamMode ? Theme.mix(Theme.select, Theme.card, 0.12) : Theme.card
                        border.color: Hub.teamMode ? Theme.select : Theme.lineStrong
                        ColumnLayout {
                            id: team
                            x: 12
                            y: 8
                            width: parent.width - 24
                            spacing: 6
                            Sw {
                                text: "Team mode"
                                bold: true
                                on: Hub.teamMode
                                enabled: Hub.admin
                                onFlip: on => Hub.act({ action: "teamMode", on: on })
                            }
                            T {
                                Layout.fillWidth: true
                                wrapMode: Text.Wrap
                                font.pixelSize: Theme.xs
                                color: Theme.fg2
                                text: Hub.teamMode ? "Every message: the first agent leads, splits the work among all available agents and combines their results." : "Off: messages go to the first available agent, which works alone unless you ask for help."
                            }
                        }
                    }
                    T {
                        Layout.fillWidth: true
                        Layout.topMargin: 4
                        Layout.bottomMargin: 4
                        wrapMode: Text.Wrap
                        font.pixelSize: Theme.xs
                        color: Theme.fgMuted
                        text: "Order sets who leads: the first agent that is enabled, connected and under its limit."
                    }
                    Repeater {
                        model: Hub.order
                        AgentCard {
                            required property string modelData
                            required index
                            agentId: modelData
                            Layout.fillWidth: true
                        }
                    }
                }
            }
        }
    }

    ColumnLayout {
        spacing: 0
        Layout.fillWidth: true
        Layout.fillHeight: true
        Rectangle {
            Layout.fillWidth: true
            Layout.fillHeight: true
            color: Theme.bg
            GridLayout {
                anchors.fill: parent
                anchors.margins: 3
                columns: root.cols
                rowSpacing: 3
                columnSpacing: 3
                uniformCellWidths: true
                uniformCellHeights: true
                Repeater {
                    model: Hub.tiles
                    ChatPane {
                        required property string modelData
                        agentId: modelData
                        Layout.fillWidth: true
                        Layout.fillHeight: true
                    }
                }
            }
            Column {
                visible: Hub.tiles.length === 0
                anchors.centerIn: parent
                spacing: 8
                Icon { name: "bot"; size: 32; color: Theme.fgMuted; anchors.horizontalCenter: parent.horizontalCenter }
                T { text: "No agent enabled"; font.pixelSize: Theme.lg; font.weight: Font.DemiBold; anchors.horizontalCenter: parent.horizontalCenter }
                T {
                    width: 320
                    horizontalAlignment: Text.AlignHCenter
                    wrapMode: Text.Wrap
                    color: Theme.fgMuted
                    text: Hub.admin ? "Connect an agent from the list, then switch it on. Enabled agents appear here as tiles." : "An admin needs to connect and enable an agent first."
                }
                Btn {
                    visible: Hub.admin && Hub.order.length > 0
                    anchors.horizontalCenter: parent.horizontalCenter
                    primary: true
                    iconName: "plug"
                    text: Hub.order.length ? "Connect " + Hub.agents[Hub.order[0]].name : ""
                    onClicked: Hub.agentDialog = Hub.order[0]
                }
            }
        }

        Rectangle {
            id: composer
            Layout.fillWidth: true
            implicitHeight: form.implicitHeight + 20
            color: Theme.surface
            Rectangle { width: parent.width; height: 1; color: Theme.line }
            Rectangle {
                visible: drop.containsDrag
                anchors.fill: parent
                anchors.margins: 3
                color: Theme.fade(Theme.select, 0.12)
                border.color: Theme.select
                border.width: 2
                radius: 5
                z: 2
                T { anchors.centerIn: parent; text: "Drop files to attach them"; font.weight: Font.DemiBold }
            }
            DropArea {
                id: drop
                anchors.fill: parent
                keys: ["text/uri-list"]
                onDropped: e => {
                    root.attach(e.urls.filter(u => String(u).startsWith("file:")))
                    e.accept(Qt.CopyAction)
                }
            }
            ColumnLayout {
                id: form
                x: 12
                y: 8
                width: parent.width - 24
                spacing: 6
                RowLayout {
                    spacing: 4
                    T {
                        visible: !root.active
                        text: "No available agent"
                        color: Theme.warn
                        font.pixelSize: Theme.xs
                    }
                    T {
                        visible: !!root.active
                        Layout.fillWidth: true
                        elide: Text.ElideRight
                        textFormat: Text.StyledText
                        font.pixelSize: Theme.xs
                        color: Theme.fgMuted
                        function esc(s) { return s.replace(/&/g, "&amp;").replace(/</g, "&lt;") }
                        text: root.active ? "To <font color='#ededed'>" + esc(root.active.name) + "</font>"
                            + (Hub.teamMode && root.helpers.length ? "<font color='#7992f0'> · leads, with " + esc(root.helpers.map(h => h.name).join(", ")) + "</font>" : "")
                            + (root.active.busy ? "<font color='#6f9bff'> · still answering</font>" : "") : ""
                    }
                    Item { Layout.fillWidth: !root.active }
                    T {
                        visible: composer.width > 620
                        text: "Enter send · Shift+Enter newline · /ref files · / focus"
                        font.pixelSize: Theme.xs
                        color: Theme.fgMuted
                    }
                }
                Flow {
                    visible: root.attached.length > 0 || root.uploading > 0
                    Layout.fillWidth: true
                    spacing: 4
                    Repeater {
                        model: root.attached
                        Rectangle {
                            id: tag
                            required property var modelData
                            required property int index
                            width: Math.min(280, tagRow.implicitWidth + 10)
                            height: 26
                            radius: 13
                            color: Theme.card
                            border.color: Theme.lineStrong
                            RowLayout {
                                id: tagRow
                                x: 8
                                width: parent.width - 10
                                height: parent.height
                                spacing: 6
                                Icon { name: /(^|\/)uploads\//.test(tag.modelData.path) ? "file" : "folder"; size: 13; color: Theme.fg2 }
                                T { text: tag.modelData.name; elide: Text.ElideMiddle; font.pixelSize: Theme.xs; Layout.fillWidth: true; Layout.maximumWidth: 180 }
                                T { text: Hub.size(tag.modelData.size); font.pixelSize: Theme.xs; color: Theme.fgMuted }
                                Btn {
                                    small: true
                                    ghost: true
                                    iconOnly: true
                                    iconName: "x"
                                    iconSize: 12
                                    text: "Remove " + tag.modelData.name
                                    onClicked: root.attached = root.attached.filter((f, i) => i !== tag.index)
                                }
                            }
                        }
                    }
                    Row {
                        visible: root.uploading > 0
                        height: 26
                        spacing: 6
                        Spinner { anchors.verticalCenter: parent.verticalCenter }
                        T { text: "Uploading " + root.uploading + "…"; font.pixelSize: Theme.xs; color: Theme.info; anchors.verticalCenter: parent.verticalCenter }
                    }
                }
                RowLayout {
                    spacing: 8
                    Btn {
                        iconOnly: true
                        iconName: "upload"
                        text: "Attach files (or drop / paste them)"
                        implicitHeight: 44
                        Layout.alignment: Qt.AlignBottom
                        onClicked: picker.open()
                    }
                    Btn {
                        iconOnly: true
                        iconName: "folder"
                        text: "Reference files from this project (type /ref)"
                        implicitHeight: 44
                        Layout.alignment: Qt.AlignBottom
                        onClicked: refs.open()
                    }
                    ScrollView {
                        id: boxScroll
                        Layout.fillWidth: true
                        Layout.preferredHeight: Math.max(44, Math.min(root.height * 0.3, box.implicitHeight))
                        ScrollBar.vertical: Bar {
                            parent: boxScroll
                            x: boxScroll.width - width
                            height: boxScroll.height
                        }
                        TextArea {
                            id: box
                            objectName: "composer"
                            wrapMode: TextEdit.Wrap
                            color: Theme.fg
                            font.family: Theme.sans
                            font.pixelSize: Theme.md
                            selectByMouse: true
                            selectionColor: Theme.select
                            selectedTextColor: "#ffffff"
                            leftPadding: 9
                            rightPadding: 12
                            topPadding: 6
                            bottomPadding: 6
                            placeholderTextColor: Theme.fgMuted
                            placeholderText: root.active ? "Message " + root.active.name + "…" : "Enable and connect an agent to start"
                            Accessible.name: placeholderText
                            background: Rectangle {
                                radius: 4
                                color: Theme.input
                                border.width: box.activeFocus ? 2 : 1
                                border.color: box.activeFocus ? Theme.select : Theme.lineStrong
                            }
                            Component.onCompleted: {
                                text = Hub.openSteps[root.draftKey] || ""
                                cursorPosition = length
                                forceActiveFocus()
                            }
                            onTextChanged: {
                                // "/ref" opens the file picker
                                const m = /(^|\s)\/ref$/.exec(text)
                                if (m) {
                                    text = text.slice(0, -4)
                                    cursorPosition = length
                                    refs.open()
                                }
                                Hub.openSteps[root.draftKey] = text
                            }
                            Keys.onPressed: e => {
                                if ((e.key === Qt.Key_Return || e.key === Qt.Key_Enter) && !(e.modifiers & Qt.ShiftModifier)) {
                                    e.accepted = true
                                    root.send()
                                } else if (e.matches(StandardKey.Paste)) {
                                    const files = Hub.backend.clipboardFiles()
                                    if (files) {
                                        e.accepted = true
                                        root.attach(files.split("\n"))
                                    }
                                }
                            }
                        }
                    }
                    Btn {
                        primary: true
                        iconOnly: true
                        iconName: "send"
                        text: "Send message"
                        implicitHeight: 44
                        Layout.alignment: Qt.AlignBottom
                        enabled: !!root.active && !root.active.busy && (box.text.trim() !== "" || root.attached.length > 0) && !root.sending && !root.uploading
                        onClicked: root.send()
                    }
                }
            }
        }
    }
}
