import QtQuick
import QtQuick.Controls
import QtQuick.Controls.Basic as Basic
import QtQuick.Layouts
import "../controls"

// The Tasks row of the FilterBar: a search box and the task chips.
ColumnLayout {
    id: root
    required property var bar
    visible: bar.scopedTasks.length > 0
    spacing: 14

    RowLayout {
        Layout.fillWidth: true
        spacing: 8
        FilterRowTitle {
            win: bar.win
            text: qsTr("TASKS")
        }
        ColumnLayout {
            Layout.fillWidth: true
            Basic.TextField {
                id: taskSearchField
                objectName: "statsTaskSearch"
                Layout.preferredWidth: 240
                Layout.preferredHeight: allTasksChip.implicitHeight
                topInset: allTasksChip.topInset
                bottomInset: allTasksChip.bottomInset
                placeholderText: qsTr("Search tasks")
                text: bar.taskSearch
                font.pixelSize: 14
                leftPadding: 14
                rightPadding: 14
                color: bar.win.text
                placeholderTextColor: bar.win.muted
                selectionColor: bar.win.selectedFillPressed
                selectedTextColor: bar.win.selectedText
                background: Rectangle {
                    radius: Math.max(6, theme.radius)
                    color: bar.win.panel
                    border.color: taskSearchField.activeFocus ? bar.win.selectedBorder : bar.win.border
                }
                onTextEdited: bar.taskSearch = text
            }
            ScrollView {
                id: taskScroll
                Layout.fillWidth: true
                Layout.preferredHeight: Math.min(taskChips.implicitHeight, 136)
                contentWidth: availableWidth
                clip: true
                Flow {
                    id: taskChips
                    objectName: "statsTaskList"
                    width: taskScroll.availableWidth
                    spacing: 8
                    ChoiceChip {
                        id: allTasksChip
                        objectName: "statsTaskAll"
                        win: bar.win
                        text: qsTr("All")
                        selected: bar.itemId === ""
                        onClicked: bar.setFilter("item", "")
                    }
                    Repeater {
                        model: bar.matchingTasks
                        ChoiceChip {
                            required property var modelData
                            win: bar.win
                            objectName: "statsTask_" + modelData.id
                            text: bar.taskLabel(modelData)
                            selected: bar.itemId === String(modelData.id)
                            onClicked: bar.setFilter("item", String(modelData.id))
                        }
                    }
                }
            }
        }
    }
}
