// Colours and sizes of Agent Hub: near-black chrome, small radii, ArtCraft blue for actions.
pragma Singleton
import QtQuick
import QtCore
import AgentHub

QtObject {
    readonly property color bg: "#050505"
    readonly property color surface: "#0a0a0a"
    readonly property color card: "#101010"
    readonly property color raised: "#1c1c1c"
    readonly property color muted: "#191919"
    readonly property color strip: "#161616"
    readonly property color tabActive: "#2a2a2a"
    readonly property color input: "#000000"
    readonly property color line: "#171717"
    readonly property color lineStrong: "#262626"
    readonly property color dialogLine: "#2e2e2e"
    readonly property color dialogHead: "#202020"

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
    readonly property color userBubble: "#172240"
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
