// Opens the picture viewer against the mock server and reports whether the picture loads.
import QtQuick
import QtTest
import AgentHub

Item {
    id: t
    readonly property string out: Qt.application.arguments[1]
    function find(item, name) {
        if (item.objectName === name)
            return item
        for (const c of item.children || []) {
            const f = find(c, name)
            if (f)
                return f
        }
        return null
    }
    function say(what, good) { console.warn(good ? "ok  " : "FAIL", what) }
    property var steps: [
        [1500, () => Hub.backend.login(Hub.backend.server, "ann", "x")],
        [2500, () => { console.warn("media base", Hub.backend.media); Hub.viewerAsked([{ root: "me", path: "projects/garden-shop/poster.png", name: "poster.png", size: 1 }], 0) }],
        [2500, () => { console.warn("shot", Hub.backend.grab(out + "/v01-viewer.png")) }],
        [100, () => Qt.exit(0)]
    ]
    property int i: 0
    Timer {
        running: true
        interval: t.steps[t.i][0]
        onTriggered: { t.steps[t.i][1](); if (++t.i < t.steps.length) { interval = t.steps[t.i][0]; start() } }
    }
}
