import QtQuick
import QtQuick.Controls
import QtQuick.Layouts
import "../controls"
import "../reports"
import "../reports/ReportText.js" as ReportText
import "../goals/GoalText.js" as GoalText

// The focus project, the review note and the page's one primary action.
ReportSection {
    id: review
    required property var page
    visible: page.due
    win: page.win
    title: qsTr("Review")
    Label {
        text: qsTr("Focus until the next review")
        color: page.win.muted
        font.pixelSize: 12
    }
    Flow {
        Layout.fillWidth: true
        spacing: 6
        ChoiceChip {
            win: page.win
            implicitHeight: 34
            text: qsTr("None")
            selected: page.focusId() === ""
            onClicked: page.setDraft("focus", "")
        }
        Repeater {
            model: page.due ? (page.current.horizon.projects || []) : []
            ChoiceChip {
                required property var modelData
                objectName: "checkpointFocus_" + modelData.id
                win: page.win
                implicitHeight: 34
                text: String(modelData.name || "")
                dotColor: modelData.color || "transparent"
                selected: page.focusId() === String(modelData.id)
                onClicked: page.setDraft("focus", String(modelData.id))
            }
        }
    }
    TextArea {
        objectName: "checkpointReviewNote"
        Layout.fillWidth: true
        Layout.preferredHeight: 90
        wrapMode: TextEdit.Wrap
        textFormat: TextEdit.PlainText
        placeholderText: qsTr("Review note (optional)")
        text: page.draftNow.note
        onTextChanged: if (text !== page.draftNow.note) page.setDraft("note", text)
    }
    // The form's one primary action, bottom right; what is missing on the left.
    RowLayout {
        Layout.fillWidth: true
        spacing: 12
        Label {
            Layout.fillWidth: true
            text: page.errorText || (page.complete ? ""
                : qsTr("Choose whether to renew or end the horizon."))
            textFormat: Text.PlainText
            wrapMode: Text.WordWrap
            color: page.errorText ? page.win.danger : page.win.muted
            font.pixelSize: 13
        }
        AppButton {
            objectName: "checkpointSave"
            win: page.win
            role: "primary"
            text: page.saving ? qsTr("Saving…") : qsTr("Save review")
            enabled: page.complete && !page.saving
            onClicked: page.save()
        }
    }
}
