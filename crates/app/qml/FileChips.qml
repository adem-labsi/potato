import QtQuick
import QtQuick.Layouts
import AgentHub

// Files of a message, with previews and the app that opens them.
Column {
    id: root
    property var files: []
    property bool compact: false
    property int playing: -1
    readonly property var images: files.filter(f => Hub.kindOf(f.name) === "image")
    spacing: 4
    Repeater {
        model: root.files
        Rectangle {
            id: chip
            required property var modelData
            required property int index
            readonly property string kind: Hub.kindOf(modelData.name)
            readonly property var app: Hub.openers(modelData.name)[0] || null
            // the row's modelData is a copy, so the picture is found by its path
            function view() { Hub.viewerAsked(root.images, root.images.findIndex(f => f.root === modelData.root && f.path === modelData.path)) }
            width: root.width
            height: root.compact ? 34 : 46
            radius: 5
            color: Theme.fade(Theme.bg, 0.7)
            border.color: Theme.lineStrong
            RowLayout {
                anchors.fill: parent
                anchors.leftMargin: 6
                anchors.rightMargin: 6
                spacing: 8
                Rectangle {
                    implicitWidth: root.compact ? 26 : 36
                    implicitHeight: implicitWidth
                    radius: 3
                    color: Theme.input
                    clip: true
                    Image {
                        anchors.fill: parent
                        visible: chip.kind === "image"
                        source: visible ? Hub.media(Hub.rawPath(chip.modelData.root, chip.modelData.path)) : ""
                        sourceSize: Qt.size(96, 96)
                        fillMode: Image.PreserveAspectCrop
                        asynchronous: true
                        MouseArea {
                            anchors.fill: parent
                            cursorShape: Qt.PointingHandCursor
                            onClicked: chip.view()
                        }
                    }
                    Icon {
                        visible: chip.kind !== "image"
                        anchors.centerIn: parent
                        name: ({ video: "film", audio: "music" })[chip.kind] || "file"
                        color: Theme.accentSoft
                    }
                }
                ColumnLayout {
                    spacing: 0
                    Layout.fillWidth: true
                    T {
                        id: name
                        Layout.fillWidth: true
                        text: chip.modelData.name
                        elide: Text.ElideMiddle
                        font.weight: Font.Medium
                        font.underline: nameArea.containsMouse
                        MouseArea {
                            id: nameArea
                            width: Math.min(parent.implicitWidth, parent.width)
                            height: parent.height
                            hoverEnabled: true
                            cursorShape: Qt.PointingHandCursor
                            onClicked: chip.kind === "image" ? chip.view() : Hub.openFile(chip.modelData.root, chip.modelData.path)
                        }
                    }
                    T {
                        visible: !root.compact
                        text: Hub.size(chip.modelData.size) + " · " + (chip.modelData.root === "shared" ? "Shared" : "My files")
                        font.pixelSize: Theme.px(11)
                        color: Theme.fgMuted
                    }
                }
                Btn {
                    readonly property bool media: chip.kind === "video" || chip.kind === "audio"
                    small: true
                    ghost: true
                    text: media ? (root.playing === chip.index ? "Close" : "Play") : "View"
                    onClicked: media ? root.playing = root.playing === chip.index ? -1 : chip.index : chip.kind === "image" ? chip.view() : Hub.openFile(chip.modelData.root, chip.modelData.path)
                }
                Btn {
                    visible: !!chip.app && root.width > 330
                    small: true
                    ghost: true
                    text: chip.app ? chip.app.name : ""
                    tip: chip.app ? "Open in " + chip.app.name : ""
                    image: Hub.iconOf(chip.app)
                    onClicked: Hub.openInApp(chip.app, chip.modelData.root, chip.modelData.path)
                }
                Btn {
                    small: true
                    ghost: true
                    iconOnly: true
                    iconName: "download"
                    text: "Download"
                    onClicked: Hub.download(chip.modelData.root, chip.modelData.path)
                }
            }
        }
    }
    Loader {
        active: root.playing >= 0
        visible: active
        width: root.width
        source: active ? "MediaView.qml" : ""
        onLoaded: show()
        function show() {
            if (!item || root.playing < 0)
                return
            const f = root.files[root.playing]
            item.video = Hub.kindOf(f.name) === "video"
            item.source = Hub.media(Hub.rawPath(f.root, f.path))
        }
        Connections {
            target: root
            function onPlayingChanged() { parent.show() }
        }
    }
}
