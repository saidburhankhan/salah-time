import QtQuick
import QtQuick.Controls
import QtQuick.Layouts
import "../controls"
import "../goals"
import "../reports"
import "../reports/ReportText.js" as ReportText
import "../goals/GoalText.js" as GoalText

// One horizon on the Horizons page, the home of its goals: where it stands
// (Day N of its length or when it starts, the current block), the projects
// its goals count as chips under the title (derived, read-only), its outcome
// and next checkpoint, and its active goals against their tiers. Laid out by
// docs/design.md: clicking the card opens its report; Edit (small, neutral)
// sits top right; "Review checkpoint" is the one primary action, bottom
// right, only while a checkpoint is due. Reorder, End / Reopen and Delete
// live only in Edit mode, which also opens the horizon form and its goals
// (edit / end / delete and history inside each goal's edit form, ended
// goals folded) and an Add goal form whose goals land in this horizon.
Pane {
    id: card
    property var win
    property var horizon: ({})
    property var detail: ({})
    property bool first: false
    property bool last: false
    readonly property string horizonId: String(horizon.id || "")
    readonly property bool ended: !!horizon.ended_on
    readonly property bool started: horizon.day !== null && horizon.day !== undefined
    readonly property int due: Number(horizon.checkpoints_due || 0)
    readonly property int goalCount: Number(horizon.goal_count || 0)
    // horizon.get's goals (ended ones too); until it loads, none.
    readonly property var goals: detail.goals || []
    readonly property var activeGoals: goals.filter(g => !GoalText.ended(g, backend.todayDay))
    readonly property var endedGoals: goals.filter(g => GoalText.ended(g, backend.todayDay))
    readonly property var projects: horizon.projects || []
    // The chips under the title: one "All work" chip when an active goal
    // counts all work (its Except list named), else the derived projects.
    readonly property var allWorkGoals: activeGoals.filter(g => GoalText.anyAllWork([g]))
    readonly property var projectChips: allWorkGoals.length
        ? [{ id: "all", name: GoalText.scopeText(allWorkGoals[0]), color: "" }]
        : Array.prototype.slice.call(projects).map(p => ({ id: String(p.id), name: String(p.name || ""), color: String(p.color || "") }))
    // A new goal's Counts: the projects the other active goals count.
    readonly property var siblingProjects: GoalText.countedProjects(activeGoals, function(id) {
        var p = win.projectById(id)
        return p && !p.archived ? String(p.name || "") : ""
    })
    readonly property var builtinMetrics: (backend.metrics || []).filter(m => m.builtin && !m.archived)
    property bool editing: false
    property bool adding: false
    property bool showEnded: false
    property bool busy: false
    property string errorText: ""
    objectName: "horizonCard_" + horizonId
    Layout.fillWidth: true
    padding: 18
    hoverEnabled: true
    // The card itself is the way to its report (no Report / Block buttons:
    // Block is a range on the report page). Buttons on top take their own
    // clicks; in Edit mode the card does not navigate.
    background: Card {
        win: card.win
        border.color: card.hovered && !card.editing ? card.win.raisedBorder : card.win.border
    }
    // A click on the card that no button or field takes (the handler lands
    // on the content item; it grabs on press so the Pane cannot take it).
    TapHandler {
        objectName: "horizonCardTap_" + card.horizonId
        gesturePolicy: TapHandler.ReleaseWithinBounds
        enabled: !card.editing
        onTapped: card.openReport()
    }
    HoverHandler {
        enabled: !card.editing
        cursorShape: Qt.PointingHandCursor
    }
    function openReport() { win.openHorizonReport(horizonId, "horizon") }

    onEditingChanged: {
        adding = false
        if (!editing) {
            errorText = ""
            if (goals.some(g => String(g.id) === backend.goalHistoryId)) backend.loadGoalHistory("")
        }
    }
    function toggleHistory(goal) {
        backend.loadGoalHistory(backend.goalHistoryId === String(goal.id) ? "" : String(goal.id))
    }
    function goalsTitle() {
        if (!goals.length && !goalCount) return qsTr("No goal yet")
        return activeGoals.length === 1 ? qsTr("1 goal") : qsTr("%1 goals").arg(activeGoals.length)
    }
    function settingsText() {
        var h = horizon
        var parts = [qsTr("From %1").arg(win.dateLabel(h.start_day))]
        if (h.ends_on) parts.push(qsTr("to %1").arg(win.dateLabel(h.ends_on)))
        parts.push(h.length_days && h.length_days <= h.checkpoint_every
            ? qsTr("checkpoints halfway and at the end")
            : qsTr("checkpoint every %1 d").arg(h.checkpoint_every))
        var size = Number(h.effective_block_days || h.block_days)
        parts.push(h.length_days && size >= h.length_days
            ? qsTr("1 block of %1 d").arg(size)
            : qsTr("blocks of %1 d").arg(size))
        return parts.join("  ·  ")
    }
    Connections {
        target: backend
        function onHorizonWriteFinished(kind, ok, message) {
            if (!card.busy || ["end", "remove", "horizon"].indexOf(kind) < 0) return
            card.busy = false
            if (!ok) card.errorText = message
        }
    }

    contentItem: ColumnLayout {
        spacing: 8

        RowLayout {
            Layout.fillWidth: true
            spacing: 12
            Label {
                objectName: "horizonName_" + card.horizonId
                text: String(card.horizon.name || "")
                textFormat: Text.PlainText
                elide: Text.ElideRight
                Layout.maximumWidth: 360
                color: card.ended ? card.win.muted : card.win.text
                font.pixelSize: 18
                font.weight: Font.DemiBold
            }
            Label {
                objectName: "horizonDay_" + card.horizonId
                text: ReportText.horizonDayText(card.win, card.horizon)
                    + (card.horizon.block && !card.ended ? "  ·  " + qsTr("Block %1").arg(card.horizon.block) : "")
                textFormat: Text.PlainText
                color: card.started && !card.ended ? card.win.text : card.win.muted
                font.pixelSize: 15
                font.features: { "tnum": 1 }
            }
            Item { Layout.fillWidth: true }
            AppButton {
                objectName: "horizonUp_" + card.horizonId
                visible: card.editing
                win: card.win
                compact: true
                implicitWidth: 34
                text: "↑"
                Accessible.name: qsTr("Move up")
                enabled: !card.first
                onClicked: backend.moveHorizon(card.horizonId, -1)
            }
            AppButton {
                objectName: "horizonDown_" + card.horizonId
                visible: card.editing
                win: card.win
                compact: true
                implicitWidth: 34
                text: "↓"
                Accessible.name: qsTr("Move down")
                enabled: !card.last
                onClicked: backend.moveHorizon(card.horizonId, 1)
            }
            AppButton {
                objectName: "horizonEdit_" + card.horizonId
                win: card.win
                compact: true
                text: card.editing ? qsTr("Done") : qsTr("Edit")
                onClicked: card.editing = !card.editing
            }
        }

        // The projects its goals count, in their colours: derived, never
        // edited here. A goal counting all work shows one "All work" chip
        // instead of every project.
        Flow {
            objectName: "horizonProjects_" + card.horizonId
            Layout.fillWidth: true
            spacing: 6
            Repeater {
                model: card.projectChips
                Rectangle {
                    id: projectChip
                    required property var modelData
                    readonly property color tint: String(modelData.color || "") !== "" ? String(modelData.color) : card.win.muted
                    objectName: "horizonProjectChip_" + card.horizonId + "_" + String(modelData.id)
                    property string text: String(modelData.name || "")
                    implicitWidth: chipRow.implicitWidth + 16
                    implicitHeight: 24
                    radius: 12
                    color: Qt.rgba(tint.r, tint.g, tint.b, 0.14)
                    border.color: Qt.rgba(tint.r, tint.g, tint.b, 0.55)
                    Row {
                        id: chipRow
                        anchors.centerIn: parent
                        spacing: 6
                        Rectangle {
                            visible: String(projectChip.modelData.id) !== "all"
                            width: 8
                            height: 8
                            radius: 4
                            anchors.verticalCenter: parent.verticalCenter
                            color: projectChip.tint
                        }
                        Label {
                            text: projectChip.text
                            textFormat: Text.PlainText
                            color: card.win.text
                            font.pixelSize: 12
                        }
                    }
                }
            }
            Label {
                objectName: "horizonNoProjects_" + card.horizonId
                visible: card.projectChips.length === 0
                height: 24
                verticalAlignment: Text.AlignVCenter
                text: qsTr("No projects yet: they come from its goals")
                textFormat: Text.PlainText
                color: card.win.muted
                font.pixelSize: 12
            }
        }
        Label {
            visible: !!card.horizon.outcome
            Layout.fillWidth: true
            text: String(card.horizon.outcome || "")
            textFormat: Text.PlainText
            wrapMode: Text.WordWrap
            color: "#c4c0b8"
            font.pixelSize: 14
            font.italic: true
        }
        Label {
            Layout.fillWidth: true
            text: card.settingsText()
            textFormat: Text.PlainText
            wrapMode: Text.WordWrap
            color: card.win.muted
            font.pixelSize: 12
        }

        // The next checkpoint and, when one waits, "needs attention".
        RowLayout {
            Layout.fillWidth: true
            Layout.topMargin: 2
            spacing: 10
            Label {
                objectName: "horizonNext_" + card.horizonId
                text: card.horizon.next_checkpoint
                    ? ReportText.checkpointText(card.horizon.next_checkpoint) + "  ·  " + card.win.dateLabel(card.horizon.next_checkpoint.date)
                    : card.ended ? qsTr("Ended: no more checkpoints") : qsTr("No checkpoint ahead")
                textFormat: Text.PlainText
                color: card.win.text
                font.pixelSize: 13
            }
            Rectangle {
                visible: card.due > 0
                implicitWidth: dueLabel.implicitWidth + 16
                implicitHeight: 24
                radius: 12
                color: card.win.attentionFill
                border.color: card.win.attentionBorder
                Label {
                    id: dueLabel
                    anchors.centerIn: parent
                    text: card.due === 1 ? qsTr("1 checkpoint due") : qsTr("%1 checkpoints due").arg(card.due)
                    textFormat: Text.PlainText
                    color: card.win.attentionText
                    font.pixelSize: 12
                }
            }
            Item { Layout.fillWidth: true }
        }

        HorizonForm {
            objectName: "horizonEditForm_" + card.horizonId
            visible: card.editing
            Layout.topMargin: 6
            win: card.win
            horizon: card.editing ? card.horizon : null
            onDone: card.editing = false
            leftActions: [
                AppButton {
                    objectName: "horizonDelete_" + card.horizonId
                    enabled: !card.busy
                    win: card.win
                    role: "destructive"
                    text: qsTr("Delete")
                    onClicked: deleteDialog.ask()
                },
                Item { width: 14; height: 1 },
                AppButton {
                    objectName: "horizonEnd_" + card.horizonId
                    visible: !card.ended && card.started
                    enabled: !card.busy
                    win: card.win
                    text: qsTr("End")
                    onClicked: endDialog.ask()
                },
                AppButton {
                    objectName: "horizonReopen_" + card.horizonId
                    visible: card.ended
                    enabled: !card.busy
                    win: card.win
                    text: qsTr("Reopen")
                    onClicked: {
                        card.busy = true
                        backend.editHorizon(card.horizonId, { reopen: true })
                    }
                }
            ]
        }

        Rectangle { Layout.fillWidth: true; Layout.topMargin: 4; height: 1; color: card.win.border }

        RowLayout {
            Layout.fillWidth: true
            spacing: 8
            Label {
                objectName: "horizonGoalsTitle_" + card.horizonId
                Layout.fillWidth: true
                text: card.goalsTitle()
                textFormat: Text.PlainText
                color: card.win.muted
                font.pixelSize: 13
            }
            AppButton {
                objectName: "horizonAddGoal_" + card.horizonId
                visible: card.editing && !card.ended && !card.adding
                win: card.win
                compact: true
                text: qsTr("+  Add goal")
                onClicked: {
                    goalForm.reset()
                    card.adding = true
                }
            }
        }

        // View: each active goal against its tiers.
        Repeater {
            model: card.editing ? [] : card.activeGoals
            GoalMeter {
                required property var modelData
                win: card.win
                goal: modelData
            }
        }
        Label {
            objectName: "horizonNoGoals_" + card.horizonId
            visible: !card.editing && card.activeGoals.length === 0
            Layout.fillWidth: true
            text: card.ended ? qsTr("Its goals ended with it.")
                : qsTr("Add a goal with Edit: what it counts, a day, week or month target, and an optional floor and ceiling.")
            textFormat: Text.PlainText
            wrapMode: Text.WordWrap
            color: card.win.muted
            font.pixelSize: 12
        }

        // Edit: the new goal form, then every goal with its actions.
        Pane {
            visible: card.editing && card.adding
            Layout.fillWidth: true
            padding: 14
            background: Rectangle {
                radius: theme.radius
                color: card.win.panel
                border.color: card.win.border
            }
            contentItem: ColumnLayout {
                spacing: 8
                RowLayout {
                    Layout.fillWidth: true
                    Label {
                        Layout.fillWidth: true
                        text: qsTr("New goal in %1").arg(String(card.horizon.name || ""))
                        textFormat: Text.PlainText
                        elide: Text.ElideRight
                        color: card.win.text
                        font.pixelSize: 14
                        font.weight: Font.Medium
                    }
                    AppButton {
                        objectName: "horizonAddGoalCancel_" + card.horizonId
                        win: card.win
                        implicitHeight: 30
                        text: qsTr("Cancel")
                        onClicked: {
                            goalForm.reset()
                            card.adding = false
                        }
                    }
                }
                GoalForm {
                    id: goalForm
                    objectName: "horizonGoalForm_" + card.horizonId
                    Layout.fillWidth: true
                    win: card.win
                    horizonId: card.horizonId
                    metricChoices: card.builtinMetrics
                    prefillInclude: card.siblingProjects
                    onAdded: card.adding = false
                    onCancelled: card.adding = false
                }
            }
        }
        Repeater {
            model: card.editing ? card.activeGoals : []
            GoalEntry {}
        }
        AppButton {
            objectName: "horizonShowEndedGoals_" + card.horizonId
            visible: card.editing && card.endedGoals.length > 0
            win: card.win
            implicitHeight: 30
            text: (card.showEnded ? "▾ " : "▸ ") + qsTr("Ended goals (%1)").arg(card.endedGoals.length)
            onClicked: card.showEnded = !card.showEnded
        }
        Repeater {
            model: card.editing && card.showEnded ? card.endedGoals : []
            GoalEntry {}
        }

        Label {
            visible: card.errorText !== ""
            Layout.fillWidth: true
            text: card.errorText
            textFormat: Text.PlainText
            wrapMode: Text.WordWrap
            color: card.win.danger
            font.pixelSize: 13
        }

        // The card's one primary action, bottom right: only while a
        // checkpoint is due (and not while the form's Save is the primary).
        RowLayout {
            visible: card.due > 0 && !card.editing
            Layout.fillWidth: true
            Layout.topMargin: 4
            Item { Layout.fillWidth: true }
            AppButton {
                objectName: "horizonReview_" + card.horizonId
                win: card.win
                role: "primary"
                text: qsTr("Review checkpoint")
                onClicked: card.win.openCheckpointFor(card.horizonId)
            }
        }
    }

    // A goal in edit mode: its row (a click opens its history; Edit holds
    // the tier, End and Delete) and its history table when open.
    component GoalEntry: ColumnLayout {
        id: entry
        required property var modelData
        Layout.fillWidth: true
        spacing: 6
        GoalRow {
            win: card.win
            goal: entry.modelData
            scopeText: GoalText.countsText(entry.modelData)
            historyEnabled: true
            historyOpen: backend.goalHistoryId === String(entry.modelData.id)
            onHistoryToggled: card.toggleHistory(entry.modelData)
        }
        GoalHistory {
            visible: backend.goalHistoryId === String(entry.modelData.id)
            Layout.fillWidth: true
            Layout.leftMargin: 12
            Layout.rightMargin: 12
            Layout.bottomMargin: 8
            win: card.win
            goal: entry.modelData
            rows: backend.goalHistoryId === String(entry.modelData.id) ? (backend.goalHistory || []) : []
        }
    }

    ConfirmDialog {
        id: endDialog
        objectName: "horizonEndDialog_" + card.horizonId
        win: card.win
        title: qsTr("End %1?").arg(String(card.horizon.name || ""))
        message: qsTr("Yesterday becomes its last day and its goals end with it. Its reports, reviews and goal history stay; Reopen runs the horizon again, but its goals stay ended.")
        confirmText: qsTr("End horizon")
        danger: false
        onConfirmed: {
            card.errorText = ""
            card.busy = true
            backend.endHorizon(card.horizonId)
        }
    }
    ConfirmDialog {
        id: deleteDialog
        objectName: "horizonDeleteDialog_" + card.horizonId
        win: card.win
        title: qsTr("Delete %1?").arg(String(card.horizon.name || ""))
        message: (card.goalCount === 0 ? qsTr("This deletes the horizon and its checkpoint reviews. It has no goals.")
            : card.goalCount === 1 ? qsTr("This deletes the horizon, its 1 goal and its checkpoint reviews.")
            : qsTr("This deletes the horizon, its %1 goals and its checkpoint reviews.").arg(card.goalCount))
            + " " + qsTr("Sessions, projects and tasks are never touched.")
        confirmText: qsTr("Delete horizon")
        onConfirmed: {
            card.errorText = ""
            card.busy = true
            backend.removeHorizon(card.horizonId)
        }
    }
}
