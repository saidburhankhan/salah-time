import QtQuick
import QtQuick.Controls

// The shared tooltip card the charts show on hover (statsTooltip).
Rectangle {
    id: tip
    property var win
    objectName: "statsTooltip"
    z: 3000
    visible: false
    property alias text: tipLabel.text
    width: Math.min(win.width - 24, tipLabel.implicitWidth + 24)
    height: tipLabel.implicitHeight + 20
    radius: 7
    color: "#35322c"
    border.color: "#575249"
    Label {
        id: tipLabel
        width: parent.width - 24
        wrapMode: Text.Wrap
        textFormat: Text.PlainText
        anchors.centerIn: parent
        color: win.text
        font.family: win.mono
        font.pixelSize: 11
    }
}
