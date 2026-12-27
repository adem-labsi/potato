import QtQuick
import QtQuick.Controls.Basic
import QtQuick.Layouts
import AgentHub

// Online services and the ArtCraft apps.
Flickable {
    id: root
    contentHeight: col.implicitHeight + 48
    boundsBehavior: Flickable.StopAtBounds
    clip: true
    ScrollBar.vertical: Bar {}
    readonly property int columns: Math.max(1, Math.floor((width - 24) / 290))
    function users(key, id) { return Hub.order.map(a => Hub.agents[a]).filter(a => a && (a[key] || []).includes(id)).map(a => a.name) }

    component Card: Rectangle {
        id: card
        property string name
        property string sub
        property string image
        property string purpose
        property string who
        property bool off: false
        property alias badge: badgeSlot.data
        default property alias actions: acts.data
        Layout.fillWidth: true
        Layout.fillHeight: true
        Layout.preferredWidth: 1
        implicitHeight: body.implicitHeight + 24
        opacity: off ? 0.6 : 1
        radius: 5
        color: Theme.card
        border.color: over.hovered ? Theme.lineStrong : "#3a3a3a"
        HoverHandler { id: over }
        ColumnLayout {
            id: body
            anchors.fill: parent
            anchors.margins: 12
            spacing: 8
            RowLayout {
                spacing: 12
                Image { visible: card.image !== ""; source: card.image; sourceSize: Qt.size(72, 72); Layout.preferredWidth: 36; Layout.preferredHeight: 36; mipmap: true }
                Avatar { visible: card.image === ""; text: card.name.slice(0, 2); service: true; width: Theme.px(36); height: Theme.px(36) }
                ColumnLayout {
                    spacing: 0
                    Layout.fillWidth: true
                    T { text: card.name; font.weight: Font.DemiBold }
                    T { text: card.sub; font.family: Theme.mono; font.pixelSize: Theme.px(11); color: Theme.fgMuted }
                }
                Row { id: badgeSlot }
            }
            T { text: card.purpose; wrapMode: Text.Wrap; font.pixelSize: Theme.sm; color: Theme.fg2; Layout.fillWidth: true; Layout.fillHeight: true; verticalAlignment: Text.AlignTop }
            RowLayout {
                spacing: 6
                Icon { name: "bot"; size: Theme.px(14); color: Theme.fgMuted }
                T { text: card.who; font.pixelSize: Theme.xs; color: Theme.fgMuted; elide: Text.ElideRight; Layout.fillWidth: true }
            }
            RowLayout { id: acts; spacing: 4 }
        }
    }

    ColumnLayout {
        id: col
        x: 16
        y: 16
        width: root.width - 32
        spacing: 24
        ColumnLayout {
            spacing: 4
            T { text: "Apps & services"; font.pixelSize: Theme.lg; font.weight: Font.DemiBold }
            T {
                Layout.fillWidth: true
                Layout.maximumWidth: 720
                wrapMode: Text.Wrap
                font.pixelSize: Theme.sm
                color: Theme.fgMuted
                text: "Agents drive these apps headlessly through MCP on the files of " + (Hub.project ? Hub.project.name : "the project") + ". Open any of them here to work on the same files yourself; they open from and save to this project."
            }
        }
        ColumnLayout {
            spacing: 8
            T { text: "Online services"; font.weight: Font.DemiBold; color: Theme.fg2 }
            GridLayout {
                columns: root.columns
                rowSpacing: 8
                columnSpacing: 8
                Layout.fillWidth: true
                Repeater {
                    model: Hub.connectors
                    Card {
                        id: service
                        required property var modelData
                        readonly property var names: root.users("connectors", modelData.id)
                        name: modelData.name
                        sub: modelData.url.replace(/^https?:\/\//, "").split("/")[0]
                        purpose: modelData.purpose
                        who: (names.length ? names.join(", ") : "No agent uses it") + " · uses your " + modelData.name + " credits"
                        badge: Badge { text: service.modelData.connected ? "Connected" : "Not connected"; tone: service.modelData.connected ? "ok" : "" }
                        Badge { visible: !Hub.admin; text: service.modelData.connected ? "Managed by an admin" : "An admin can connect it" }
                        Btn {
                            visible: Hub.admin
                            small: true
                            primary: !service.modelData.connected
                            iconName: service.modelData.connected ? "refresh" : "login"
                            text: service.modelData.connected ? "Reconnect" : "Connect " + service.modelData.name
                            tip: "Sign in with your browser"
                            onClicked: Hub.openHubPage("/api/connectors/start?id=" + service.modelData.id)
                        }
                        Btn {
                            visible: Hub.admin && service.modelData.connected
                            small: true
                            ghost: true
                            danger: true
                            text: "Disconnect"
                            onClicked: Hub.confirm("Disconnect " + service.modelData.name + "? Agents will lose access until you connect again.", "Disconnect", () => Hub.act({ action: "disconnect", id: service.modelData.id }), true)
                        }
                        Btn { small: true; ghost: true; text: "Site"; onClicked: Hub.openWeb(service.modelData.site) }
                    }
                }
                // keeps cards the same width in unfilled rows
                Repeater {
                    model: Math.max(0, root.columns - Hub.connectors.length)
                    Item { Layout.fillWidth: true; Layout.preferredWidth: 1 }
                }
            }
        }
        Repeater {
            model: ["Documents", "Video & audio", "Design & images"]
            ColumnLayout {
                id: group
                required property string modelData
                readonly property var list: Hub.apps.filter(a => a.group === modelData)
                visible: list.length > 0
                spacing: 8
                T { text: group.modelData; font.weight: Font.DemiBold; color: Theme.fg2 }
                GridLayout {
                    columns: root.columns
                    rowSpacing: 8
                    columnSpacing: 8
                    Layout.fillWidth: true
                    Repeater {
                        model: group.list
                        Card {
                            id: app
                            required property var modelData
                            readonly property var names: root.users("apps", modelData.id)
                            name: modelData.name
                            sub: modelData.version ? "v" + modelData.version : "not installed"
                            image: Hub.iconOf(modelData)
                            purpose: modelData.purpose
                            off: !modelData.installed
                            who: names.length ? names.join(", ") : "No agent uses it"
                            Btn { visible: app.modelData.webInstalled; small: true; primary: true; iconName: "external"; text: "Open"; onClicked: Hub.go("app", { id: app.modelData.id, name: app.modelData.name }) }
                            Btn { visible: app.modelData.webInstalled; small: true; ghost: true; text: "In browser"; tip: "Open " + app.modelData.name + " in your web browser"; onClicked: Hub.openHubPage("/artcraft/" + app.modelData.id + "/") }
                            Badge { visible: !app.modelData.webInstalled; text: app.modelData.installed ? "Agents only" : "Rebuild the container to install"; tone: app.modelData.installed ? "" : "warn" }
                        }
                    }
                    Repeater {
                        model: Math.max(0, root.columns - group.list.length)
                        Item { Layout.fillWidth: true; Layout.preferredWidth: 1 }
                    }
                }
            }
        }
    }
}
