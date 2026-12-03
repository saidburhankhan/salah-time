import QtQuick
import QtQuick.Controls
import QtQuick.Layouts

// A modal yes/no question over the window: a title, what will happen, and a
// confirm button (danger-tinted when `danger`). `confirmed` fires on yes.
Popup {
    id: dialog
    property var win
    property string title: ""
    property string message: ""
    property string confirmText: qsTr("Delete")
    property bool danger: true
    signal confirmed()
    function ask() { open() }
    function confirm() {
        close()
        confirmed()
    }
    parent: Overlay.overlay
    anchors.centerIn: parent
    width: Math.min(480, parent ? parent.width - 48 : 480)
    modal: true
    focus: true
    padding: 22
    closePolicy: Popup.CloseOnEscape | Popup.CloseOnPressOutside
    background: Rectangle {
        radius: theme.radius
        color: "#201f1b"
        border.color: "#34312a"
    }
    Overlay.modal: Rectangle { color: Qt.rgba(0, 0, 0, 0.5) }
    contentItem: ColumnLayout {
        spacing: 12
        Label {
            Layout.fillWidth: true
            text: dialog.title
            textFormat: Text.PlainText
            wrapMode: Text.WordWrap
            color: "#f1efe9"
            font.pixelSize: 17
            font.weight: Font.DemiBold
        }
        Label {
            Layout.fillWidth: true
            text: dialog.message
            textFormat: Text.PlainText
            wrapMode: Text.WordWrap
            color: "#c4c0b8"
            font.pixelSize: 14
            lineHeight: 1.15
        }
        RowLayout {
            Layout.topMargin: 6
            Layout.alignment: Qt.AlignRight
            spacing: 10
            AppButton {
                objectName: dialog.objectName + "Cancel"
                win: dialog.win
                text: qsTr("Cancel")
                onClicked: dialog.close()
            }
            Button {
                id: yes
                objectName: dialog.objectName + "Confirm"
                text: dialog.confirmText
                implicitHeight: 40
                leftPadding: 16
                rightPadding: 16
                onClicked: dialog.confirm()
                contentItem: Label {
                    text: yes.text
                    textFormat: Text.PlainText
                    color: dialog.danger ? "#e7c2ba" : "#f1efe9"
                    horizontalAlignment: Text.AlignHCenter
                    verticalAlignment: Text.AlignVCenter
                    font.pixelSize: 14
                    font.weight: Font.Medium
                }
                background: Rectangle {
                    radius: theme.radius
                    color: dialog.danger ? (yes.down ? "#5a2a24" : "#47231e") : (yes.down ? "#3a372f" : "#2c2a24")
                    border.color: dialog.danger ? "#7d3b32" : "#4a463c"
                }
            }
        }
    }
}
