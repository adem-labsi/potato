import QtQuick
import QtQuick.Controls.Basic
import QtQuick.Layouts
import QtMultimedia
import AgentHub

// Plays a video or sound from the hub.
Rectangle {
    id: root
    property bool video: true
    property alias source: player.source
    readonly property size natural: player.metaData.value(MediaMetaData.Resolution) || Qt.size(16, 9)
    implicitHeight: (video ? out.height : 0) + 36
    radius: 5
    color: "#000000"
    clip: true
    MediaPlayer {
        id: player
        audioOutput: AudioOutput { id: audio }
        videoOutput: out
        onSourceChanged: if (source != "") play()
    }
    VideoOutput {
        id: out
        visible: root.video
        width: parent.width
        height: Math.min(420, width * (root.natural.width > 0 ? root.natural.height / root.natural.width : 9 / 16))
        TapHandler { onTapped: bar.toggle() }
    }
    T {
        visible: player.error !== MediaPlayer.NoError
        anchors.centerIn: out
        width: parent.width - 24
        horizontalAlignment: Text.AlignHCenter
        wrapMode: Text.Wrap
        text: "This file can't be played here: " + player.errorString
        color: Theme.fgMuted
    }
    RowLayout {
        id: bar
        function toggle() { player.playbackState === MediaPlayer.PlayingState ? player.pause() : player.play() }
        anchors.bottom: parent.bottom
        width: parent.width
        height: Theme.px(36)
        spacing: 8
        Btn {
            Layout.leftMargin: 4
            small: true
            ghost: true
            iconOnly: true
            iconName: player.playbackState === MediaPlayer.PlayingState ? "pause" : "play"
            text: player.playbackState === MediaPlayer.PlayingState ? "Pause" : "Play"
            onClicked: bar.toggle()
        }
        T { text: Hub.elapsed(player.position) + " / " + Hub.elapsed(player.duration); font.pixelSize: Theme.px(11); color: Theme.fg2 }
        Slider {
            Layout.fillWidth: true
            to: Math.max(1, player.duration)
            value: player.position
            onMoved: player.setPosition(value)
            Accessible.name: "Position"
        }
        Slider {
            Layout.preferredWidth: 70
            Layout.rightMargin: 8
            value: 1
            onMoved: audio.volume = value
            Accessible.name: "Volume"
        }
    }
}
