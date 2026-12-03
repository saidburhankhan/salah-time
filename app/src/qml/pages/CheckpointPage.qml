import QtQuick
import QtQuick.Controls
import QtQuick.Layouts
import "../controls"
import "../reports"
import "../reports/ReportText.js" as ReportText

// The checkpoint review, one per horizon checkpoint. A selector picks the
// horizon when several are due. For the selected horizon: its checkpoint
// (and the earlier ones it passes), adherence since the previous one, per
// attached project the outcome-test values against the previous checkpoint,
// minutes and a decision (keep / adjust / end / replace, default keep) with
// a note; at the final checkpoint the horizon decision (renew with a new
// length or open-ended, or end); then the focus project and a review note.
// Save sends one checkpoint.review. Past reviews follow, each editable and
// deletable.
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
    // Drafts by horizon id: {decisions: {membership_id: {decision, note}},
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
    function decisionOf(membershipId) {
        var d = draftNow.decisions[membershipId]
        return d ? d.decision : "keep"
    }
    function noteOf(membershipId) {
        var d = draftNow.decisions[membershipId]
        return d ? d.note : ""
    }
    function setDecision(membershipId, key, value) {
        var decisions = Object.assign({}, draftNow.decisions)
        var row = Object.assign({ decision: "keep", note: "" }, decisions[membershipId] || {})
        row[key] = value
        decisions[membershipId] = row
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
            decisions: (current.projects || []).map(p => ({ membership_id: p.membership_id,
                decision: decisionOf(p.membership_id), note: noteOf(p.membership_id) })),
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
                color: page.due && page.current.final ? "#c49a45" : page.win.text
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

        Label {
            visible: page.due && (page.current.projects || []).length === 0
            Layout.fillWidth: true
            text: qsTr("No project is attached to this horizon right now.")
            textFormat: Text.PlainText
            color: page.win.muted
        }

        // One decision per attached project.
        Repeater {
            model: page.due ? (page.current.projects || []) : []
            ReportSection {
                id: project
                required property var modelData
                readonly property string memberId: String(modelData.membership_id)
                readonly property var compare: ReportText.compareTests(page.win, modelData.tests, modelData.previous_tests)
                objectName: "checkpointProject_" + memberId
                win: page.win
                title: modelData.project.name
                dotColor: modelData.project.color || page.win.muted
                detail: ReportText.kindText(modelData.kind) + "  ·  " + qsTr("joined %1").arg(page.win.dateLabel(modelData.joined_on))
                RowLayout {
                    Layout.fillWidth: true
                    spacing: 12
                    AdherenceBar {
                        Layout.fillWidth: true
                        win: page.win
                        adherence: project.modelData.adherence || ({})
                        implicitHeight: 10
                    }
                    Label {
                        text: (project.modelData.adherence && project.modelData.adherence.scored
                                ? qsTr("%1 green").arg(ReportText.percent(project.modelData.adherence.green_percent))
                                : qsTr("No scored days"))
                            + "  ·  " + page.win.durationText(project.modelData.minutes)
                            + " · " + qsTr("%1 sessions").arg(project.modelData.sessions || 0)
                        textFormat: Text.PlainText
                        color: page.win.text
                        font.pixelSize: 12
                        font.features: { "tnum": 1 }
                    }
                }
                // Outcome-test values now against the previous checkpoint's window.
                ColumnLayout {
                    Layout.fillWidth: true
                    visible: project.compare.length > 0
                    spacing: 3
                    Label {
                        text: page.current && page.current.previous
                            ? qsTr("Outcome tests: now vs checkpoint %1").arg(page.current.previous.checkpoint)
                            : qsTr("Outcome tests")
                        textFormat: Text.PlainText
                        color: page.win.muted
                        font.pixelSize: 12
                    }
                    Repeater {
                        model: project.compare
                        Label {
                            required property var modelData
                            text: modelData.name + "  " + modelData.now + "  (" + qsTr("was %1").arg(modelData.before) + ")"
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
                    tests: project.modelData.tests || []
                    emptyText: qsTr("No outcome test since the last checkpoint.")
                }
                RowLayout {
                    Layout.fillWidth: true
                    spacing: 6
                    Repeater {
                        model: page.current ? (page.current.decisions || []) : []
                        ChoiceChip {
                            required property string modelData
                            objectName: "checkpointDecision_" + project.modelData.project.id + "_" + modelData
                            win: page.win
                            implicitHeight: 34
                            text: ReportText.decisionText(modelData)
                            selected: page.decisionOf(project.memberId) === modelData
                            onClicked: page.setDecision(project.memberId, "decision", modelData)
                        }
                    }
                    TextField {
                        objectName: "checkpointNote_" + project.modelData.project.id
                        Layout.fillWidth: true
                        Layout.leftMargin: 6
                        placeholderText: qsTr("Note for this project (optional)")
                        text: page.noteOf(project.memberId)
                        onTextEdited: page.setDecision(project.memberId, "note", text)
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
                text: qsTr("Renew starts a successor the day after Day %1 with the same name, outcome and projects; End closes it on Day %1.")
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
                    model: page.due ? (page.current.projects || []) : []
                    ChoiceChip {
                        required property var modelData
                        objectName: "checkpointFocus_" + modelData.project.id
                        win: page.win
                        implicitHeight: 34
                        text: modelData.project.name
                        dotColor: modelData.project.color || "transparent"
                        selected: page.focusId() === String(modelData.project.id)
                        onClicked: page.setDraft("focus", String(modelData.project.id))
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
                    text: page.errorText || (page.complete ? "" : qsTr("Choose whether to renew or end the horizon."))
                    textFormat: Text.PlainText
                    wrapMode: Text.WordWrap
                    color: page.errorText ? "#b5574a" : page.win.muted
                    font.pixelSize: 13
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
