// Colours and sizes of Agent Hub: neutral charcoal chrome, small radii, ArtCraft blue for actions.
pragma Singleton
import QtQuick
import AgentHub

QtObject {
    readonly property color bg: "#1b1b1b"
    readonly property color surface: "#242424"
    readonly property color card: "#2d2d2d"
    readonly property color raised: "#3d3d3d"
    readonly property color muted: "#3a3a3a"
    readonly property color strip: "#383838"
    readonly property color tabActive: "#545454"
    readonly property color input: "#161616"
    readonly property color line: "#2f2f2f"
    readonly property color lineStrong: "#4a4a4a"
    readonly property color dialogLine: "#555555"
    readonly property color dialogHead: "#4b4b4b"

    readonly property color fg: "#ededed"
    readonly property color fg2: "#c9c9c9"
    readonly property color fgMuted: "#9a9a9a"

    readonly property color accent: "#4074e0"
    readonly property color accentHover: "#4f82ec"
    readonly property color select: "#336bde"
    readonly property color accentSoft: "#7992f0"
    readonly property color ok: "#3ecf8e"
    readonly property color info: "#6f9bff"
    readonly property color warn: "#f0a030"
    readonly property color danger: "#e5534b"
    readonly property color relay: "#b39dfa"
    readonly property color ring: "#8fb3ff"
    readonly property color userBubble: "#2c3d63"
    readonly property color relayBubble: "#3a3157"
    readonly property color error: "#fca5a5"
    // parts of an agent's reply, each with its colour and a label
    readonly property color finalTone: "#3ecf8e"
    readonly property color planTone: "#f0b24a"
    readonly property color agentTone: "#45c4d6"
    readonly property color folder: "#d9b45a"

    readonly property string sans: "Inter"
    readonly property string mono: Qt.fontFamilies().indexOf("JetBrains Mono") >= 0 ? "JetBrains Mono" : "monospace"
    readonly property int xs: 12
    readonly property int sm: 13
    readonly property int md: 13
    readonly property int lg: 15
    readonly property int fast: 160

    /// `p` of colour a on top of b
    function mix(a, b, p) {
        return Qt.rgba(a.r * p + b.r * (1 - p), a.g * p + b.g * (1 - p), a.b * p + b.b * (1 - p), 1)
    }
    function fade(c, p) {
        return Qt.rgba(c.r, c.g, c.b, p)
    }
}
