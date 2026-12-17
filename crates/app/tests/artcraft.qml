// Runs ArtCraft apps in the web view against a real hub with a new data folder (sign-in admin / admin).
// Development builds only:  AGENT_HUB_TEST=file://$PWD/tests/artcraft.qml agent-hub-app <folder with poster.png, for the pictures>
import QtQuick
import AgentHub

Item {
    id: t
    readonly property string out: Qt.application.arguments[1]
    property int n: 0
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
    function web(item) {
        if (item.entered !== undefined)
            return item
        for (const c of item.children || []) {
            const f = web(c)
            if (f)
                return f
        }
        return null
    }
    /// runs a script inside the app's own frame
    function inApp(js) { web(t.Window.window.contentItem).run("document.querySelector('iframe').contentWindow.eval(" + JSON.stringify(js) + ")") }
    function page() { return find(t.Window.window.contentItem, "page").item }
    function shot(name) { return () => console.warn("shot", name, Hub.backend.grab(out + "/" + name + ".png"), "page:", page().status || "", page().failed || "", "ready", page().ready, "file", page().current) }
    property var steps: [
        [1500, () => Hub.later(Hub.backend.login(Hub.backend.server, "admin", "admin"), r => console.warn("login:", r.error || "ok"))],
        [3000, () => Hub.act({ action: "projectCreate", name: "Test project" }, r => console.warn("project:", JSON.stringify(r).slice(0, 200)))],
        [3000, shot("r01-chat")],
        [500, () => { console.warn("project is", Hub.projectId, Hub.projectPath); Hub.backend.upload("file://" + out + "/poster.png", Hub.projectPath, Hub.projectId) }],
        [2500, () => Hub.go("apps")],
        [800, shot("r02-apps")],
        [500, () => Hub.go("app", { id: "wordcraft" })],
        [15000, shot("r03-wordcraft")],
        [100, () => inApp("parent.postMessage({type:'wordcraft:save',name:'saved.docx',bytes:new Uint8Array([1,2,3]).buffer},location.origin)")],
        [2000, () => console.warn("saved as", page().current, "|", page().status)],
        [100, () => inApp("parent.postMessage({type:'wordcraft:dirty',dirty:true},location.origin)")],
        [1000, () => { console.warn("dirty", Hub.dirty); Hub.go("files") }],
        [800, () => { console.warn("still in the app:", Hub.page); shot("r03b-unsaved")(); Hub.dirty = false }],
        [500, () => Hub.go("files")],
        [1500, () => Hub.go("app", { id: "photocraft", file: Hub.projectPath + "/poster.png" })],
        [22000, shot("r04-photocraft")],
        [100, () => inApp("const a=document.createElement('a');a.download='export.png';a.href=URL.createObjectURL(new Blob(['hi']));a.click()")],
        [2500, () => console.warn("download kept as", page().current, "|", page().status)],
        [500, () => Hub.go("files")],
        [1500, shot("r05-files")],
        [100, () => console.warn("RESTART-NOW live", Hub.live)],
        [6000, () => console.warn("after the stop: live", Hub.live)],
        [14000, () => console.warn("after the start: live", Hub.live, "stage", Hub.stage)],
        [300, shot("r06-reconnected")]
    ]
    Timer {
        interval: 800
        running: true
        onTriggered: {
            if (t.n >= t.steps.length) {
                console.warn("artcraft: done")
                Qt.exit(0)
                return
            }
            try { t.steps[t.n++][1]() } catch (e) { console.warn("step", t.n, "failed:", e) }
            interval = t.n < t.steps.length ? t.steps[t.n][0] : 500
            restart()
        }
    }
}
