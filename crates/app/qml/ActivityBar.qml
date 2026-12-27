import QtQuick
import QtQuick.Layouts
import AgentHub

Rectangle {
    id: root
    property var activity: ({})
    property int steps: 0
    readonly property bool render: activity.kind === "render"
    readonly property color tint: render ? Theme.warn : Theme.info
    implicitHeight: Theme.px(27)
    color: Theme.mix(tint, Theme.surface, 0.11)
    clip: true
    RowLayout {
        anchors.fill: parent
        anchors.leftMargin: 12
        anchors.rightMargin: 12
        spacing: 8
        Spinner { color: root.tint }
        T {
            Layout.fillWidth: true
            text: root.activity.label || ""
            elide: Text.ElideRight
            font.pixelSize: Theme.xs
            font.weight: Font.Medium
        }
        T {
            text: (root.activity.phase === "working" ? Hub.elapsed(Hub.now - root.activity.stepStartedAt) + " · " : "") + Hub.plural(root.steps, "step") + " · " + Hub.elapsed(Hub.now - root.activity.startedAt) + " total"
            font.pixelSize: Theme.xs
            color: Theme.fgMuted
        }
    }
    Rectangle {
        anchors.bottom: parent.bottom
        width: root.width * 0.35
        height: root.render ? 3 : 2
        color: root.tint
        NumberAnimation on x {
            running: root.visible
            from: -root.width * 0.35
            to: root.width
            duration: 1600
            loops: Animation.Infinite
        }
    }
}
