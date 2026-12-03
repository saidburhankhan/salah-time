import QtQuick
import QtQuick.Controls
import QtQuick.Layouts
import "../controls"

// The Projects and Epics rows of the FilterBar.
ColumnLayout {
    required property var bar
    spacing: 14

    RowLayout {
        Layout.fillWidth: true
        spacing: 8
        FilterRowTitle {
            win: bar.win
            text: qsTr("PROJECTS")
        }
        Flow {
            objectName: "statsProjectList"
            Layout.fillWidth: true
            spacing: 8
            ChoiceChip {
                win: bar.win
                text: qsTr("All")
                selected: bar.projectId === ""
                onClicked: bar.setFilter("project", "")
            }
            ChoiceChip {
                objectName: "statsProject_none"
                win: bar.win
                text: qsTr("No project")
                selected: bar.projectId === "none"
                onClicked: bar.setFilter("project", "none")
            }
            Repeater {
                model: bar.projectChoices
                ChoiceChip {
                    required property var modelData
                    objectName: "statsProject_" + String(modelData.id)
                    win: bar.win
                    text: bar.win.reportLabel(String(modelData.name || ""), modelData.archived)
                    dotColor: String(modelData.color || "transparent")
                    selected: bar.projectId === String(modelData.id)
                    onClicked: bar.setFilter("project", String(modelData.id))
                }
            }
        }
    }

    RowLayout {
        visible: bar.epicChoices.length > 0
        Layout.fillWidth: true
        spacing: 8
        FilterRowTitle {
            win: bar.win
            text: qsTr("EPICS")
        }
        Flow {
            objectName: "statsEpicList"
            Layout.fillWidth: true
            spacing: 8
            ChoiceChip {
                win: bar.win
                text: qsTr("All")
                selected: bar.epicId === ""
                onClicked: bar.setFilter("epic", "")
            }
            Repeater {
                model: bar.epicChoices
                ChoiceChip {
                    required property var modelData
                    objectName: "statsEpic_" + String(modelData.id)
                    win: bar.win
                    text: bar.epicLabel(modelData)
                    selected: bar.epicId === String(modelData.id)
                    onClicked: bar.setFilter("epic", String(modelData.id))
                }
            }
            ChoiceChip {
                objectName: "statsEpic_none"
                win: bar.win
                text: qsTr("No epic")
                selected: bar.epicId === "none"
                onClicked: bar.setFilter("epic", "none")
            }
        }
    }
}
