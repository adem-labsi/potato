import QtQuick
import QtQuick.Layouts
import AgentHub

ColumnLayout {

    spacing: 8
    T {
        Layout.leftMargin: 16
        Layout.topMargin: 14
        text: (Hub.project ? Hub.project.name : "") + " · Files"
        font.pixelSize: Theme.lg
        font.weight: Font.DemiBold
    }
    FileBrowser {
        Layout.fillWidth: true
        Layout.fillHeight: true
        Layout.margins: 16
        Layout.topMargin: 4
    }
}
