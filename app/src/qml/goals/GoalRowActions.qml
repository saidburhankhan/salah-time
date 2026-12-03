import QtQuick
import QtQuick.Controls
import QtQuick.Layouts
import "../controls"
import "GoalText.js" as GoalText

// The edit form's buttons: Delete and End with their confirms, Cancel and Save.
RowLayout {
    id: actions
    required property var row
    visible: row.editing
    Layout.fillWidth: true
    spacing: 8
    AppButton {
        objectName: "goalRemoveButton"
        visible: row.canRemove && row.confirming === ""
        win: row.win
        compact: true
        role: "destructive"
        text: qsTr("Delete")
        onClicked: {
            row.confirming = "delete"
            removeConfirm.forceActiveFocus()
        }
    }
    Item { visible: row.canRemove && row.confirming === ""; implicitWidth: 6 }
    AppButton {
        objectName: "goalEndButton"
        visible: !row.goal.ends_on && row.confirming === ""
        win: row.win
        compact: true
        text: qsTr("End")
        onClicked: {
            row.confirming = "end"
            endConfirm.forceActiveFocus()
        }
    }
    Label {
        visible: row.confirming !== ""
        text: row.confirming === "delete" ? qsTr("Delete this goal and its history?") : qsTr("End this goal today?")
        textFormat: Text.PlainText
        color: row.win.text
        font.pixelSize: 13
    }
    AppButton {
        id: removeConfirm
        objectName: "goalRemoveConfirm"
        function submitForm() { row.removeGoal() }
        function cancelForm() { row.confirming = "" }
        visible: row.confirming === "delete"
        win: row.win
        compact: true
        role: "destructive"
        text: qsTr("Delete goal")
        onClicked: row.removeGoal()
    }
    AppButton {
        id: endConfirm
        objectName: "goalEndConfirm"
        function submitForm() { row.endGoal() }
        function cancelForm() { row.confirming = "" }
        visible: row.confirming === "end"
        win: row.win
        compact: true
        text: qsTr("End goal")
        onClicked: row.endGoal()
    }
    AppButton {
        objectName: "goalConfirmKeep"
        visible: row.confirming !== ""
        win: row.win
        compact: true
        text: qsTr("Keep")
        onClicked: row.confirming = ""
    }
    Item { Layout.fillWidth: true }
    AppButton {
        objectName: "goalEditCancel"
        win: row.win
        compact: true
        text: qsTr("Cancel")
        onClicked: {
            row.confirming = ""
            row.editing = false
        }
    }
    AppButton {
        objectName: "goalEditSave"
        win: row.win
        compact: true
        role: "primary"
        text: qsTr("Save")
        enabled: row.validTarget && row.validScope
        onClicked: row.commitEdit()
    }
}
