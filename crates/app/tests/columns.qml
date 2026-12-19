// Side-by-side chats as scrolling columns, short picture paths in replies, and waiting messages sent together.
// Development builds only:  AGENT_HUB_TEST=file://$PWD/tests/columns.qml agent-hub-app <folder for the pictures>
import QtQuick
import QtTest
import AgentHub

Item {
    id: t
    readonly property string out: Qt.application.arguments[1]
    property int n: 0
    property real x0: 0
    TestEvent { id: ev }
    function key(k, mod) { ev.keyClick(k, mod || Qt.NoModifier, -1) }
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
    function win() { return t.Window.window.contentItem }
    function strip() { return find(win(), "strip") }
    function say(what, good) { console.warn(good ? "ok  " : "FAIL", what) }
    function shot(name) { return () => { console.warn("shot", name, Hub.backend.grab(out + "/" + name + ".png")) } }
    function said() { return Hub.agents.claude.lastId }

    property var steps: [
        [1500, () => Hub.backend.login(Hub.backend.server, "ann", "x")],
        [2500, () => { Hub.act({ action: "send", agentId: "claude", text: "make a task", background: true }); }],
        [1500, () => { say("tabs: " + Hub.tabs, Hub.tabs.length >= 3); Hub.split = true }],
        [800, () => { const s = strip(); say("strip wider than the window: " + s.contentWidth + " > " + s.width, s.contentWidth > s.width); shot("k01-columns")() }],
        [200, () => { Hub.show(Hub.tabs[0]); }],
        [600, () => { t.x0 = strip().contentX; win().forceActiveFocus(); key(Qt.Key_Right, Qt.ControlModifier | Qt.AltModifier) }],
        [300, () => key(Qt.Key_Right, Qt.ControlModifier | Qt.AltModifier)],
        [700, () => { say("Ctrl+Alt+Right focuses the next column: " + Hub.current, Hub.current === Hub.tabs[2]); say("the strip followed: " + strip().contentX, strip().contentX > t.x0); shot("k02-moved")() }],
        [200, () => key(Qt.Key_R, Qt.ControlModifier | Qt.AltModifier)],
        [700, () => { say("Ctrl+Alt+R widens it", find(win(), "strip") && Math.abs(strip().contentX + strip().width - strip().contentWidth) < 2); shot("k03-wider")() }],
        [200, () => { const s = strip(); t.x0 = s.contentX; ev.mouseWheel(s, s.width / 2, s.height / 2, Qt.NoButton, Qt.ShiftModifier, 0, 120, -1) }],
        [500, () => say("Shift+wheel scrolls the strip: " + t.x0 + " -> " + strip().contentX, strip().contentX < t.x0)],
        [200, () => { const s = strip(); t.x0 = s.contentX; ev.mouseWheel(s, s.width / 2, s.height / 2, Qt.NoButton, Qt.NoModifier, -120, 0, -1) }],
        [500, () => say("a sideways wheel scrolls the strip: " + t.x0 + " -> " + strip().contentX, strip().contentX > t.x0)],
        [200, () => { Hub.split = false }],
        [500, () => { say("one chat again", !strip().visible); shot("k04-one")() }],
        [200, () => Hub.findInProject("poster.png", p => say("short path found: " + p, p === "projects/garden-shop/poster.png"))],
        [800, () => Hub.openLink("hub:rel:poster.png")],
        [1500, shot("k05-picture")],
        [200, () => key(Qt.Key_Escape)],
        [300, () => { Hub.show("claude"); Hub.act({ action: "send", agentId: "claude", text: "first" }) }],
        [600, () => { Hub.act({ action: "send", agentId: "claude", text: "second", queue: true }); Hub.act({ action: "send", agentId: "claude", text: "third", queue: true }) }],
        [600, shot("k06-waiting")],
        [9000, () => { const m = Hub.backend.messageText("claude", ""); say("queue empty: " + Hub.agents.claude.queue.length, Hub.agents.claude.queue.length === 0); shot("k07-together")() }]
    ]
    Timer {
        interval: 800
        running: true
        onTriggered: {
            if (t.n >= t.steps.length) {
                console.warn("screens: done")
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
