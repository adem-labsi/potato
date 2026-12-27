import QtQuick
import QtQuick.Controls.Basic
import AgentHub

// One block of a message: paragraph, heading, code, table, picture, rule, steps.
Item {
    id: root
    property var b
    property real indent: (b.ind || 0) * 20
    property real quote: (b.quote || 0) * 13
    // the final result or a plan: coloured, with a bar that runs through all its blocks
    readonly property bool toned: b.tone === "final" || b.tone === "plan"
    readonly property color tone: b.tone === "plan" ? Theme.planTone : Theme.finalTone
    readonly property real padLeft: toned ? 14 : 0
    readonly property real padTop: toned && b.first ? (b.label ? 24 : 4) : 0
    implicitHeight: loader.y + loader.height + (toned && b.last ? 5 : 0)
    readonly property real inner: width - indent - quote - padLeft - (toned ? 12 : 0)

    Rectangle {
        visible: root.toned
        y: root.b.first ? 0 : -4
        width: parent.width
        height: parent.height + (root.b.first ? 0 : 4) + (root.b.last ? 0 : 4)
        topLeftRadius: root.b.first ? 6 : 0
        topRightRadius: root.b.first ? 6 : 0
        bottomLeftRadius: root.b.last ? 6 : 0
        bottomRightRadius: root.b.last ? 6 : 0
        color: Theme.mix(root.tone, Theme.bg, 0.08)
        Rectangle { width: 3; height: parent.height; color: root.tone }
        T {
            visible: text !== ""
            x: 14
            y: 6
            text: root.b.label || ""
            font.pixelSize: Theme.px(11)
            font.weight: Font.DemiBold
            color: root.tone
        }
    }

    T {
        visible: !!root.b.mark
        text: root.b.mark || ""
        color: Theme.fg2
        x: root.padLeft + root.quote + root.indent - 6 - width
        y: loader.y + (root.b.mark === "•" ? -1 : 0)
    }
    Repeater {
        model: root.b.quote || 0
        Rectangle {
            required property int index
            x: root.padLeft + index * 13
            width: 3
            height: root.height
            color: Theme.lineStrong
        }
    }
    Loader {
        id: loader
        x: root.padLeft + root.indent + root.quote
        y: root.padTop + (root.b.t === "h" ? 6 : 0)
        width: root.inner
        sourceComponent: ({ p: para, h: head, code: code, table: table, img: picture, hr: rule, steps: steps, thinking: thinking, agent: agent })[root.b.t] || null
    }

    Component {
        id: para
        Rich {
            text: root.b.html || ""
            color: root.quote ? Theme.fg2 : Theme.fg
        }
    }
    Component {
        id: head
        Rich {
            text: root.b.html || ""
            font.weight: Font.DemiBold
            font.pixelSize: root.b.level <= 2 ? Theme.lg : Theme.md
        }
    }
    Component {
        id: rule
        Item {
            implicitHeight: 9
            Rectangle {
                y: 4
                width: parent.width
                height: 1
                color: Theme.lineStrong
            }
        }
    }
    Component {
        id: steps
        Steps { b: root.b }
    }
    Component {
        id: agent
        // loaded by address: the two types contain each other
        Loader {
            width: root.inner
            source: "AgentReply.qml"
            onLoaded: item.b = Qt.binding(() => root.b)
        }
    }
    Component {
        id: thinking
        Row {
            spacing: 4
            topPadding: 4
            bottomPadding: 4
            Repeater {
                model: 3
                Rectangle {
                    id: ball
                    required property int index
                    width: 6
                    height: 6
                    radius: 3
                    color: Theme.fgMuted
                    SequentialAnimation on opacity {
                        loops: Animation.Infinite
                        PauseAnimation { duration: ball.index * 150 }
                        NumberAnimation { to: 0.3; duration: 500 }
                        NumberAnimation { to: 1; duration: 500 }
                        PauseAnimation { duration: 300 - ball.index * 150 }
                    }
                }
            }
        }
    }
    Component {
        id: code
        Rectangle {
            implicitHeight: Theme.px(27) + scroll.height + 2
            radius: 4
            color: Theme.input
            border.color: Theme.lineStrong
            T {
                x: 10
                y: 6
                text: root.b.lang || ""
                font.pixelSize: Theme.px(11)
                color: Theme.fgMuted
            }
            Btn {
                id: copy
                property bool done: false
                anchors.right: parent.right
                anchors.rightMargin: 4
                y: 2
                small: true
                ghost: true
                iconSize: Theme.px(12)
                iconName: done ? "check" : "copy"
                text: done ? "Copied" : "Copy"
                onClicked: {
                    Hub.backend.copy(root.b.text)
                    done = true
                    back.restart()
                }
                Timer {
                    id: back
                    interval: 1500
                    onTriggered: copy.done = false
                }
            }
            Rectangle {
                y: 27
                x: 1
                width: parent.width - 2
                height: 1
                color: Theme.line
            }
            Flickable {
                id: scroll
                x: 1
                y: 28
                width: parent.width - 2
                height: edit.implicitHeight + 16 + (contentWidth > width ? 8 : 0)
                contentWidth: edit.implicitWidth + 20
                contentHeight: height
                flickableDirection: Flickable.HorizontalFlick
                boundsBehavior: Flickable.StopAtBounds
                interactive: contentWidth > width
                clip: true
                ScrollBar.horizontal: Bar {}
                Rich {
                    id: edit
                    x: 10
                    y: 8
                    rich: false
                    wrapMode: TextEdit.NoWrap
                    text: root.b.text || ""
                    font.family: Theme.mono
                    font.pixelSize: Theme.px(12)
                }
            }
        }
    }
    Component {
        id: table
        Flickable {
            id: tableFlick
            readonly property var rows: root.b.rows || []
            readonly property int cols: rows.length ? rows[0].length : 0
            // natural widths first; too wide tables shrink their widest columns down to a readable size
            property var natural: []
            readonly property var widths: {
                const w = natural.slice()
                let over = w.reduce((a, x) => a + x, 0) - width
                for (let guard = 0; over > 0 && guard < 12; guard++) {
                    const big = Math.max(...w)
                    if (big <= 110)
                        break
                    const i = w.indexOf(big), cut = Math.min(over, Math.max(20, (big - 110) / 2), big - 110)
                    w[i] -= cut
                    over -= cut
                }
                return w
            }
            implicitHeight: grid.height + (contentWidth > width ? 8 : 0)
            contentWidth: grid.width
            contentHeight: height
            flickableDirection: Flickable.HorizontalFlick
            boundsBehavior: Flickable.StopAtBounds
            interactive: contentWidth > width
            clip: true
            ScrollBar.horizontal: Bar {}
            Text {
                id: probe
                visible: false
                textFormat: Text.RichText
                font.family: Theme.sans
                font.pixelSize: Theme.md
                font.weight: Font.DemiBold
            }
            function measure() {
                const w = []
                for (const r of rows)
                    r.forEach((c, i) => {
                        probe.text = c.html
                        w[i] = Math.max(w[i] || 0, Math.ceil(probe.implicitWidth) + 18)
                    })
                natural = w
            }
            onRowsChanged: measure()
            Component.onCompleted: measure()
            Column {
                id: grid
                Repeater {
                    model: tableFlick.rows.length
                    Row {
                        id: line
                        required property int index
                        readonly property var cells: tableFlick.rows[index] || []
                        Repeater {
                            model: line.cells.length
                            Rectangle {
                                id: cell
                                required property int index
                                readonly property var c: line.cells[index] || ({ html: "", align: "left" })
                                width: (tableFlick.widths[index] || 40) + 1
                                height: line.childrenHeight
                                color: line.index === 0 ? Theme.muted : "transparent"
                                border.color: Theme.lineStrong
                                Rich {
                                    id: cellText
                                    x: 8
                                    y: 4
                                    width: parent.width - 16
                                    text: cell.c.html
                                    font.weight: line.index === 0 ? Font.DemiBold : Font.Normal
                                    horizontalAlignment: cell.c.align === "right" ? TextEdit.AlignRight : cell.c.align === "center" ? TextEdit.AlignHCenter : TextEdit.AlignLeft
                                    // later: the heights of all cells have settled by then
                                    onImplicitHeightChanged: Qt.callLater(line.remeasure)
                                    Component.onCompleted: Qt.callLater(line.remeasure)
                                }
                                readonly property real want: cellText.implicitHeight + 8
                            }
                        }
                        property real childrenHeight: 24
                        function remeasure() {
                            let h = 24
                            for (const k of children)
                                if (k.want !== undefined)
                                    h = Math.max(h, k.want)
                            childrenHeight = h
                        }
                    }
                }
            }
        }
    }
    Component {
        id: picture
        Image {
            id: img
            readonly property var ref: /^hub:(me|shared):(.*)$/.exec(root.b.src || "")
            readonly property string path: ref ? decodeURIComponent(ref[2]) : ""
            source: ref ? Hub.media(Hub.rawPath(ref[1], path)) : ""
            asynchronous: true
            fillMode: Image.PreserveAspectFit
            horizontalAlignment: Image.AlignLeft
            sourceSize.height: 640
            readonly property real fit: implicitWidth > 0 ? Math.min(1, root.inner / implicitWidth, 320 / implicitHeight) : 0
            height: status === Image.Ready ? implicitHeight * fit : 24
            T {
                visible: img.status !== Image.Ready
                text: img.status === Image.Error ? "Picture not available: " + (root.b.alt || img.path) : "Loading picture…"
                color: Theme.fgMuted
                font.pixelSize: Theme.xs
            }
            MouseArea {
                width: img.implicitWidth * img.fit
                height: parent.height
                cursorShape: Qt.PointingHandCursor
                onClicked: Hub.viewerAsked([{ root: img.ref[1], path: img.path, name: img.path.split("/").pop() }], 0)
            }
        }
    }
}
