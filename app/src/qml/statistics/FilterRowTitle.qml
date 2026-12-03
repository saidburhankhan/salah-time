import QtQuick
import QtQuick.Controls
import QtQuick.Layouts

// The left-hand title of one FilterBar row.
Label {
    property var win
    color: win.muted
    font.family: win.mono
    font.pixelSize: 11
    Layout.preferredWidth: 76
    Layout.alignment: Qt.AlignTop
    Layout.topMargin: 14
}
