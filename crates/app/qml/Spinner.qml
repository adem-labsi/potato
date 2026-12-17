import QtQuick
import QtQuick.Shapes
import AgentHub

Item {
    id: root
    property real size: 12
    property color color: Theme.info
    implicitWidth: size
    implicitHeight: size
    Rectangle {
        anchors.fill: parent
        radius: width / 2
        color: "transparent"
        border.width: 2
        border.color: Theme.fade(root.color, 0.3)
    }
    Shape {
        anchors.fill: parent
        preferredRendererType: Shape.CurveRenderer
        ShapePath {
            strokeColor: root.color
            strokeWidth: 2
            fillColor: "transparent"
            PathAngleArc {
                centerX: root.size / 2
                centerY: root.size / 2
                radiusX: root.size / 2 - 1
                radiusY: root.size / 2 - 1
                startAngle: -135
                sweepAngle: 90
            }
        }
    }
    RotationAnimator on rotation {
        running: root.visible
        from: 0
        to: 360
        duration: 800
        loops: Animation.Infinite
    }
}
