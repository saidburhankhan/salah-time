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
    readonly property bool complete: due && (!current.final || draftNow.horizonDecision !== "") && tiersValid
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
    // An adjusted tier: a target above zero, floor <= target <= ceiling.
    function tierValid(goalId) {
        if (decisionOf(goalId) !== "adjust") return true
        var num = t => String(t).trim() === "" ? null : Number(String(t).replace(",", "."))
        var floor = num(tierOf(goalId, "floor")), target = num(tierOf(goalId, "target")), ceiling = num(tierOf(goalId, "ceiling"))
        if (target === null) return floor === null && ceiling === null
        return Number.isFinite(target) && target > 0
            && (floor === null || (Number.isFinite(floor) && floor >= 0 && floor <= target))
            && (ceiling === null || (Number.isFinite(ceiling) && ceiling >= target))
    }
    readonly property bool tiersValid: !due || (current.goals || []).every(g => tierValid(String(g.id)))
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

        // The horizon and its checkpoint.
        ReportSection {
            objectName: "checkpointHorizon"
            visible: page.due
            win: page.win
            title: page.due ? String(page.current.horizon.name || "") : ""
            detail: page.due ? ReportText.horizonDayText(page.win, page.current.horizon) : ""
            Label {
                Layout.fillWidth: true
                text: !page.due ? ""
                    : (page.current.final ? qsTr("Final checkpoint: Day %1 · %2") : qsTr("Checkpoint: Day %1 · %2"))
                        .arg(page.current.checkpoint).arg(page.win.dateLabel(page.current.date))
                        + ((page.current.passed || []).length
                            ? "  ·  " + qsTr("also passes Day %1").arg(page.current.passed.join(", ")) : "")
                textFormat: Text.PlainText
                wrapMode: Text.WordWrap
                color: page.due && page.current.final ? page.win.attentionText : page.win.text
                font.pixelSize: 15
                font.weight: Font.DemiBold
            }
            Label {
                visible: page.due && !!page.current.horizon.outcome
                Layout.fillWidth: true
                text: page.due ? qsTr("Outcome: %1").arg(page.current.horizon.outcome || "") : ""
                textFormat: Text.PlainText
                wrapMode: Text.WordWrap
                color: "#c4c0b8"
                font.pixelSize: 13
            }
            RowLayout {
                Layout.fillWidth: true
                spacing: 12
                Label {
                    text: page.due ? qsTr("Since %1").arg(page.win.dateLabel(page.current.since)) : ""
                    textFormat: Text.PlainText
                    color: page.win.muted
                    font.pixelSize: 12
                }
                AdherenceBar {
                    Layout.fillWidth: true
                    win: page.win
                    adherence: page.due ? (page.current.adherence || ({})) : ({})
                    implicitHeight: 10
                }
                Label {
                    text: page.due && page.current.adherence && page.current.adherence.scored
                        ? qsTr("%1 green").arg(ReportText.percent(page.current.adherence.green_percent))
                            + " · " + qsTr("%1 red").arg(ReportText.percent(page.current.adherence.red_percent))
                        : qsTr("No scored days")
                    textFormat: Text.PlainText
                    color: page.win.text
                    font.pixelSize: 12
                    font.features: { "tnum": 1 }
                }
            }
            Label {
                visible: page.due && (!!page.current.last_review || !!page.current.focus)
                Layout.fillWidth: true
                text: !page.due ? "" : [page.current.last_review
                        ? qsTr("Last review %1 (checkpoint %2)").arg(page.win.dateLabel(page.current.last_review.day)).arg(page.current.last_review.checkpoint) : "",
                       page.current.focus ? qsTr("Focus: %1").arg(page.current.focus.name) : ""].filter(Boolean).join("  ·  ")
                textFormat: Text.PlainText
                color: page.win.muted
                font.pixelSize: 12
            }
        }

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
                        : modelData.delta > 0 ? "#6c9a64" : modelData.delta < 0 ? "#b5574a" : page.win.text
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
            model: page.due ? (page.current.goals || []) : []
            ReportSection {
                id: goalRow
                required property var modelData
                readonly property string goalId: String(modelData.id)
                readonly property bool adjusting: page.decisionOf(goalId) === "adjust"
                readonly property bool atMost: modelData.direction === "at_most"
                objectName: "checkpointGoal_" + goalId
                win: page.win
                title: String(modelData.counts_text || "")
                detail: [GoalText.kindText(modelData.kind),
                         GoalText.periodText(modelData, qsTr("Day"), qsTr("Week"), qsTr("Month")),
                         GoalText.tierText(page.win, modelData)].filter(Boolean).join("  ·  ")
                RowLayout {
                    Layout.fillWidth: true
                    spacing: 12
                    AdherenceBar {
                        Layout.fillWidth: true
                        win: page.win
                        adherence: ReportText.stateShares(goalRow.modelData.counts)
                        implicitHeight: 10
                    }
                    Label {
                        text: ReportText.stateCountsText(goalRow.modelData.counts)
                        textFormat: Text.PlainText
                        color: page.win.text
                        font.pixelSize: 12
                        font.features: { "tnum": 1 }
                    }
                }
                RowLayout {
                    Layout.fillWidth: true
                    spacing: 6
                    Repeater {
                        model: page.current ? (page.current.decisions || []) : []
                        ChoiceChip {
                            required property string modelData
                            objectName: "checkpointDecision_" + goalRow.goalId + "_" + modelData
                            win: page.win
                            implicitHeight: 34
                            text: ReportText.decisionText(modelData)
                            selected: page.decisionOf(goalRow.goalId) === modelData
                            onClicked: page.setDecision(goalRow.goalId, "decision", modelData, goalRow.modelData)
                        }
                    }
                    TextField {
                        objectName: "checkpointNote_" + goalRow.goalId
                        Layout.fillWidth: true
                        Layout.leftMargin: 6
                        placeholderText: qsTr("Note for this goal (optional)")
                        text: page.noteOf(goalRow.goalId)
                        onTextEdited: page.setDecision(goalRow.goalId, "note", text)
                    }
                }
                // Adjust: the new tier, applied from the current period.
                RowLayout {
                    objectName: "checkpointTier_" + goalRow.goalId
                    visible: goalRow.adjusting
                    Layout.fillWidth: true
                    spacing: 8
                    Label {
                        text: qsTr("New tier")
                        color: page.win.muted
                        font.pixelSize: 13
                    }
                    TextField {
                        objectName: "checkpointTierFloor_" + goalRow.goalId
                        visible: !goalRow.atMost
                        Layout.preferredWidth: 110
                        placeholderText: qsTr("Floor")
                        inputMethodHints: Qt.ImhFormattedNumbersOnly
                        text: page.tierOf(goalRow.goalId, "floor")
                        onTextEdited: page.setDecision(goalRow.goalId, "floor", text)
                    }
                    TextField {
                        objectName: "checkpointTierTarget_" + goalRow.goalId
                        Layout.preferredWidth: 110
                        placeholderText: qsTr("Target")
                        inputMethodHints: Qt.ImhFormattedNumbersOnly
                        text: page.tierOf(goalRow.goalId, "target")
                        onTextEdited: page.setDecision(goalRow.goalId, "target", text)
                    }
                    TextField {
                        objectName: "checkpointTierCeiling_" + goalRow.goalId
                        Layout.preferredWidth: 110
                        placeholderText: qsTr("Ceiling")
                        inputMethodHints: Qt.ImhFormattedNumbersOnly
                        text: page.tierOf(goalRow.goalId, "ceiling")
                        onTextEdited: page.setDecision(goalRow.goalId, "ceiling", text)
                    }
                    Label {
                        Layout.fillWidth: true
                        text: !page.tierValid(goalRow.goalId) ? qsTr("Floor ≤ target ≤ ceiling, target above zero.")
                            : page.tierOf(goalRow.goalId, "target").trim() === "" ? qsTr("Empty target: only record the adjust.")
                            : qsTr("Applies from the current period; past periods keep theirs.")
                        textFormat: Text.PlainText
                        elide: Text.ElideRight
                        color: page.tierValid(goalRow.goalId) ? page.win.muted : "#b5574a"
                        font.pixelSize: 12
                    }
                }
            }
        }

        // The final checkpoint: renew the horizon or end it.
        ReportSection {
            objectName: "checkpointHorizonDecision"
            visible: page.due && !!page.current.final
            win: page.win
            title: qsTr("The horizon")
            detail: qsTr("final checkpoint")
            Label {
                Layout.fillWidth: true
                text: qsTr("Renew starts a successor the day after Day %1 with the same name and outcome and a copy of each goal still active; End closes it and its goals on Day %1.")
                    .arg(page.due ? page.current.checkpoint : 0)
                textFormat: Text.PlainText
                wrapMode: Text.WordWrap
                color: page.win.muted
                font.pixelSize: 12
            }
            RowLayout {
                spacing: 8
                Repeater {
                    model: page.due ? (page.current.horizon_decisions || []) : []
                    ChoiceChip {
                        required property string modelData
                        objectName: "checkpointHorizonDecision_" + modelData
                        win: page.win
                        implicitHeight: 34
                        text: ReportText.decisionText(modelData)
                        selected: page.draftNow.horizonDecision === modelData
                        onClicked: page.setDraft("horizonDecision", modelData)
                    }
                }
                Label {
                    visible: page.draftNow.horizonDecision === "renew"
                    Layout.leftMargin: 12
                    text: page.due && page.current.horizon.length_days
                        ? qsTr("New length (default %1)").arg(page.current.horizon.length_days) : qsTr("New length")
                    textFormat: Text.PlainText
                    color: page.win.muted
                    font.pixelSize: 13
                }
                TextField {
                    objectName: "checkpointRenewLength"
                    visible: page.draftNow.horizonDecision === "renew"
                    Layout.preferredWidth: 110
                    enabled: !page.draftNow.open
                    validator: IntValidator { bottom: 1; top: 36500 }
                    text: page.draftNow.length
                    onTextEdited: page.setDraft("length", text)
                }
                Label {
                    visible: page.draftNow.horizonDecision === "renew"
                    text: qsTr("days")
                    color: page.win.muted
                    font.pixelSize: 13
                }
                ChoiceChip {
                    objectName: "checkpointRenewOpen"
                    visible: page.draftNow.horizonDecision === "renew"
                    win: page.win
                    implicitHeight: 34
                    text: (page.draftNow.open ? "✓ " : "") + qsTr("Open-ended")
                    selected: page.draftNow.open
                    onClicked: page.setDraft("open", !page.draftNow.open)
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
                        : !page.tiersValid ? qsTr("Fix the adjusted tiers first.")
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
