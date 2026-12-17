// Walks through every screen against the mock server and saves what our own window shows.
// Development builds only:  AGENT_HUB_TEST=file://$PWD/tests/screens.qml agent-hub-app <folder for the pictures>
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

    property var steps: [
        [1500, shot("01-login")],
        [2500, () => Hub.later(Hub.backend.login(Hub.backend.server, "ann", "wrong"), r => console.warn("wrong password:", r.error))],
        [2500, () => Hub.backend.login(Hub.backend.server, "ann", "x")],
        [300, shot("02-chat")],
        [1200, () => find(t.Window.window.contentItem, "composer").text = "see /ref"],
        [300, shot("03-refpicker")],
        [400, () => page().refPicker.close()],
        [400, () => { press("A6"); press("Map"); press("QR code") }],
        [300, shot("03b-question")],
        [900, () => press("Send answers")],
        [300, shot("03c-answered")],
        [100, () => find(t.Window.window.contentItem, "composer").text = "Show me a run"],
        [2600, () => key(Qt.Key_Return)],
        [900, shot("04-working")],
        [9000, shot("05-streaming")],
        [300, shot("06-after-run")],
        [1500, () => Hub.agentDialog = "claude"],
        [300, shot("07-agent-dialog")],
        [500, () => Hub.agentDialog = ""],
        [100, () => t.Window.window.contentItem.forceActiveFocus()],
        [200, () => key(Qt.Key_Slash)],
        [100, () => console.warn("slash focuses the message box:", find(t.Window.window.contentItem, "composer").activeFocus)],
        [1500, () => key(Qt.Key_2, Qt.AltModifier)],
        [300, shot("08-files")],
        [1500, () => Hub.viewerAsked([{ root: "me", path: p + "poster.png", name: "poster.png", size: 1000 }, { root: "me", path: p + "logo.svg", name: "logo.svg" }], 0)],
        [300, shot("09-viewer")],
        [500, () => { key(Qt.Key_Right); key(Qt.Key_Plus); shot("09b-viewer-keys")(); key(Qt.Key_Escape) }],
        [1500, () => Hub.go("chat")],
        [1500, () => { Hub.backend.upload("file://" + out + "/up", p + "incoming", Hub.projectId) }],
        [300, shot("10-uploading")],
        [1200, () => Hub.go("apps")],
        [300, shot("11-apps")],
        [1500, () => Hub.go("users")],
        [300, shot("12-users")],
        [800, () => page().adder.begin()],
        [300, shot("13-user-add")],
        [500, () => page().adder.close()],
        [800, () => page().deleter.begin(page().users[1])],
        [300, shot("14-user-delete")],
        [500, () => page().deleter.close()],
        [1000, () => Hub.go("account")],
        [300, shot("15-account")],
        [1000, () => Hub.go("projects")],
        [300, shot("16-projects")],
        [800, () => Hub.confirm("Delete project “Garden shop” with its folder and chats? This cannot be undone.", "Delete", () => {}, true)],
        [1800, shot("17-confirm")],
        [1800, () => Hub.go("project", { id: "p1" })],
        [300, shot("18-project")]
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
            interval = s[0]
            try { s[1]() } catch (e) { console.warn("step", t.n, "failed:", e) }
            restart()
        }
    }
}
