import QtQuick
import QtQuick.Controls
import QtQuick.Layouts
import "../controls"
import "../goals"
import "../goals/GoalText.js" as GoalText

// A horizon's Edit: ONE form in place of the detail (item 14). The horizon
// fields, then its Projects (chips with ×, "+ Add project"; see
// ProjectsEditor), then its Goals (a row each with Edit; "+ Add goal" opens
// the goal form, whose Counts start with every project of the horizon;
// ended goals folded). At the bottom Cancel and Save (primary) on the
// right, Delete (red text) and, after a gap, End or Reopen (neutral) on the
// left, each behind a confirm; reorder (↑ ↓) sits top right. Project and
// goal changes are written as they are made; Save writes the fields.
Pane {
    id: editor
    property var win
    property var horizon: ({})
    // horizon.get (its goals, ended ones too).
    property var info: ({})
    property bool first: false
    property bool last: false
    readonly property string horizonId: String(horizon.id || "")
    readonly property bool ended: !!horizon.ended_on
    readonly property bool started: horizon.day !== null && horizon.day !== undefined
    readonly property int goalCount: Number(horizon.goal_count || 0)
    readonly property var goals: info.goals ? Array.prototype.slice.call(info.goals) : []
    readonly property var activeGoals: goals.filter(g => !GoalText.ended(g, backend.todayDay))
    readonly property var endedGoals: goals.filter(g => GoalText.ended(g, backend.todayDay))
    readonly property var projectIds: (horizon.projects ? Array.prototype.slice.call(horizon.projects) : []).map(p => String(p.id))
    readonly property var projectEntries: GoalText.horizonProjectEntries(horizon, function(id) {
        var p = win.projectById(id)
        return !p || !p.archived
    })
    readonly property var builtinMetrics: (backend.metrics || []).filter(m => m.builtin && !m.archived)
    property bool adding: false
    property bool showEnded: false
    property bool busy: false
    property string errorText: ""
    signal done()
    objectName: "horizonEditor_" + horizonId
    padding: 18
    background: Card { win: editor.win }

    Component.onDestruction: if (goals.some(g => String(g.id) === backend.goalHistoryId)) backend.loadGoalHistory("")
    function toggleHistory(goal) {
        backend.loadGoalHistory(backend.goalHistoryId === String(goal.id) ? "" : String(goal.id))
    }
    Connections {
        target: backend
        function onHorizonWriteFinished(kind, ok, message) {
            if (!editor.busy || ["end", "remove", "horizon"].indexOf(kind) < 0) return
            editor.busy = false
            if (!ok) editor.errorText = message
            else if (kind === "remove") editor.done()
        }
    }

    contentItem: ColumnLayout {
        spacing: 8
        HorizonForm {
            id: form
            objectName: "horizonEditForm_" + editor.horizonId
            win: editor.win
            horizon: editor.horizon
            // While the goal form is open its Add goal is the one primary.
            savePrimary: !editor.adding
            onDone: editor.done()
            headerActions: [
                AppButton {
                    objectName: "horizonUp_" + editor.horizonId
                    win: editor.win
                    compact: true
                    implicitWidth: 34
                    text: "↑"
                    Accessible.name: qsTr("Move up")
                    enabled: !editor.first
                    onClicked: backend.moveHorizon(editor.horizonId, -1)
                },
                AppButton {
                    objectName: "horizonDown_" + editor.horizonId
                    win: editor.win
                    compact: true
                    implicitWidth: 34
                    text: "↓"
                    Accessible.name: qsTr("Move down")
                    enabled: !editor.last
                    onClicked: backend.moveHorizon(editor.horizonId, 1)
                }
            ]
            sections: [
                Rectangle { Layout.fillWidth: true; implicitHeight: 1; color: editor.win.border },
                ProjectsEditor {
                    Layout.fillWidth: true
                    win: editor.win
                    horizon: editor.horizon
                },
                Rectangle { Layout.fillWidth: true; implicitHeight: 1; color: editor.win.border },
                ColumnLayout {
                    objectName: "horizonEditGoals_" + editor.horizonId
                    Layout.fillWidth: true
                    spacing: 8
                    RowLayout {
                        Layout.fillWidth: true
                        spacing: 8
                        Label {
                            text: qsTr("Goals")
                            color: editor.win.text
                            font.pixelSize: 14
                            font.weight: Font.Medium
                        }
                        Label {
                            objectName: "horizonGoalsTitle_" + editor.horizonId
                            Layout.fillWidth: true
                            text: editor.activeGoals.length === 0 ? qsTr("none yet")
                                : editor.activeGoals.length === 1 ? qsTr("1 goal") : qsTr("%1 goals").arg(editor.activeGoals.length)
                            textFormat: Text.PlainText
                            color: editor.win.muted
                            font.pixelSize: 12
                        }
                        AppButton {
                            objectName: "horizonAddGoal_" + editor.horizonId
                            visible: !editor.ended && !editor.adding
                            win: editor.win
                            compact: true
                            text: qsTr("+  Add goal")
                            onClicked: {
                                goalForm.reset()
                                editor.adding = true
                            }
                        }
                    }
                    Pane {
                        visible: editor.adding
                        Layout.fillWidth: true
                        padding: 14
                        background: Rectangle {
                            radius: theme.radius
                            color: editor.win.panel
                            border.color: editor.win.border
                        }
                        contentItem: ColumnLayout {
                            spacing: 8
                            RowLayout {
                                Layout.fillWidth: true
                                Label {
                                    Layout.fillWidth: true
                                    text: qsTr("New goal in %1").arg(String(editor.horizon.name || ""))
                                    textFormat: Text.PlainText
                                    elide: Text.ElideRight
                                    color: editor.win.text
                                    font.pixelSize: 14
                                    font.weight: Font.Medium
                                }
                                AppButton {
                                    objectName: "horizonAddGoalCancel_" + editor.horizonId
                                    win: editor.win
                                    compact: true
                                    text: qsTr("Cancel")
                                    onClicked: {
                                        goalForm.reset()
                                        editor.adding = false
                                    }
                                }
                            }
                            GoalForm {
                                id: goalForm
                                objectName: "horizonGoalForm_" + editor.horizonId
                                Layout.fillWidth: true
                                win: editor.win
                                horizonId: editor.horizonId
                                metricChoices: editor.builtinMetrics
                                prefillInclude: editor.projectEntries
                                horizonProjects: editor.projectIds
                                onAdded: editor.adding = false
                                onCancelled: editor.adding = false
                            }
                        }
                    }
                    Label {
                        visible: editor.activeGoals.length === 0 && !editor.adding
                        Layout.fillWidth: true
                        text: editor.ended ? qsTr("Its goals ended with it.") : qsTr("No goal yet: + Add goal.")
                        textFormat: Text.PlainText
                        color: editor.win.muted
                        font.pixelSize: 12
                    }
                    Repeater {
                        model: editor.activeGoals
                        GoalEntry {}
                    }
                    AppButton {
                        objectName: "horizonShowEndedGoals_" + editor.horizonId
                        visible: editor.endedGoals.length > 0
                        win: editor.win
                        compact: true
                        text: (editor.showEnded ? "▾ " : "▸ ") + qsTr("Ended goals (%1)").arg(editor.endedGoals.length)
                        onClicked: editor.showEnded = !editor.showEnded
                    }
                    Repeater {
                        model: editor.showEnded ? editor.endedGoals : []
                        GoalEntry {}
                    }
                    Label {
                        visible: editor.errorText !== ""
                        Layout.fillWidth: true
                        text: editor.errorText
                        textFormat: Text.PlainText
                        wrapMode: Text.WordWrap
                        color: editor.win.danger
                        font.pixelSize: 13
                    }
                    Rectangle { Layout.fillWidth: true; Layout.topMargin: 4; implicitHeight: 1; color: editor.win.border }
                }
            ]
            leftActions: [
                AppButton {
                    objectName: "horizonDelete_" + editor.horizonId
                    enabled: !editor.busy
                    win: editor.win
                    role: "destructive"
                    text: qsTr("Delete")
                    onClicked: deleteDialog.ask()
                },
                Item { width: 14; height: 1 },
                AppButton {
                    objectName: "horizonEnd_" + editor.horizonId
                    visible: !editor.ended && editor.started
                    enabled: !editor.busy
                    win: editor.win
                    text: qsTr("End")
                    onClicked: endDialog.ask()
                },
                AppButton {
                    objectName: "horizonReopen_" + editor.horizonId
                    visible: editor.ended
                    enabled: !editor.busy
                    win: editor.win
                    text: qsTr("Reopen")
                    onClicked: reopenDialog.ask()
                }
            ]
        }
    }

    // A goal in the form: its row (a click opens its history; Edit holds
    // the tier, Counts, End and Delete) and its history table when open.
    component GoalEntry: ColumnLayout {
        id: entry
        required property var modelData
        Layout.fillWidth: true
        spacing: 6
        GoalRow {
            win: editor.win
            goal: entry.modelData
            scopeText: String(entry.modelData.counts_text || "")
            horizonProjects: editor.projectIds
            historyEnabled: true
            historyOpen: backend.goalHistoryId === String(entry.modelData.id)
            onHistoryToggled: editor.toggleHistory(entry.modelData)
        }
        GoalHistory {
            visible: backend.goalHistoryId === String(entry.modelData.id)
            Layout.fillWidth: true
            Layout.leftMargin: 12
            Layout.rightMargin: 12
            Layout.bottomMargin: 8
            win: editor.win
            goal: entry.modelData
            rows: backend.goalHistoryId === String(entry.modelData.id) ? (backend.goalHistory || []) : []
        }
    }

    ConfirmDialog {
        id: endDialog
        objectName: "horizonEndDialog_" + editor.horizonId
        win: editor.win
        title: qsTr("End %1?").arg(String(editor.horizon.name || ""))
        message: qsTr("Yesterday becomes its last day and its goals end with it. Its reports, reviews and goal history stay; Reopen runs the horizon again, but its goals stay ended.")
        confirmText: qsTr("End horizon")
        danger: false
        onConfirmed: {
            editor.errorText = ""
            editor.busy = true
            backend.endHorizon(editor.horizonId)
        }
    }
    ConfirmDialog {
        id: reopenDialog
        objectName: "horizonReopenDialog_" + editor.horizonId
        win: editor.win
        title: qsTr("Reopen %1?").arg(String(editor.horizon.name || ""))
        message: qsTr("The horizon runs again; its ended goals stay ended.")
        confirmText: qsTr("Reopen")
        danger: false
        onConfirmed: {
            editor.errorText = ""
            editor.busy = true
            backend.editHorizon(editor.horizonId, { reopen: true })
        }
    }
    ConfirmDialog {
        id: deleteDialog
        objectName: "horizonDeleteDialog_" + editor.horizonId
        win: editor.win
        title: qsTr("Delete %1?").arg(String(editor.horizon.name || ""))
        message: (editor.goalCount === 0 ? qsTr("This deletes the horizon and its checkpoint reviews. It has no goals.")
            : editor.goalCount === 1 ? qsTr("This deletes the horizon, its 1 goal and its checkpoint reviews.")
            : qsTr("This deletes the horizon, its %1 goals and its checkpoint reviews.").arg(editor.goalCount))
            + " " + qsTr("Sessions, projects and tasks are never touched.")
        confirmText: qsTr("Delete horizon")
        onConfirmed: {
            editor.errorText = ""
            editor.busy = true
            backend.removeHorizon(editor.horizonId)
        }
    }
}
