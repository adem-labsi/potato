import QtQuick
import AgentHub

// Selectable text with links.
TextEdit {
    id: root
    property bool rich: true
    readOnly: true
    selectByMouse: true
    persistentSelection: false
    activeFocusOnPress: true
    textFormat: rich ? TextEdit.RichText : TextEdit.PlainText
    wrapMode: TextEdit.Wrap
    color: Theme.fg
    selectionColor: Theme.select
    selectedTextColor: Theme.accentText
    font.family: Theme.sans
    font.pixelSize: Theme.md
    onLinkActivated: href => Hub.openLink(href)
    onActiveFocusChanged: if (!activeFocus) deselect()
    HoverHandler {
        enabled: root.hoveredLink !== ""
        cursorShape: Qt.PointingHandCursor
    }
}
