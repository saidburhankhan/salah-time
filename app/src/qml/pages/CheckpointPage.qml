import QtQuick
import QtQuick.Controls
import QtQuick.Layouts
import "../controls"
import "../reports"
import "../reports/ReportText.js" as ReportText

// The checkpoint review: every goal whose checkpoint is due, reviewed
// together. Per goal the checkpoint, the earlier ones it passes, outcome-test
// values against the previous checkpoint, adherence and minutes since it, the
// allowed decisions (renew with a new length or open-ended) and a note; then
// one review note and the focus project. Save sends one checkpoint.review.
// Past reviews follow.
ScrollView {
    id: page
    objectName: "checkpointPage"
    required property var win
    readonly property var pending: backend.checkpointPending
    readonly property var goals: pending.goals || []
    readonly property bool due: !!pending.available && goals.length > 0
    // Drafts by membership id: {decision, note, length, open}.
    property var drafts: ({})
    property string reviewNote: ""
    property string focusId: ""
    property bool saving: false
    property string errorText: ""
    property bool savedOnce: false
    readonly property bool complete: due && goals.every(g => !!(drafts[g.membership_id] || {}).decision)
    clip: true
    contentWidth: availableWidth

    function open() {
        backend.loadCheckpointPending()
        backend.loadHorizon()
    }
    function draft(id) { return drafts[id] || { decision: "", note: "", length: "", open: false } }
    function setDraft(id, key, value) {
        var next = Object.assign({}, drafts)
        var row = Object.assign({}, draft(id))
        row[key] = value
        next[id] = row
        drafts = next
    }
    function save() {
        if (!complete || saving) return
        errorText = ""
        var rows = goals.map(function(g) {
            var d = draft(g.membership_id)
            return { membership_id: g.membership_id, checkpoint: g.checkpoint, decision: d.decision,
                     note: d.note, renew_length_days: d.length, renew_open: d.open }
        })
        saving = true
        backend.saveCheckpointReview(rows, reviewNote, focusId)
    }
    // Focus candidates: the horizon's open member projects.
    readonly property var focusChoices: {
        var members = (backend.horizon.members || []).filter(m => !m.left_on)
        return members.map(m => m.project)
    }

    onVisibleChanged: if (visible) open()
    onPendingChanged: {
        if (!focusId && pending.focus) focusId = String(pending.focus.id)
    }
    Connections {
        target: backend
        function onCheckpointReviewFinished(ok, message) {
            page.saving = false
            page.errorText = ok ? "" : message
            if (ok) {
                page.drafts = ({})
                page.reviewNote = ""
                page.savedOnce = true
            }
        }
    }

    ColumnLayout {
        width: page.availableWidth
        spacing: 14

        RowLayout {
            Layout.fillWidth: true
            spacing: 12
            Label {
                text: page.pending.horizon && page.pending.horizon.day
                    ? qsTr("Day %1").arg(page.pending.horizon.day) : ""
                textFormat: Text.PlainText
                color: page.win.text
                font.pixelSize: 18
                font.weight: Font.DemiBold
            }
            Label {
                Layout.fillWidth: true
                text: [page.pending.last_review ? qsTr("Last review %1").arg(page.win.shortDate(page.pending.last_review.day)) : "",
                       page.pending.focus ? qsTr("Focus: %1").arg(page.pending.focus.name) : ""].filter(Boolean).join("  ·  ")
                textFormat: Text.PlainText
                color: page.win.muted
                font.pixelSize: 13
            }
        }

        Label {
            objectName: "checkpointNothingDue"
            visible: !page.due
            Layout.fillWidth: true
            text: backend.offlineMode ? qsTr("Connect to the daemon to review checkpoints.")
                : page.savedOnce ? qsTr("Review saved. No other checkpoint is due.")
                : qsTr("No checkpoint is due. The next one appears here on its day.")
            textFormat: Text.PlainText
            wrapMode: Text.WordWrap
            color: page.win.muted
        }

        Repeater {
            model: page.due ? page.goals : []
            ReportSection {
                id: goal
                required property var modelData
                readonly property var d: page.draft(modelData.membership_id)
                readonly property var compare: ReportText.compareTests(page.win, modelData.tests,
                    modelData.previous ? modelData.previous.tests : [])
                objectName: "checkpointGoal_" + modelData.membership_id
                win: page.win
                title: modelData.project.name
                dotColor: modelData.project.color || page.win.muted
                detail: ReportText.kindText(modelData.kind) + "  ·  "
                    + (modelData.length_days ? qsTr("goal day %1 / %2").arg(modelData.goal_day).arg(modelData.length_days)
                        : qsTr("goal day %1 / ∞").arg(modelData.goal_day))
                Label {
                    Layout.fillWidth: true
                    text: (goal.modelData.final ? qsTr("Final checkpoint: goal day %1 · %2") : qsTr("Checkpoint: goal day %1 · %2"))
                        .arg(goal.modelData.checkpoint).arg(page.win.shortDate(goal.modelData.date))
                        + ((goal.modelData.passed || []).length
                            ? "  ·  " + qsTr("also passes day %1").arg(goal.modelData.passed.join(", ")) : "")
                    textFormat: Text.PlainText
                    wrapMode: Text.WordWrap
                    color: goal.modelData.final ? "#c49a45" : page.win.text
                    font.pixelSize: 14
                    font.weight: Font.DemiBold
                }
                Label {
                    visible: !!goal.modelData.outcome
                    Layout.fillWidth: true
                    text: qsTr("Outcome: %1").arg(goal.modelData.outcome || "")
                    textFormat: Text.PlainText
                    wrapMode: Text.WordWrap
                    color: page.win.text
                    font.pixelSize: 13
                }
                RowLayout {
                    Layout.fillWidth: true
                    spacing: 12
                    Label {
                        text: qsTr("Since %1").arg(page.win.shortDate(goal.modelData.since))
                        textFormat: Text.PlainText
                        color: page.win.muted
                        font.pixelSize: 12
                    }
                    AdherenceBar {
                        Layout.fillWidth: true
                        win: page.win
                        adherence: goal.modelData.adherence || ({})
                        implicitHeight: 10
                    }
                    Label {
                        text: (goal.modelData.adherence && goal.modelData.adherence.scored
                                ? qsTr("%1 green").arg(ReportText.percent(goal.modelData.adherence.green_percent))
                                    + " · " + qsTr("%1 red").arg(ReportText.percent(goal.modelData.adherence.red_percent))
                                : qsTr("No scored days"))
                            + "  ·  " + page.win.durationText(goal.modelData.minutes)
                            + " · " + qsTr("%1 sessions").arg(goal.modelData.sessions || 0)
                        textFormat: Text.PlainText
                        color: page.win.text
                        font.pixelSize: 12
                        font.features: { "tnum": 1 }
                    }
                }
                // Outcome-test values now against the previous checkpoint's window.
                ColumnLayout {
                    Layout.fillWidth: true
                    visible: !!goal.modelData.previous && goal.compare.length > 0
                    spacing: 3
                    Label {
                        text: qsTr("Outcome tests: now vs checkpoint day %1").arg(goal.modelData.previous ? goal.modelData.previous.goal_day : 0)
                        textFormat: Text.PlainText
                        color: page.win.muted
                        font.pixelSize: 12
                    }
                    Repeater {
                        model: goal.compare
                        Label {
                            required property var modelData
                            text: modelData.name + "  " + modelData.now
                                + (goal.modelData.previous ? "  (" + qsTr("was %1").arg(modelData.before) + ")" : "")
                            textFormat: Text.PlainText
                            color: modelData.delta === null ? page.win.text
                                : modelData.delta > 0 ? "#6c9a64" : modelData.delta < 0 ? "#b5574a" : page.win.text
                            font.pixelSize: 13
                        }
                    }
                }
                TestList {
                    Layout.fillWidth: true
                    win: page.win
                    tests: goal.modelData.tests || []
                    emptyText: qsTr("No outcome test since the last checkpoint.")
                }
                Flow {
                    Layout.fillWidth: true
                    spacing: 6
                    Repeater {
                        model: goal.modelData.decisions || []
                        ChoiceChip {
                            required property string modelData
                            objectName: "checkpointDecision_" + goal.modelData.project.id + "_" + modelData
                            win: page.win
                            implicitHeight: 34
                            text: ReportText.decisionText(modelData)
                            selected: goal.d.decision === modelData
                            onClicked: page.setDraft(goal.modelData.membership_id, "decision", modelData)
                        }
                    }
                }
                RowLayout {
                    visible: goal.d.decision === "renew"
                    Layout.fillWidth: true
                    spacing: 8
                    Label {
                        text: goal.modelData.length_days ? qsTr("New length (default %1)").arg(goal.modelData.length_days) : qsTr("New length")
                        color: page.win.muted
                        font.pixelSize: 13
                    }
                    TextField {
                        objectName: "checkpointRenewLength_" + goal.modelData.project.id
                        Layout.preferredWidth: 110
                        enabled: !goal.d.open
                        validator: IntValidator { bottom: 1; top: 36500 }
                        text: goal.d.length
                        onTextEdited: page.setDraft(goal.modelData.membership_id, "length", text)
                    }
                    Label {
                        text: qsTr("days")
                        color: page.win.muted
                        font.pixelSize: 13
                    }
                    ChoiceChip {
                        win: page.win
                        implicitHeight: 34
                        text: qsTr("Open-ended")
                        selected: goal.d.open
                        onClicked: page.setDraft(goal.modelData.membership_id, "open", !goal.d.open)
                    }
                    Item { Layout.fillWidth: true }
                }
                TextField {
                    objectName: "checkpointNote_" + goal.modelData.project.id
                    Layout.fillWidth: true
                    placeholderText: qsTr("Note for this goal (optional)")
                    text: goal.d.note
                    onTextEdited: page.setDraft(goal.modelData.membership_id, "note", text)
                }
            }
        }

        ReportSection {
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
                    selected: page.focusId === ""
                    onClicked: page.focusId = ""
                }
                Repeater {
                    model: page.focusChoices
                    ChoiceChip {
                        required property var modelData
                        objectName: "checkpointFocus_" + modelData.id
                        win: page.win
                        implicitHeight: 34
                        text: modelData.name
                        dotColor: modelData.color || "transparent"
                        selected: page.focusId === String(modelData.id)
                        onClicked: page.focusId = String(modelData.id)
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
                text: page.reviewNote
                onTextChanged: if (text !== page.reviewNote) page.reviewNote = text
            }
            RowLayout {
                spacing: 12
                AppButton {
                    objectName: "checkpointSave"
                    win: page.win
                    primary: true
                    text: page.saving ? qsTr("Saving…") : qsTr("Save review")
                    enabled: page.complete && !page.saving
                    onClicked: page.save()
                }
                Label {
                    Layout.fillWidth: true
                    text: page.errorText || (page.complete ? "" : qsTr("Choose a decision for each goal."))
                    textFormat: Text.PlainText
                    wrapMode: Text.WordWrap
                    color: page.errorText ? "#b5574a" : page.win.muted
                    font.pixelSize: 13
                }
            }
        }

        ReportSection {
            objectName: "checkpointHistory"
            visible: backend.checkpointReviews.length > 0
            win: page.win
            title: qsTr("Past reviews")
            ReviewHistory {
                Layout.fillWidth: true
                win: page.win
                reviews: backend.checkpointReviews
            }
        }
        Item { Layout.preferredHeight: 12 }
    }
}
