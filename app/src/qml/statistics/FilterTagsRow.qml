import QtQuick
import QtQuick.Controls
import QtQuick.Layouts
import "../controls"

// The Tags row of the FilterBar.
RowLayout {
    id: root
    required property var bar
    visible: bar.showTags
    spacing: 8
    FilterRowTitle {
        win: bar.win
        text: qsTr("TAGS")
    }
    Flow {
        objectName: "statsTagList"
        Layout.fillWidth: true
        spacing: 8
        ChoiceChip {
            win: bar.win
            text: qsTr("All")
            selected: bar.tagId === ""
            onClicked: bar.setFilter("tag", "")
        }
        ChoiceChip {
            objectName: "statsTag_none"
            win: bar.win
            text: qsTr("No tag")
            selected: bar.tagId === "none"
            onClicked: bar.setFilter("tag", "none")
        }
        Repeater {
            model: bar.tagChoices
            ChoiceChip {
                required property var modelData
                objectName: "statsTag_" + modelData.id
                win: bar.win
                text: String(modelData.name || "")
                dotColor: String(modelData.color || "transparent")
                selected: bar.tagId === String(modelData.id)
                onClicked: bar.setFilter("tag", String(modelData.id))
            }
        }
    }
}
