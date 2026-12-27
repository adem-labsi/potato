import QtQuick
import QtQuick.Controls.Basic
import QtQuick.Layouts
import AgentHub

// Full-window picture viewer: wheel to zoom, drag to pan, arrows to move between pictures.
Popup {
    id: root
    property var images: []
    property int index: 0
    readonly property var cur: images[index] || null
    /// a file of the hub; otherwise a picture by its address (what a render is at), which can only be looked at
    readonly property bool isFile: !!cur && !cur.url
    readonly property var app: isFile ? Hub.openers(cur.name)[0] || null : null
    property real zoom: 1 // 1 = fitted
    property real panX: 0
    property real panY: 0
    readonly property real fit: img.status === Image.Ready && img.natural.width > 0 ? Math.min(1, (stage.width - 32) / img.natural.width, (stage.height - 32) / img.natural.height) : 1

    function show(list, i) {
        if (!list.length)
            return close()
        images = list
        index = i >= 0 && i < list.length ? i : 0
        reset()
        open()
    }
    function reset() { zoom = 1; panX = 0; panY = 0 }
    function step(d) {
        if (images.length > 1) {
            index = (index + d + images.length) % images.length
            reset()
        }
    }
    function setZoom(z) {
        zoom = Math.min(20 / fit, Math.max(0.1, z))
        if (zoom <= 1)
            panX = panY = 0
    }
    function toggleFit() { zoom === 1 ? setZoom(1 / fit) : setZoom(1) }

    parent: Overlay.overlay
    width: parent.width
    height: parent.height
    modal: true
    focus: true
    padding: 0
    closePolicy: Popup.CloseOnEscape
    background: Rectangle { color: "#f7030303" }
    enter: Transition { NumberAnimation { property: "opacity"; from: 0; to: 1; duration: 180 } }
    contentItem: FocusScope {
        focus: true
        Keys.onPressed: e => {
            e.accepted = true
            if (e.key === Qt.Key_Right) root.step(1)
            else if (e.key === Qt.Key_Left) root.step(-1)
            else if (e.key === Qt.Key_Plus || e.key === Qt.Key_Equal) root.setZoom(root.zoom * 1.25)
            else if (e.key === Qt.Key_Minus) root.setZoom(root.zoom / 1.25)
            else if (e.key === Qt.Key_0) root.setZoom(1)
            else if (e.key === Qt.Key_1) root.setZoom(1 / root.fit)
            else e.accepted = false
        }
        ColumnLayout {
            anchors.fill: parent
            spacing: 0
            Rectangle {
                Layout.fillWidth: true
                implicitHeight: Theme.px(46)
                color: Theme.surface
                z: 1
                RowLayout {
                    anchors.fill: parent
                    anchors.leftMargin: 12
                    anchors.rightMargin: 8
                    spacing: 4
                    ColumnLayout {
                        spacing: 0
                        Layout.fillWidth: true
                        T { Layout.fillWidth: true; text: root.cur ? root.cur.name : ""; font.weight: Font.DemiBold; elide: Text.ElideMiddle }
                        T {
                            font.pixelSize: Theme.xs
                            color: Theme.fgMuted
                            text: [img.status === Image.Ready ? img.natural.width + " × " + img.natural.height : "", root.cur && root.cur.size ? Hub.size(root.cur.size) : "", root.images.length > 1 ? (root.index + 1) + " of " + root.images.length : ""].filter(x => x).join(" · ")
                        }
                    }
                    Btn { small: true; ghost: true; iconOnly: true; iconName: "minus"; text: "Zoom out (-)"; focusPolicy: Qt.NoFocus; onClicked: root.setZoom(root.zoom / 1.25) }
                    Btn { small: true; ghost: true; text: Math.round(root.fit * root.zoom * 100) + "%"; tip: "Fit (0) / 100 % (1)"; implicitWidth: 56; focusPolicy: Qt.NoFocus; onClicked: root.toggleFit() }
                    Btn { small: true; ghost: true; iconOnly: true; iconName: "plus"; text: "Zoom in (+)"; focusPolicy: Qt.NoFocus; onClicked: root.setZoom(root.zoom * 1.25) }
                    Rectangle { implicitWidth: 1; implicitHeight: Theme.px(18); color: Theme.lineStrong; Layout.leftMargin: 6; Layout.rightMargin: 6 }
                    Btn {
                        visible: !!root.app
                        small: true
                        focusPolicy: Qt.NoFocus
                        image: Hub.iconOf(root.app)
                        text: root.app ? "Open in " + root.app.name : ""
                        onClicked: {
                            root.close()
                            Hub.openInApp(root.app, root.cur.root, root.cur.path)
                        }
                    }
                    Btn {
                        visible: root.isFile
                        small: true
                        ghost: true
                        focusPolicy: Qt.NoFocus
                        iconName: "external"
                        text: "Other program"
                        tip: "Open with this computer's picture viewer"
                        onClicked: Hub.later(Hub.backend.fetch(Hub.rawPath(root.cur.root, root.cur.path), root.cur.name, true), r => r.error ? Hub.notice = r.error : Qt.openUrlExternally(r.url))
                    }
                    Btn { visible: root.isFile; small: true; ghost: true; iconOnly: true; iconName: "download"; text: "Download"; focusPolicy: Qt.NoFocus; onClicked: Hub.download(root.cur.root, root.cur.path) }
                    Btn { ghost: true; iconOnly: true; iconName: "x"; text: "Close"; focusPolicy: Qt.NoFocus; onClicked: root.close() }
                }
            }
            Item {
                id: stage
                Layout.fillWidth: true
                Layout.fillHeight: true
                clip: true
                Image {
                    id: img
                    // the file's own size: sourceSize is only a limit for huge pictures
                    readonly property size natural: sourceSize
                    anchors.centerIn: parent
                    anchors.horizontalCenterOffset: root.panX
                    anchors.verticalCenterOffset: root.panY
                    width: natural.width * root.fit
                    height: natural.height * root.fit
                    scale: root.zoom
                    source: root.opened || root.visible ? (root.cur ? Hub.media(root.cur.url || Hub.rawPath(root.cur.root, root.cur.path)) : "") : ""
                    asynchronous: true
                    cache: false
                    mipmap: true
                    fillMode: Image.PreserveAspectFit
                    Behavior on scale { NumberAnimation { duration: 90 } }
                }
                Spinner { visible: img.status === Image.Loading; anchors.centerIn: parent; size: 28 }
                T {
                    visible: img.status === Image.Error
                    anchors.centerIn: parent
                    color: Theme.fgMuted
                    text: "This picture can't be shown here." + (root.app ? " Try opening it in its app." : "")
                }
                MouseArea {
                    anchors.fill: parent
                    property real sx
                    property real sy
                    cursorShape: root.zoom > 1 ? (pressed ? Qt.ClosedHandCursor : Qt.OpenHandCursor) : Qt.ArrowCursor
                    onPressed: e => { sx = e.x - root.panX; sy = e.y - root.panY }
                    onPositionChanged: e => {
                        if (root.zoom > 1) {
                            root.panX = e.x - sx
                            root.panY = e.y - sy
                        }
                    }
                    onDoubleClicked: root.toggleFit()
                    onWheel: e => root.setZoom(root.zoom * (e.angleDelta.y > 0 ? 1.15 : 1 / 1.15))
                }
                component Nav: AbstractButton {
                    id: nav
                    property string iconName
                    visible: root.images.length > 1
                    width: Theme.px(44)
                    height: Theme.px(44)
                    focusPolicy: Qt.NoFocus
                    anchors.verticalCenter: parent.verticalCenter
                    Accessible.name: text
                    HoverHandler { cursorShape: Qt.PointingHandCursor }
                    background: Rectangle { radius: 22; color: nav.hovered ? Theme.muted : "#d90a0a0a"; border.color: Theme.lineStrong }
                    contentItem: Item { Icon { anchors.centerIn: parent; name: nav.iconName; size: Theme.px(18) } }
                }
                Nav { x: 12; iconName: "left"; text: "Previous picture"; onClicked: root.step(-1) }
                Nav { x: parent.width - 56; iconName: "right"; text: "Next picture"; onClicked: root.step(1) }
            }
        }
    }
}
