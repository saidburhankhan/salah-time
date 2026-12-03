import QtQuick
import QtQuick.Controls
import QtQuick.Layouts
import "../controls"

// The title and action buttons of the entry form.
RowLayout {
    required property var form
    Layout.fillWidth: true
    Layout.preferredHeight: 72
    Layout.leftMargin: 22
    Layout.rightMargin: 22
    Label {
        text: form.win.page === 1 ? (form.item.id ? qsTr("Edit routine") : qsTr("New routine"))
            : form.backlog
            ? (form.item.id ? qsTr("Edit backlog task") : qsTr("New backlog task"))
            : (form.item.id ? qsTr("Edit entry") : qsTr("New entry"))
        color: form.win.text
        font.pixelSize: 20
        font.weight: Font.DemiBold
        Layout.fillWidth: true
    }
    AppButton {
        win: form.win
        visible: !!form.item.id
        enabled: !form.saving
        text: form.confirming ? qsTr("Confirm delete") : qsTr("Delete")
        onClicked: {
            if (form.confirming) {
                form.confirmDelete()
            } else {
                form.confirming = true
            }
        }
    }
    AppButton {
        win: form.win
        enabled: !form.saving
        text: form.createdId ? qsTr("Close") : qsTr("Cancel")
        onClicked: form.win.entryVisible = false
    }
    AppButton {
        win: form.win
        visible: !form.pendingTask
        text: qsTr("Save & add another")
        enabled: form.canSubmit
        onClicked: form.submitTitle(true)
    }
    AppButton {
        win: form.win
        visible: !form.resourceRejected
        text: form.saving ? qsTr("Saving…") : form.pendingTask && form.saveError ? qsTr("Retry") : qsTr("Save  ↵")
        primary: true
        enabled: form.canSubmit
        onClicked: form.submitTitle(false)
    }
}
