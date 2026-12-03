import QtQuick
import QtQuick.Controls
import QtQuick.Layouts
import "../controls"
import "GoalText.js" as GoalText

// The Goals section of the project, epic and task editors: the goals that
// count this scope, each with its horizon, progress and edit / end / delete.
// Goals are created inside a horizon, so the section links to the Horizons
// page instead of adding one here. Goals are optional; with none the
// section only says so.
ColumnLayout {
    id: section
    objectName: "goalsSection"
    property var win
    // "project", "epic" or "item"; scopeId is that row's id.
    property string scopeKind: "project"
    property string scopeId: ""
    property var taskMetrics: null
    // Goals that count this scope among their include entries (shared goals
    // too); a row without scope lists falls back to its single scope id.
    readonly property string entryKind: scopeKind === "item" ? "routine" : scopeKind
    readonly property var rows: (backend.goals || []).filter(function(goal) {
        if (scopeId === "")
            return false
        if (goal.scope)
            return GoalText.scopeList(goal.scope, "include").some(function(entry) {
                return String(entry.kind) === entryKind && String(entry.id) === scopeId
            })
        var owner = scopeKind === "item" ? goal.item_id : scopeKind === "epic" ? goal.epic_id : goal.project_id
        return String(owner || "") === scopeId
    })
    // A goal counting more than this scope names what it counts.
    function rowScopeText(goal) {
        var include = GoalText.scopeList(goal.scope, "include")
        var alone = include.length === 1 && GoalText.scopeList(goal.scope, "exclude").length === 0
        return !goal.scope || alone ? "" : GoalText.scopeText(goal)
    }
    spacing: 8

    RowLayout {
        Layout.fillWidth: true
        Label {
            Layout.fillWidth: true
            text: qsTr("Goals")
            color: section.win.muted
            font.pixelSize: 13
        }
        AppButton {
            objectName: "goalOpenHorizons"
            win: section.win
            implicitHeight: 34
            text: qsTr("Open Horizons")
            onClicked: section.win.openHorizons()
        }
    }
    Label {
        visible: section.rows.length === 0
        Layout.fillWidth: true
        text: qsTr("No goal counts this yet. Goals live in a horizon: add one on the Horizons page.")
        color: section.win.muted
        font.pixelSize: 12
        wrapMode: Text.WordWrap
    }
    Repeater {
        model: section.rows
        GoalRow {
            required property var modelData
            win: section.win
            goal: modelData
            scopeText: section.rowScopeText(modelData)
            showHorizon: true
        }
    }
}
