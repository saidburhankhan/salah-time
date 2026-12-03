import QtQuick
import QtQuick.Controls
import QtQuick.Layouts
import "../controls"

// The Group and Columns chip rows of the General table.
ColumnLayout {
    required property var table
    spacing: 12

    RowLayout {
        Layout.fillWidth: true
        spacing: 8
        FilterRowTitle {
            win: table.win
            text: qsTr("GROUP")
        }
        Flow {
            Layout.fillWidth: true
            spacing: 8
            Repeater {
                model: table.groups
                ChoiceChip {
                    required property var modelData
                    objectName: "tableGroup_" + modelData.id
                    win: table.win
                    text: modelData.name
                    selected: table.group === modelData.id
                    onClicked: table.setGroup(modelData.id)
                }
            }
        }
    }

    RowLayout {
        Layout.fillWidth: true
        spacing: 8
        FilterRowTitle {
            win: table.win
            text: qsTr("COLUMNS")
        }
        Flow {
            Layout.fillWidth: true
            spacing: 8
            Repeater {
                model: table.columns
                ChoiceChip {
                    required property var modelData
                    objectName: "tableColumn_" + modelData.id
                    win: table.win
                    text: String(modelData.name || modelData.id)
                    selected: table.hidden.indexOf(String(modelData.id)) < 0
                    onClicked: table.toggleColumn(String(modelData.id))
                }
            }
        }
    }
}
