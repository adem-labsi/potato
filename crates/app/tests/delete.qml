// Deletes a file with the mouse and a folder with the keyboard in the Files page of the mock server.
import QtQuick
import QtQuick.Controls.Basic
import QtTest
import AgentHub

Item {
    id: t
    readonly property string out: Qt.application.arguments[1]
    property int n: 0
    TestEvent { id: ev }
    function find(item, test) {
        if (item.visible && test(item))
            return item
        for (const c of item.children || []) {
            const f = find(c, test)
            if (f)
                return f
        }
        return null
    }
    function content() { return t.Window.window.contentItem }
    function press(text) { const is = x => x.text === text && x.clicked, i = find(Overlay.overlay, is) || find(content(), is); ev.mouseClick(i, i.width / 2, i.height / 2, Qt.LeftButton, Qt.NoModifier, -1) }
    function row(name) { return find(content(), x => x.hit && x.e && x.e.name === name) }
    function names(what) { console.warn(what, "doomed.txt", !!row("doomed.txt"), "doomed", !!row("doomed"), "page", Hub.page) }
    property var steps: [
        [1500, () => Hub.backend.login(Hub.backend.server, "ann", "x")],
        [2500, () => Hub.go("files")],
        [1500, () => { names("before"); Hub.backend.grab(out + "/d1-files.png"); press("Delete doomed.txt") }],
        [700, () => { Hub.backend.grab(out + "/d2-ask.png"); press("Cancel") }],
        [900, () => { names("cancelled"); press("Delete doomed.txt") }],
        [700, () => press("Delete")],
        [1500, () => { names("file deleted"); row("doomed").forceActiveFocus(); ev.keyClick(Qt.Key_Delete, Qt.NoModifier, -1) }],
        [700, () => { Hub.backend.grab(out + "/d3-folder.png"); press("Delete") }],
        [1500, () => { names("folder deleted"); Qt.exit(0) }]
    ]
    Timer {
        interval: 800
        running: true
        onTriggered: {
            interval = t.steps[t.n][0]
            try { t.steps[t.n++][1]() } catch (e) { console.warn("step", t.n, "failed:", e) }
            if (t.n < t.steps.length) {
                interval = t.steps[t.n][0]
                restart()
            }
        }
    }
}
