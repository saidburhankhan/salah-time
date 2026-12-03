import QtQuick
import QtQuick.Controls
import QtQuick.Layouts
import "../controls"
import "ReportText.js" as ReportText
import "../goals/GoalText.js" as GoalText

// Past checkpoint reviews, newest first: the horizon and checkpoint, the day
// it was held, the horizon decision, focus project, note and each goal's
// decision (its label, kind, an adjusted tier and the note). With
// `editable` each review can be edited (note, focus, goal decisions,
// horizon decision and renew length) and deleted behind a confirm; editing
// or deleting changes only the review's record (recorded tiers are kept).
ColumnLayout {
    id: history
    property var win
    property var reviews: []
    property bool editable: false
    property bool showHorizon: true
    readonly property var decisionChoices: ["keep", "adjust", "end", "replace"]
    spacing: 12
    Repeater {
        model: history.reviews
        ColumnLayout {
            id: review
            required property var modelData
            readonly property string reviewId: String(modelData.id || "")
            property bool editing: false
            property bool saving: false
            property string errorText: ""
            // Edit drafts.
            property var draftDecisions: []
            property string draftHorizonDecision: ""
            property string draftFocus: ""
            objectName: "checkpointReviewRow_" + reviewId
            Layout.fillWidth: true
            spacing: 4

            function startEdit() {
                draftDecisions = (modelData.decisions || []).map(d => ({ goal_id: d.goal_id, label: d.label,
                    kind: d.kind, decision: d.decision, note: d.note || "", floor: d.floor, target: d.target,
                    ceiling: d.ceiling, recorded: d.decision }))
                draftHorizonDecision = String(modelData.horizon_decision || "")
                draftFocus = String(modelData.focus_project_id || "")
                noteArea.text = String(modelData.note || "")
                lengthField.text = modelData.renew_length_days ? String(modelData.renew_length_days) : ""
                errorText = ""
                editing = true
            }
            function setDecision(index, key, value) {
                var next = draftDecisions.slice()
                next[index] = Object.assign({}, next[index])
                next[index][key] = value
                draftDecisions = next
            }
            function save() {
                var fields = {
                    note: noteArea.text,
                    focus_project_id: draftFocus,
                    decisions: draftDecisions.map(function(d) {
                        var row = { goal_id: d.goal_id, decision: d.decision, note: d.note }
                        // An adjust that stays an adjust keeps its recorded tier.
                        if (d.decision === "adjust" && d.recorded === "adjust" && d.target !== null && d.target !== undefined) {
                            row.target = d.target
                            if (d.floor !== null && d.floor !== undefined) row.floor = d.floor
                            if (d.ceiling !== null && d.ceiling !== undefined) row.ceiling = d.ceiling
                        }
                        return row
                    })
                }
                if (modelData.final || modelData.horizon_decision) fields.horizon_decision = draftHorizonDecision
                if (draftHorizonDecision === "renew") fields.renew_length_days = lengthField.text
                errorText = ""
                saving = true
                backend.editCheckpointReview(reviewId, fields)
            }
            function headline() {
                var m = modelData
                var parts = []
                if (history.showHorizon) parts.push(String(m.horizon_name || ""))
                parts.push((m.final ? qsTr("Final checkpoint %1") : qsTr("Checkpoint %1")).arg(m.checkpoint))
                parts.push(qsTr("held %1").arg(history.win.dateLabel(m.day)))
                return parts.join("  ·  ")
            }
            // The horizon's projects (derived from its goals) for the focus
            // choice, plus the review's own focus when it is no longer one.
            function focusChoices() {
                var list = ((backend.horizonById(String(modelData.horizon_id || "")) || {}).projects || []).slice()
                var focus = modelData.focus_project
                if (focus && !list.some(p => String(p.id) === String(focus.id))) list.push(focus)
                return list
            }
            function decisionText(d) {
                var tier = ""
                if (d.decision === "adjust" && d.target !== null && d.target !== undefined)
                    tier = "  " + [d.floor !== null && d.floor !== undefined ? String(d.floor) : "—", String(d.target),
                                   d.ceiling !== null && d.ceiling !== undefined ? String(d.ceiling) : "—"].join(" / ")
                return [String(d.label || qsTr("Goal")), GoalText.kindText(d.kind)].filter(Boolean).join("  ·  ")
                    + "  ·  " + ReportText.decisionText(d.decision) + tier + (d.note ? "  —  " + d.note : "")
            }
            function horizonDecisionText() {
                var m = modelData
                if (m.horizon_decision === "renew")
                    return m.renew_length_days ? qsTr("Renewed for %1 days").arg(m.renew_length_days) : qsTr("Renewed, open-ended")
                if (m.horizon_decision === "end") return qsTr("Horizon ended")
                return ""
            }
            Connections {
                target: backend
                function onCheckpointReviewFinished(kind, ok, message) {
                    if (!review.saving || (kind !== "edit" && kind !== "remove")) return
                    review.saving = false
                    if (ok) review.editing = false
                    else review.errorText = message
                }
            }

            RowLayout {
                Layout.fillWidth: true
                spacing: 10
                Label {
                    Layout.fillWidth: true
                    text: review.headline()
                    textFormat: Text.PlainText
                    elide: Text.ElideRight
                    color: history.win.text
                    font.pixelSize: 13
                    font.weight: Font.DemiBold
                }
                AppButton {
                    objectName: "checkpointReviewEdit_" + review.reviewId
                    visible: history.editable && !review.editing
                    win: history.win
                    compact: true
                    text: qsTr("Edit")
                    onClicked: review.startEdit()
                }
            }
            Label {
                visible: !review.editing && (review.horizonDecisionText() !== "" || !!review.modelData.focus_project)
                Layout.fillWidth: true
                text: [review.horizonDecisionText(),
                       review.modelData.focus_project ? qsTr("Focus: %1").arg(review.modelData.focus_project.name) : ""]
                      .filter(Boolean).join("  ·  ")
                textFormat: Text.PlainText
                color: review.modelData.horizon_decision ? history.win.stateYellow : history.win.muted
                font.pixelSize: 12
            }
            Repeater {
                model: review.editing ? [] : (review.modelData.decisions || [])
                Label {
                    required property var modelData
                    objectName: "checkpointReviewDecision_" + String(modelData.goal_id)
                    Layout.fillWidth: true
                    text: review.decisionText(modelData)
                    textFormat: Text.PlainText
                    wrapMode: Text.WordWrap
                    color: history.win.text
                    font.pixelSize: 12
                }
            }
            Label {
                visible: !review.editing && !!review.modelData.note
                Layout.fillWidth: true
                text: String(review.modelData.note || "")
                textFormat: Text.PlainText
                wrapMode: Text.WordWrap
                color: history.win.muted
                font.pixelSize: 12
            }

            // Editing: goal decisions, horizon decision, focus and note.
            ColumnLayout {
                visible: review.editing
                Layout.fillWidth: true
                Layout.leftMargin: 12
                spacing: 6
                Repeater {
                    model: review.editing ? review.draftDecisions : []
                    RowLayout {
                        id: decisionRow
                        required property var modelData
                        required property int index
                        Layout.fillWidth: true
                        spacing: 6
                        Label {
                            Layout.preferredWidth: 160
                            text: String(decisionRow.modelData.label || "")
                                + (decisionRow.modelData.kind ? "  ·  " + GoalText.kindText(decisionRow.modelData.kind) : "")
                            textFormat: Text.PlainText
                            elide: Text.ElideRight
                            color: history.win.text
                            font.pixelSize: 13
                        }
                        Repeater {
                            model: history.decisionChoices
                            ChoiceChip {
                                required property string modelData
                                objectName: "checkpointReviewEditDecision_" + review.reviewId + "_" + decisionRow.index + "_" + modelData
                                win: history.win
                                implicitHeight: 30
                                text: ReportText.decisionText(modelData)
                                selected: decisionRow.modelData.decision === modelData
                                onClicked: review.setDecision(decisionRow.index, "decision", modelData)
                            }
                        }
                        TextField {
                            Layout.fillWidth: true
                            placeholderText: qsTr("Note (optional)")
                            text: decisionRow.modelData.note
                            onTextEdited: review.setDecision(decisionRow.index, "note", text)
                        }
                    }
                }
                RowLayout {
                    visible: review.modelData.final || !!review.modelData.horizon_decision
                    spacing: 6
                    Label { text: qsTr("Horizon"); color: history.win.muted; font.pixelSize: 13; Layout.preferredWidth: 140 }
                    Repeater {
                        model: ["renew", "end"]
                        ChoiceChip {
                            required property string modelData
                            objectName: "checkpointReviewEditHorizon_" + review.reviewId + "_" + modelData
                            win: history.win
                            implicitHeight: 30
                            text: ReportText.decisionText(modelData)
                            selected: review.draftHorizonDecision === modelData
                            onClicked: review.draftHorizonDecision = modelData
                        }
                    }
                    TextField {
                        id: lengthField
                        objectName: "checkpointReviewEditLength_" + review.reviewId
                        visible: review.draftHorizonDecision === "renew"
                        Layout.preferredWidth: 150
                        placeholderText: qsTr("days (empty: ∞)")
                        validator: IntValidator { bottom: 1; top: 36500 }
                    }
                }
                Flow {
                    Layout.fillWidth: true
                    spacing: 6
                    Label { text: qsTr("Focus"); color: history.win.muted; font.pixelSize: 13; width: 140; height: 30; verticalAlignment: Text.AlignVCenter }
                    ChoiceChip {
                        win: history.win
                        implicitHeight: 30
                        text: qsTr("None")
                        selected: review.draftFocus === ""
                        onClicked: review.draftFocus = ""
                    }
                    Repeater {
                        model: review.editing ? review.focusChoices() : []
                        ChoiceChip {
                            required property var modelData
                            win: history.win
                            implicitHeight: 30
                            text: String(modelData.name || "")
                            dotColor: modelData.color ? modelData.color : "transparent"
                            selected: review.draftFocus === String(modelData.id)
                            onClicked: review.draftFocus = String(modelData.id)
                        }
                    }
                }
                TextArea {
                    id: noteArea
                    objectName: "checkpointReviewEditNote_" + review.reviewId
                    Layout.fillWidth: true
                    Layout.preferredHeight: 70
                    wrapMode: TextEdit.Wrap
                    textFormat: TextEdit.PlainText
                    placeholderText: qsTr("Review note (optional)")
                }
                // Delete (red) on the left; Cancel and Save on the right.
                RowLayout {
                    Layout.fillWidth: true
                    spacing: 8
                    AppButton {
                        objectName: "checkpointReviewDelete_" + review.reviewId
                        enabled: !review.saving
                        win: history.win
                        role: "destructive"
                        text: qsTr("Delete")
                        onClicked: deleteDialog.ask()
                    }
                    Item { Layout.fillWidth: true }
                    AppButton {
                        win: history.win
                        text: qsTr("Cancel")
                        onClicked: review.editing = false
                    }
                    AppButton {
                        objectName: "checkpointReviewSave_" + review.reviewId
                        win: history.win
                        role: "primary"
                        enabled: !review.saving
                        text: qsTr("Save review")
                        onClicked: review.save()
                    }
                }
            }
            Label {
                visible: review.errorText !== ""
                Layout.fillWidth: true
                text: review.errorText
                textFormat: Text.PlainText
                wrapMode: Text.WordWrap
                color: history.win.danger
                font.pixelSize: 12
            }

            ConfirmDialog {
                id: deleteDialog
                objectName: "checkpointReviewDeleteDialog_" + review.reviewId
                win: history.win
                title: qsTr("Delete this checkpoint review?")
                message: qsTr("Only the review's record is removed. Goals it adjusted or ended, a horizon it ended and a successor it created stay as they are; the checkpoint can be due again while the horizon runs.")
                onConfirmed: {
                    review.errorText = ""
                    review.saving = true
                    backend.removeCheckpointReview(review.reviewId)
                }
            }
        }
    }
}
