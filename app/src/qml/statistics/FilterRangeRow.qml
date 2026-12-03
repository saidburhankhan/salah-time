import QtQuick
import QtQuick.Controls
import QtQuick.Controls.Basic as Basic
import QtQuick.Layouts
import "../controls"

// The Range row of the FilterBar: 7, 28, 90 days or a custom from/to.
ColumnLayout {
    id: root
    required property var bar
    property alias fromField: fromField
    property alias toField: toField
    visible: bar.showRange
    spacing: 14

    RowLayout {
        objectName: "statsRangeList"
        visible: bar.showRange
        Layout.fillWidth: true
        spacing: 8
        FilterRowTitle {
            win: bar.win
            text: qsTr("RANGE")
        }
        Flow {
            Layout.fillWidth: true
            spacing: 8
            Row {
                spacing: 8
                height: bar.range === 0 ? customDates.implicitHeight : implicitHeight
                Repeater {
                    model: [7, 28, 90]
                    ChoiceChip {
                        required property int modelData
                        anchors.verticalCenter: parent.verticalCenter
                        win: bar.win
                        text: qsTr("%1 days").arg(modelData)
                        selected: bar.range === modelData
                        onClicked: bar.setRange(modelData)
                    }
                }
                ChoiceChip {
                    objectName: "statsCustomChip"
                    anchors.verticalCenter: parent.verticalCenter
                    win: bar.win
                    text: qsTr("Custom")
                    selected: bar.range === 0
                    onClicked: bar.startCustom()
                }
            }
            Row {
                id: customDates
                visible: bar.range === 0
                spacing: 8
                TextField {
                    id: fromField
                    width: 130
                    text: bar.customFrom
                    placeholderText: "YYYY-MM-DD"
                    Accessible.name: qsTr("Start date")
                    font.family: bar.win.mono
                    function submitForm() { bar.setCustom(text, toField.text) }
                    function cancelForm() { bar.cancelDateRange() }
                }
                Label {
                    anchors.verticalCenter: parent.verticalCenter
                    text: "–"
                    color: bar.win.muted
                }
                TextField {
                    id: toField
                    objectName: "filterEndDate"
                    width: 130
                    text: bar.customTo
                    placeholderText: "YYYY-MM-DD"
                    Accessible.name: qsTr("End date")
                    font.family: bar.win.mono
                    function submitForm() { bar.setCustom(fromField.text, text) }
                    function cancelForm() { bar.cancelDateRange() }
                }
            }
        }
    }

    Label {
        visible: bar.showRange && bar.range === 0 && bar.rangeError !== ""
        text: bar.rangeError
        textFormat: Text.PlainText
        color: "#df9986"
    }
}
