import QtQuick
import QtQuick.Controls
import QtQuick.Layouts
import "../controls"
import "../goals"
import "../resources"

// The right column of the entry form: preview, routine end, outcome test, goals and attachments.
ColumnLayout {
    id: root
    required property var form
    required property var fields
    property alias attachments: attachments
    Layout.preferredWidth: 340
    Layout.minimumWidth: 280
    Layout.maximumWidth: 360
    Layout.fillHeight: true
    EntryPreviewCard {
        form: root.form
        goalText: fields.goalText
        visible: !form.backlog
        Layout.fillWidth: true
        height: 285
    }
    ColumnLayout {
        visible: form.existingRoutine && !form.convertingRoutine
        Layout.fillWidth: true
        enabled: !form.saving
        Label {
            visible: !!form.endDay || form.endDayEdited
            Layout.fillWidth: true
            text: form.endDay
                ? (form.endDayEdited ? qsTr("Last day after saving · %1") : qsTr("Last day · %1"))
                    .arg(form.win.shortDate(form.endDay))
                : qsTr("The routine will resume when saved.")
            textFormat: Text.PlainText
            color: form.win.muted
            wrapMode: Text.WordWrap
        }
        Flow {
            Layout.fillWidth: true
            spacing: 6
            AppButton {
                objectName: "editorEndRoutine"
                win: form.win
                text: form.endDay ? qsTr("Change end date") : qsTr("End routine")
                onClicked: form.win.openRoutineEnd({
                    id: form.item.id, title: fields.titleText,
                    day: form.item.startDay, end_day: form.endDay
                }, day => form.setEndDay(day))
            }
            AppButton {
                visible: !!form.endDay
                win: form.win
                text: qsTr("Resume")
                onClicked: form.setEndDay("")
            }
        }
    }
    ChoiceChip {
        objectName: "editorOutcomeTest"
        visible: form.outcomeAllowed
        win: form.win
        implicitHeight: 34
        text: (form.outcomeTest ? "✓ " : "") + qsTr("Outcome test")
        selected: form.outcomeTest
        onClicked: form.outcomeTest = !form.outcomeTest
    }
    Label {
        visible: form.confirming && form.existingRoutine
        Layout.fillWidth: true
        text: qsTr("Choose End routine to stop future occurrences and keep the routine in Ended.")
        color: form.win.muted
        wrapMode: Text.WordWrap
    }
    AppButton {
        objectName: "routineResources"
        visible: form.win.page === 1 && !!form.item.id
        win: form.win
        text: qsTr("Notes, links & reminders")
        onClicked: form.win.openResources("item", form.item.id, form.item.title)
    }
    // Goals for an existing task; a new task has no id to scope one to.
    ScrollView {
        visible: !!form.item.id
        Layout.fillWidth: true
        Layout.fillHeight: true
        Layout.topMargin: 6
        contentWidth: availableWidth
        clip: true
        GoalsSection {
            width: parent.width
            win: form.win
            scopeKind: "item"
            taskMetrics: form.item.metrics ?? null
            scopeId: form.item.id ? String(form.item.id) : ""
        }
    }
    ScrollView {
        id: newResourcesScroll
        visible: !form.item.id
        Layout.fillWidth: true
        Layout.fillHeight: true
        contentWidth: availableWidth
        clip: true
        ColumnLayout {
            width: newResourcesScroll.availableWidth
            NewTaskResources {
                id: attachments
                Layout.fillWidth: true
                win: form.win
                visible: !form.resourceRejected
                enabled: !form.pendingTask
            }
            Loader {
                Layout.fillWidth: true
                active: form.resourceRejected
                visible: active
                sourceComponent: ResourceForm {
                    objectName: "rejectedAttachment"
                    win: form.win
                    submitLabel: qsTr("Save attachment")
                    cancelLabel: qsTr("Skip attachment")
                    Component.onCompleted: {
                        load(form.remaining[0].fields)
                        serverError = form.saveError
                    }
                    onSubmitted: fields => form.correctAttachment(fields)
                    onCancelled: form.advanceAttachments()
                }
            }
        }
    }
    Label {
        visible: !!form.saveError && !form.resourceRejected
        Layout.fillWidth: true
        text: form.saveError
        textFormat: Text.PlainText
        color: form.win.text
        wrapMode: Text.Wrap
    }
}
