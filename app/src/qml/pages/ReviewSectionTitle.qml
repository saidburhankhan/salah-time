import QtQuick
import QtQuick.Controls

Label {
    property var win
    color: win.text
    font.pixelSize: 16
    font.weight: Font.DemiBold
    textFormat: Text.PlainText
}
