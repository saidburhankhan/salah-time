import QtQuick
import QtQuick.Controls
import QtQuick.Layouts
import "../controls"

// The Cancel, Skip, Save and Save & Done buttons of the session prompt.
RowLayout {
    required property var prompt
    visible: !prompt.editingEntry
    Layout.fillWidth: true
    spacing: 10
    Item {
        Layout.fillWidth: true
    }
    AppButton {
        win: prompt.win
        text: qsTr("Cancel")
        enabled: !prompt.editingEntry && !prompt.waiting
        onClicked: prompt.cancel()
    }
    AppButton {
        objectName: "sessionSkipButton"
        visible: prompt.mode === "done"
        win: prompt.win
        enabled: !prompt.waiting
        text: qsTr("Skip")
        onClicked: prompt.save(true)
    }
    AppButton {
        objectName: "sessionSaveButton"
        win: prompt.win
        primary: true
        enabled: prompt.canSave
        text: prompt.mode === "done" ? qsTr("Done") : qsTr("Save")
        onClicked: prompt.save(false)
    }
    AppButton {
        objectName: "sessionSaveDoneButton"
        visible: prompt.pauseMode && prompt.itemId !== ""
        win: prompt.win
        enabled: prompt.canSave
        text: qsTr("Save & Done")
        onClicked: prompt.save(false, true)
    }
}
