import QtQuick
import QtQuick.Controls
import QtQuick.Layouts
import "../controls"
import "../reports"
import "../reports/ReportText.js" as ReportText
import "../goals/GoalText.js" as GoalText

// The checkpoint review, one per horizon checkpoint. A selector picks the
// horizon when several are due. For the selected horizon: its checkpoint
// (and the earlier ones it passes), adherence since the previous one and
// the outcome-test values against the previous checkpoint; then per goal of
// the horizon its periods' states in the window and a decision (keep /
// adjust / end / replace, default keep) with a note, where Adjust opens the
// goal's floor / target / ceiling in place; at the final checkpoint the
// horizon decision (renew with a new length or open-ended, or end); then the
// focus project and a review note. Save sends one checkpoint.review. Past
// reviews follow, each editable and deletable.
ScrollView {
    id: page
    objectName: "checkpointPage"
    required property var win
    readonly property var pending: backend.checkpointPending
    readonly property var dueList: pending.horizons || []
    // The horizon shown ("" follows the first due one).
    property string selectedId: ""
    readonly property var current: {
        for (var i = 0; i < dueList.length; i++)
            if (String(dueList[i].horizon.id) === selectedId) return dueList[i]
        return dueList.length ? dueList[0] : null
    }
    readonly property string currentId: current ? String(current.horizon.id) : ""
    readonly property bool due: !!current
    // Drafts by horizon id: {decisions: {goal_id: {decision, note, floor,
    // target, ceiling}},
    // horizonDecision, length, open, note, focus}.
    property var drafts: ({})
    property bool saving: false
    property string errorText: ""
    property bool savedOnce: false
    readonly property var draftNow: draftFor(currentId)
    readonly property bool complete: due && (!current.final || draftNow.horizonDecision !== "")
    readonly property var shownReviews: backend.checkpointReviews || []
    clip: true
    contentWidth: availableWidth

    function open() {
        backend.loadCheckpointPending()
        backend.loadHorizons()
    }
    function draftFor(id) {
        var d = drafts[id] || {}
        return { decisions: d.decisions || {}, horizonDecision: d.horizonDecision || "", length: d.length || "",
                 open: !!d.open, note: d.note || "", focus: d.focus !== undefined ? d.focus : null }
    }
    function setDraft(key, value) {
        var next = Object.assign({}, drafts)
        var row = draftFor(currentId)
        row[key] = value
        next[currentId] = row
        drafts = next
    }
    function decisionOf(goalId) {
        var d = draftNow.decisions[goalId]
        return d ? d.decision : "keep"
    }
    function noteOf(goalId) {
        var d = draftNow.decisions[goalId]
        return d ? d.note : ""
    }
    function tierOf(goalId, key) {
        var d = draftNow.decisions[goalId]
        return d && d[key] !== undefined && d[key] !== null ? String(d[key]) : ""
    }
    function bound(value) { return value === null || value === undefined ? "" : String(value) }
    // Adjust starts from the goal's current tier.
    function setDecision(goalId, key, value, goal) {
        var decisions = Object.assign({}, draftNow.decisions)
        var row = Object.assign({ decision: "keep", note: "" }, decisions[goalId] || {})
        row[key] = value
        if (key === "decision" && value === "adjust" && row.target === undefined && goal) {
            row.floor = goal.direction === "at_most" ? "" : bound(goal.floor)
            row.target = bound(goal.target)
            row.ceiling = bound(goal.ceiling)
        }
        decisions[goalId] = row
        setDraft("decisions", decisions)
    }
    // The focus project: the draft's, else the horizon's current focus.
    function focusId() {
        if (draftNow.focus !== null) return draftNow.focus
        return current && current.focus ? String(current.focus.id) : ""
    }
    function save() {
        if (!complete || saving) return
        errorText = ""
        var d = draftNow
        var review = {
            horizon_id: currentId,
            checkpoint: current.checkpoint,
            final: !!current.final,
            decisions: (current.goals || []).map(function(g) {
                var id = String(g.id)
                var row = { goal_id: id, decision: decisionOf(id), note: noteOf(id) }
                if (row.decision === "adjust") {
                    row.floor = tierOf(id, "floor")
                    row.target = tierOf(id, "target")
                    row.ceiling = tierOf(id, "ceiling")
                }
                return row
            }),
            horizon_decision: current.final ? d.horizonDecision : "",
            renew_length_days: d.length,
            renew_open: d.open,
            note: d.note,
            focus_project_id: focusId()
        }
        saving = true
        backend.saveCheckpointReview(review)
    }

    onVisibleChanged: if (visible) open()
    Connections {
        target: backend
        function onCheckpointReviewFinished(kind, ok, message) {
            if (kind !== "review") return
            page.saving = false
            page.errorText = ok ? "" : message
            if (ok) {
                var next = Object.assign({}, page.drafts)
                delete next[page.currentId]
                page.drafts = next
                page.savedOnce = true
            }
        }
    }

    ColumnLayout {
        width: page.availableWidth
        spacing: 14

        // Several horizons due: pick one.
        RowLayout {
            objectName: "checkpointHorizonSelector"
            visible: page.dueList.length > 1
            Layout.fillWidth: true
            spacing: 8
            Label {
                text: qsTr("Due")
                color: page.win.muted
                font.pixelSize: 13
            }
            Repeater {
                model: page.dueList
                ChoiceChip {
                    required property var modelData
                    objectName: "checkpointHorizon_" + modelData.horizon.id
                    win: page.win
                    implicitHeight: 34
                    text: String(modelData.horizon.name || "") + "  ·  " + qsTr("checkpoint %1").arg(modelData.checkpoint)
                    selected: page.currentId === String(modelData.horizon.id)
                    onClicked: page.selectedId = String(modelData.horizon.id)
                }
            }
            Item { Layout.fillWidth: true }
        }

        Label {
            objectName: "checkpointNothingDue"
            visible: !page.due
            Layout.fillWidth: true
            text: backend.offlineMode ? qsTr("Connect to the daemon to review checkpoints.")
                : page.savedOnce ? qsTr("Review saved. No other checkpoint is due.")
                : qsTr("No checkpoint is due. A horizon's checkpoint appears here on its day; the Horizons page lists the next ones.")
            textFormat: Text.PlainText
            wrapMode: Text.WordWrap
            color: page.win.muted
        }

        CheckpointSummary { page: page }

        // Outcome tests on the horizon's projects: now vs the previous window.
        ReportSection {
            id: tests
            objectName: "checkpointTests"
            readonly property var compare: page.due ? ReportText.compareTests(page.win, page.current.tests, page.current.previous_tests) : []
            visible: page.due && ((page.current.tests || []).length > 0 || compare.length > 0)
            win: page.win
            title: qsTr("Outcome tests")
            detail: page.due && page.current.previous ? qsTr("now vs checkpoint %1").arg(page.current.previous.checkpoint) : ""
            Repeater {
                model: tests.compare
                Label {
                    required property var modelData
                    text: modelData.name + "  " + modelData.now + "  (" + qsTr("was %1").arg(modelData.before) + ")"
                    textFormat: Text.PlainText
                    color: modelData.delta === null ? page.win.text
                        : modelData.delta > 0 ? page.win.stateGreen : modelData.delta < 0 ? page.win.stateRed : page.win.text
                    font.pixelSize: 13
                }
            }
            TestList {
                Layout.fillWidth: true
                win: page.win
                tests: page.due ? (page.current.tests || []) : []
            }
        }

        Label {
            objectName: "checkpointNoGoals"
            visible: page.due && (page.current.goals || []).length === 0
            Layout.fillWidth: true
            text: qsTr("This horizon has no active goal. Add goals on the Horizons page.")
            textFormat: Text.PlainText
            color: page.win.muted
        }

        // One decision per goal of the horizon.
        Repeater {
            model: page.due ? (page.current.goals || []).map(g => ({ goal: g, page: page })) : []
            CheckpointGoalDecision {}
        }

        CheckpointHorizonDecision { page: page }
        CheckpointReview { page: page }

        ReportSection {
            objectName: "checkpointHistory"
            visible: page.shownReviews.length > 0
            win: page.win
            title: qsTr("Past reviews")
            detail: qsTr("every horizon, newest first")
            ReviewHistory {
                Layout.fillWidth: true
                win: page.win
                editable: true
                reviews: page.shownReviews
            }
        }
        Item { Layout.preferredHeight: 12 }
    }
}
