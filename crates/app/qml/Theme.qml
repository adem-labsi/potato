// Colours and sizes of Agent Hub: the colours of the user's Zen browser (its default dark theme: #17171a
// chrome, #131313 behind pages, #1c1c1c dialogs) with their system accent, small radii.
pragma Singleton
import QtQuick
import QtCore
import AgentHub

QtObject {
    readonly property color bg: "#131313"
    readonly property color surface: "#17171a"
    readonly property color card: "#1c1c1c"
    readonly property color raised: "#2a2a2d"
    readonly property color muted: "#2e2e31"
    readonly property color strip: "#1f1f22"
    readonly property color tabActive: "#3a3a3d"
    readonly property color input: "#101010"
    readonly property color line: "#26262a"
    readonly property color lineStrong: "#3a3a3e"
    readonly property color dialogLine: "#454c4f"
    readonly property color dialogHead: "#1f1f22"

    readonly property color fg: "#fbfbfe"
    readonly property color fg2: "#c8c8cc"
    readonly property color fgMuted: "#8f8f9d"

    readonly property color accent: "#3daee9"
    /// text and marks drawn on the accent colour (dark, as the accent is light)
    readonly property color accentText: "#0b1a22"
    readonly property color accentHover: "#5cbaec"
    readonly property color select: "#3daee9"
    readonly property color accentSoft: "#64beed"
    readonly property color ok: "#3ecf8e"
    readonly property color info: "#64beed"
    readonly property color warn: "#f0a030"
    readonly property color danger: "#e5534b"
    readonly property color relay: "#b39dfa"
    readonly property color ring: "#64beed"
    readonly property color userBubble: "#1e3f51"
    readonly property color relayBubble: "#211c33"
    readonly property color error: "#fca5a5"
    // parts of an agent's reply, each with its colour and a label
    readonly property color finalTone: "#3ecf8e"
    readonly property color planTone: "#f0b24a"
    readonly property color agentTone: "#45c4d6"
    readonly property color folder: "#d9b45a"

    // the user's own font (the one their Zen browser uses), Inter and JetBrains Mono when it isn't installed
    readonly property var families: Qt.fontFamilies()
    readonly property string sans: families.indexOf("ComicShannsMono Nerd Font") >= 0 ? "ComicShannsMono Nerd Font" : "Inter"
    readonly property string mono: families.indexOf("ComicShannsMono Nerd Font Mono") >= 0 ? "ComicShannsMono Nerd Font Mono"
        : families.indexOf("JetBrains Mono") >= 0 ? "JetBrains Mono" : "monospace"
    // Text size (Account → Appearance, Ctrl + / Ctrl − / Ctrl 0): every font and the height of every row,
    // button and field that holds text grow with it. Kept between launches.
    readonly property var textScales: [0.9, 1, 1.1, 1.25, 1.4, 1.6, 1.8, 2]
    readonly property real textScale: store.textScale
    readonly property Settings store: Settings {
        location: StandardPaths.writableLocation(StandardPaths.GenericConfigLocation) + "/agent-hub/settings.conf"
        category: "appearance"
        property real textScale: 1
    }
    function setTextScale(v) { store.textScale = Math.max(textScales[0], Math.min(textScales[textScales.length - 1], v)) }
    /// one step bigger (+1) or smaller (-1) in textScales
    function stepText(d) {
        const i = textScales.findIndex(v => v >= textScale - 0.001)
        setTextScale(textScales[Math.max(0, Math.min(textScales.length - 1, (i < 0 ? textScales.length - 1 : i) + d))])
    }
    /// a size in pixels at the chosen text size
    function px(n) { return Math.round(n * textScale) }
    readonly property int xs: px(12)
    readonly property int sm: px(13)
    readonly property int md: px(13)
    readonly property int lg: px(15)
    readonly property int fast: 160

    /// `p` of colour a on top of b
    function mix(a, b, p) {
        return Qt.rgba(a.r * p + b.r * (1 - p), a.g * p + b.g * (1 - p), a.b * p + b.b * (1 - p), 1)
    }
    function fade(c, p) {
        return Qt.rgba(c.r, c.g, c.b, p)
    }
}
