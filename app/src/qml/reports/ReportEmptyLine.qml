import QtQuick
import QtQuick.Controls
import QtQuick.Layouts

// One muted sentence under a report section's title ("none yet").
Label {
    property var win
    Layout.fillWidth: true
    textFormat: Text.PlainText
    wrapMode: Text.WordWrap
    color: win.muted
    font.pixelSize: 13
}
