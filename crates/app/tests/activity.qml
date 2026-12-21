// The activity panel beside a chat against the mock server: to-do list, background work, renders, a sub-agent's chat.
// Development builds only:  AGENT_HUB_TEST=file://$PWD/tests/activity.qml agent-hub-app <folder for the pictures>
import QtQuick
import QtTest
import AgentHub

Item {
    id: t
    readonly property string out: Qt.application.arguments[1]
    property int n: 0
    TestEvent { id: ev }
    function click(item) { ev.mouseClick(item, item.width / 2, item.height / 2, Qt.LeftButton, Qt.NoModifier, -1) }
    function byText(item, text) {
        if (item.visible && (item.text === text || (item.Accessible && item.Accessible.name === text)) && item.clicked)
            return item
        for (const c of item.children || []) {
            const f = byText(c, text)
            if (f)
                return f
        }
        return null
    }
    function press(text) {
        const b = byText(t.Window.window.contentItem, text)
        if (!b)
            say("no button " + text, false)
        else
            click(b)
    }
    function shot(name) { return () => { console.warn("shot", name, Hub.backend.grab(out + "/" + name + ".png")) } }
    function say(what, good) { console.warn(good ? "ok  " : "FAIL", what) }
    function claude() { return Hub.agents.claude }

    property var steps: [
        [1500, () => Hub.backend.login(Hub.backend.server, "ann", "x")],
        [2000, () => Hub.go("chat")],
        [1500, () => {
            const a = claude()
            say("to-dos: " + a.todos.length, a.todos.length === 4)
            say("work: " + a.work.map(w => w.id + ":" + w.status).join(" "), a.work.some(w => w.id === "s8" && w.status === "running" && w.steps === 3))
            say("procs: " + a.procs.length, a.procs.length === 1)
            shot("a01-panel")()
        }],
        [300, () => press("Write the flyer text")],
        [800, () => {
            const d = JSON.parse(Hub.backend.stepDetail("claude", "s8"))
            say("sub-agent chat: " + d.steps.length, d.steps.length === 3 && d.steps[0].kind === "said")
            shot("a02-subagent")()
        }],
        [300, () => press("Back")],
        [300, () => press("Rendering the flyer animation")],
        [800, shot("a03-render")],
        [300, () => press("Back")],
        [300, () => press("Hide the activity panel")],
        [600, () => { say("hidden", !Hub.activity); shot("a04-hidden")() }],
        [300, () => { const a = claude(); press("Activity · " + (a.work.filter(w => w.status === "running").length + a.procs.length)) }],
        [600, () => say("shown again", Hub.activity)]
    ]
    Timer {
        interval: 800
        running: true
        onTriggered: {
            if (t.n >= t.steps.length) {
                console.warn("activity: done")
                Qt.exit(0)
                return
            }
            const s = t.steps[t.n++]
            try { s[1]() } catch (e) { console.warn("FAIL step", t.n, e) }
            interval = t.n < t.steps.length ? t.steps[t.n][0] : 300
            restart()
        }
    }
}
