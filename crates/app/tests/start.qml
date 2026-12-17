// Pictures of the start-up against the usual local hub; signs in nowhere.
import QtQuick
import AgentHub

Item {
    id: t
    property int n: 0
    Connections {
        target: Hub
        function onRaiseAsked() { console.warn("asked to raise the window") }
    }
    Timer {
        interval: 700
        running: true
        repeat: true
        onTriggered: {
            console.warn("stage", Hub.stage, Hub.stageDetail)
            if (t.n === 0 || t.n === 12)
                Hub.backend.grab(Qt.application.arguments[1] + "/start" + t.n + ".png")
            if (++t.n > 20)
                Qt.exit(0)
        }
    }
}
