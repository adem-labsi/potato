import QtQuick
import QtWebEngine
import AgentHub

// The web view an ArtCraft app runs in, signed in with a one-time ticket. artcraft-glue.js does the rest.
WebEngineView {
    id: root
    property var config
    property bool entered: false
    signal message(var m)
    readonly property string origin: Hub.backend.server
    function run(js) { runJavaScript(js) }
    function start() {
        Hub.request("POST", "/api/ticket", {}, r => {
            if (r.ticket)
                url = origin + "/api/enter?ticket=" + r.ticket + "&next=" + encodeURIComponent("/api/health")
            else
                message({ type: "failed", error: r.error || "The app could not be opened." })
        })
    }
    backgroundColor: Theme.bg
    profile: WebEngineProfile {
        offTheRecord: true
        onDownloadRequested: d => {
            d.cancel()
            Hub.notice = "This download can't be saved from here. Use the app's own save or export."
        }
    }
    settings.javascriptCanAccessClipboard: true
    settings.javascriptCanPaste: true
    settings.webGLEnabled: true
    settings.fullScreenSupportEnabled: true
    onLoadingChanged: info => {
        if (info.status === WebEngineView.LoadSucceededStatus && !entered && String(url).endsWith("/api/health")) {
            entered = true
            runJavaScript(Hub.backend.glue() + "\nhubGlueStart(" + JSON.stringify(config) + ")")
        } else if (info.status === WebEngineView.LoadFailedStatus && !entered) {
            message({ type: "failed", error: "The app could not be loaded: " + info.errorString })
        }
    }
    onJavaScriptConsoleMessage: (level, text) => {
        if (text.startsWith("hub:"))
            message(JSON.parse(text.slice(4)))
    }
    // only the hub's own pages in here; everything else goes to the system browser
    onNavigationRequested: r => {
        const u = String(r.url)
        if (!u.startsWith(origin + "/") && !/^(blob|data|about):/.test(u)) {
            r.reject()
            Hub.openWeb(u)
        }
    }
    onNewWindowRequested: r => Hub.openWeb(String(r.requestedUrl))
    onPermissionRequested: p => {
        const ok = [WebEnginePermission.PermissionType.ClipboardReadWrite, WebEnginePermission.PermissionType.MediaAudioCapture, WebEnginePermission.PermissionType.LocalFontsAccess]
        ok.includes(p.permissionType) ? p.grant() : p.deny()
    }
    onRenderProcessTerminated: message({ type: "failed", error: "The app stopped unexpectedly. Go back and open it again." })
}
