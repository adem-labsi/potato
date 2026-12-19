// Uses the chat against the mock server: menus, queue, background tasks, plan mode, past chats.
// Development builds only:  AGENT_HUB_TEST=file://$PWD/tests/chat.qml agent-hub-app <folder for the pictures>
import QtQuick
import QtTest
import AgentHub

Item {
    id: t
    readonly property string out: Qt.application.arguments[1]
    readonly property string p: "projects/garden-shop/"
    property int n: 0
    TestEvent { id: ev }
    function key(k, mod) { ev.keyClick(k, mod || Qt.NoModifier, -1) }
    function click(item) { ev.mouseClick(item, item.width / 2, item.height / 2, Qt.LeftButton, Qt.NoModifier, -1) }
    function byText(item, text) {
        if (item.visible && item.text === text && item.clicked)
            return item
        for (const c of item.children || []) {
            const f = byText(c, text)
            if (f)
                return f
        }
        return null
    }
    function press(text) { click(byText(t.Window.window.contentItem, text)) }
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
    function page() { return find(t.Window.window.contentItem, "page").item }
    function shot(name) { return () => { console.warn("shot", name, Hub.backend.grab(out + "/" + name + ".png")) } }

    function box() { return find(t.Window.window.contentItem, "composer") }
    function items() { return page().composer.items.map(i => i.name) }
    function say(what, good) { console.warn(good ? "ok  " : "FAIL", what) }
    function type(text) { for (const c of text) ev.keyClickChar(c, Qt.NoModifier, -1) }
    function claude() { return Hub.agents.claude }

    // each entry: how long to wait first, and what to do
    property var steps: [
        [1500, () => Hub.backend.login(Hub.backend.server, "ann", "x")],
        [2500, shot("c01-chat")],
        [200, () => { const l = page().shown; say("one chat over the whole width", l.length === 1) }],
        [200, () => { box().text = ""; t.Window.window.contentItem.forceActiveFocus(); key(Qt.Key_Slash) }],
        [400, () => { say("/ opens the menu: " + items().length, box().text === "/" && items().length > 12); shot("c02-slash")() }],
        [100, () => type("co")],
        [300, () => { say("filtered: " + items(), items().slice(0, 4).join() === "copy,compact,context,code-review"); shot("c03-filter")() }],
        [100, () => { key(Qt.Key_Down); key(Qt.Key_Tab) }],
        [300, () => say("Tab completes", box().text === "/compact ")],
        [100, () => { box().text = ""; type("/eff") }],
        [300, () => key(Qt.Key_Return)],
        [300, () => { say("values: " + items(), box().text === "/effort " && items().length === 6); shot("c04-values")(); key(Qt.Key_Down); key(Qt.Key_Down); key(Qt.Key_Down); key(Qt.Key_Return) }],
        [600, () => say("effort set: " + claude().options.effort, claude().options.effort === "high" && box().text === "")],
        [100, () => { box().text = ""; type("look at @po") }],
        [600, () => { say("files: " + items(), items().join() === "poster.png,report.docx"); shot("c05-files")(); key(Qt.Key_Return) }],
        [300, () => say("file attached", page().composer.attached.length === 1 && box().text === "look at ")],
        [100, () => { page().composer.attached = []; box().text = ""; type("/"); }],
        [300, () => { key(Qt.Key_Escape) }],
        [300, () => { say("Esc closes the menu", items().length === 0); box().text = ""; key(Qt.Key_Up) }],
        [300, () => { say("Up brings back: " + box().text, box().text === "Great! And a flyer?"); box().text = "" }],
        [100, () => type("First")],
        [700, () => { key(Qt.Key_Return) }],
        [700, () => { say("working", claude().busy); type("Second") }],
        [200, () => { shot("c06-busy")(); key(Qt.Key_Return) }],
        [300, () => type("Third")],
        [200, () => key(Qt.Key_Return)],
        [400, () => { say("queued: " + claude().queue.length, claude().queue.length === 2 && box().text === ""); shot("c07-queue")() }],
        [100, () => type("Count every picture")],
        [200, () => key(Qt.Key_B, Qt.ControlModifier)],
        [600, () => { say("background tab", Hub.tabs.includes("claude~1") && Hub.current === "claude"); Hub.show("claude~1") }],
        [400, () => { shot("c08-task")(); Hub.show("claude") }],
        [100, () => Hub.act({ action: "stop", id: "claude~1" })],
        [1200, shot("c09-after-task")],
        [26000, () => { say("queue ran", claude().queue.length === 0 && !claude().busy); say("order", Hub.mine("claude").length >= 5) }],
        [300, shot("c10-done")],
        [300, () => { const l = find(t.Window.window.contentItem, "chat:claude"); l.stick = false; l.positionViewAtIndex(2, ListView.Beginning) }],
        [600, shot("c11-reply")],
        [300, () => { const l = find(t.Window.window.contentItem, "chat:claude"); l.contentY += 520 }],
        [600, shot("c12-reply-more")],
        [100, () => { box().text = ""; type("/plan") }],
        [300, () => key(Qt.Key_Return)],
        [500, () => { say("plan mode", claude().options.mode === "plan"); type("Plan it") }],
        [300, () => key(Qt.Key_Return)],
        [12000, shot("c13-plan")],
        [200, () => { Hub.split = true }],
        [600, shot("c14-split")],
        [200, () => { Hub.split = false }],
        [800, () => press("Past chats")],
        [800, shot("c15-past")],
        [200, () => key(Qt.Key_Escape)],
        [400, () => press("New chat")],
        [700, shot("c16-empty")]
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
