import QtQuick
import QtQuick.Controls
import QtQuick.Layouts
import "../controls"
import "GoalText.js" as GoalText

// One goal: what it measures, a progress bar tinted by the period's state
// (red, yellow, green, over; neutral when paused or without a value), a mark
// once the target is reached and a "shared" mark when it counts projects of
// more than one project. Laid out like a horizon card (docs/design.md):
// clicking the row opens its history (where `historyEnabled`), Edit (small,
// neutral) sits top right, and Edit opens the form: the tier, what it
// counts and its kind, Save (primary) and Cancel on the right, End and
// Delete (red, separated) on the left, each with a confirm. An ended goal
// keeps only its history.
Rectangle {
    id: row
    property var win
    property var goal: ({})
    // Scope name for the Goals page; the editors already name their scope.
    property string scopeText: ""
    property bool showActions: true
    // A click on the row toggles its history.
    property bool historyEnabled: false
    property bool historyOpen: false
    // Prefix the subtitle with the goal's horizon (outside the Horizons page).
    property bool showHorizon: false
    // The goal's horizon's project ids: its Counts editor picks from them.
    property var horizonProjects: null
    readonly property bool needsCounts: GoalText.needsCounts(goal)
    readonly property bool ended: GoalText.ended(goal, backend.todayDay)
    property string editKind: ""
    signal historyToggled()
    readonly property var progress: goal.progress || {}
    readonly property bool paused: !!goal.paused
    readonly property string goalState: GoalText.state(goal)
    readonly property bool met: GoalText.reached(goalState)
    readonly property bool atMost: goal.direction === "at_most"
    readonly property bool canRemove: !!goal.starts_on && !goal.ends_on && String(goal.starts_on) === String(progress.from)
    property bool editing: false
    // The inline confirm in the edit form: "" | "end" | "delete".
    property string confirming: ""
    objectName: "goalRow_" + String(goal.id)
    Layout.fillWidth: true
    implicitHeight: column.implicitHeight + 24
    radius: theme.radius
    color: win.card
    border.color: rowArea.containsMouse && historyEnabled && !editing ? win.raisedBorder : win.border

    // The row itself opens the history; buttons and fields take their own clicks.
    MouseArea {
        id: rowArea
        objectName: "goalRowArea"
        anchors.fill: parent
        enabled: row.historyEnabled && !row.editing
        hoverEnabled: enabled
        cursorShape: enabled ? Qt.PointingHandCursor : Qt.ArrowCursor
        onClicked: row.toggleHistory()
    }

    function endGoal() {
        confirming = ""
        editing = false
        backend.endGoal(String(goal.id))
    }
    function removeGoal() {
        confirming = ""
        editing = false
        backend.removeGoal(String(goal.id))
    }
    function toggleHistory() { if (historyEnabled) historyToggled() }
    function boundText(value) { return value === null || value === undefined ? "" : String(value) }
    function startEdit() {
        confirming = ""
        floorField.text = boundText(goal.floor)
        targetField.text = String(goal.target)
        ceilingField.text = boundText(goal.ceiling)
        editKind = String(goal.kind || "")
        var scope = goal.scope || {}
        scopeEditor.load(GoalText.scopeList(scope, "include"), GoalText.scopeList(scope, "exclude"), false, GoalText.needsCounts(goal))
        editing = true
        targetField.forceActiveFocus()
    }
    // An empty bound is none; anything else must be a finite number.
    function boundValue(text) {
        var t = String(text).trim()
        return t === "" ? null : Number(t.replace(",", "."))
    }
    readonly property real editTarget: Number(String(targetField.text).replace(",", "."))
    readonly property var editFloor: atMost ? null : boundValue(floorField.text)
    readonly property var editCeiling: boundValue(ceilingField.text)
    readonly property bool validTarget: Number.isFinite(editTarget) && editTarget > 0
        && (editFloor === null || (Number.isFinite(editFloor) && editFloor >= 0 && editFloor <= editTarget))
        && (editCeiling === null || (Number.isFinite(editCeiling) && editCeiling >= editTarget))
    // What it counts is chosen: Counts entries or the explicit All work.
    readonly property bool validScope: !goal.scope || scopeEditor.chosen
    function commitEdit() {
        if (!validTarget || !validScope)
            return
        editing = false
        var oldFloor = atMost || goal.floor === undefined ? null : goal.floor
        var oldCeiling = goal.ceiling === undefined ? null : goal.ceiling
        var tierChanged = !(editTarget === Number(goal.target) && editFloor === oldFloor && editCeiling === oldCeiling)
        var scope = goal.scope || {}
        // Without a stored scope (an older server) the lists stay untouched.
        var scopeChanged = !!goal.scope
            && (!GoalText.sameEntries(scopeEditor.include, GoalText.scopeList(scope, "include"))
                || !GoalText.sameEntries(scopeEditor.exclude, GoalText.scopeList(scope, "exclude")))
        var kindChanged = editKind !== String(goal.kind || "")
        if (!tierChanged && !scopeChanged && !kindChanged)
            return
        var fields = {}
        if (kindChanged) fields.kind = editKind
        if (tierChanged) {
            fields.target = editTarget
            if (editFloor !== null) fields.floor = editFloor
            if (editCeiling !== null) fields.ceiling = editCeiling
        }
        // Full replacements, applied from the current period on.
        if (scopeChanged) {
            fields.include = scopeEditor.include
            fields.exclude = scopeEditor.exclude
        }
        backend.editGoal(String(goal.id), fields)
    }

    ColumnLayout {
        id: column
        anchors.left: parent.left
        anchors.right: parent.right
        anchors.top: parent.top
        anchors.margins: 12
        spacing: 8
        RowLayout {
            Layout.fillWidth: true
            spacing: 10
            ColumnLayout {
                Layout.fillWidth: true
                spacing: 2
                Label {
                    objectName: "goalTitle"
                    Layout.fillWidth: true
                    text: row.scopeText !== "" ? row.scopeText : GoalText.metricName(row.win, row.goal)
                    textFormat: Text.PlainText
                    color: row.win.text
                    font.pixelSize: 14
                    elide: Text.ElideRight
                }
                Label {
                    objectName: "goalSubtitle"
                    Layout.fillWidth: true
                    text: (row.showHorizon && row.goal.horizon_name ? String(row.goal.horizon_name) + "  ·  " : "")
                        + (row.goal.kind ? GoalText.kindText(row.goal.kind) + "  ·  " : "")
                        + (row.scopeText !== "" ? GoalText.metricName(row.win, row.goal) + "  ·  " : "")
                        + GoalText.periodText(row.goal, qsTr("Day"), qsTr("Week"), qsTr("Month")) + "  ·  "
                        + GoalText.tierText(row.win, row.goal)
                    textFormat: Text.PlainText
                    color: row.win.muted
                    font.family: row.win.mono
                    font.pixelSize: 11
                    elide: Text.ElideRight
                }
            }
            // Empty Counts after its last project left the horizon: it
            // counts nothing until Edit gives it Counts.
            Label {
                objectName: "goalNeedsCounts"
                visible: row.needsCounts
                text: qsTr("Needs Counts")
                textFormat: Text.PlainText
                color: row.win.attentionText
                font.pixelSize: 11
                leftPadding: 6
                rightPadding: 6
                topPadding: 2
                bottomPadding: 2
                background: Rectangle {
                    radius: 4
                    color: row.win.attentionFill
                    border.color: row.win.attentionBorder
                }
            }
            Label {
                objectName: "goalShared"
                visible: GoalText.shared(row.goal)
                text: qsTr("shared")
                textFormat: Text.PlainText
                color: row.win.muted
                font.pixelSize: 11
                leftPadding: 6
                rightPadding: 6
                topPadding: 2
                bottomPadding: 2
                background: Rectangle {
                    radius: 4
                    color: "transparent"
                    border.color: row.win.border
                }
            }
            Label {
                objectName: "goalMet"
                visible: row.met
                text: row.goalState === "over" ? "▲" : "✓"
                color: GoalText.stateTint(row.goalState, row.win.muted)
                font.pixelSize: 16
            }
            Label {
                objectName: "goalValue"
                text: GoalText.progressAmount(row.win, row.goal, row.progress)
                textFormat: Text.PlainText
                color: row.win.text
                font.family: row.win.mono
                font.pixelSize: 13
            }
            AppButton {
                objectName: "goalEditButton"
                visible: row.showActions && !row.editing && !row.ended
                win: row.win
                compact: true
                text: qsTr("Edit")
                onClicked: row.startEdit()
            }
        }
        Rectangle {
            Layout.fillWidth: true
            Layout.preferredHeight: 8
            radius: 4
            color: "#2a2823"
            Rectangle {
                objectName: "goalBar"
                width: parent.width * GoalText.ratio(row.goal)
                height: parent.height
                radius: 4
                color: GoalText.stateTint(row.goalState, row.win.muted)
                opacity: row.goalState === "paused" || row.goalState === "none" ? 0.55 : 0.85
            }
        }
        Label {
            visible: row.paused
            Layout.fillWidth: true
            text: row.goal.paused_project?.name ? qsTr("Paused this period · %1").arg(row.goal.paused_project.name)
                                               : qsTr("Paused this period")
            textFormat: Text.PlainText
            elide: Text.ElideRight
            color: row.win.muted
            font.pixelSize: 12
        }
        Label {
            visible: row.progress.from !== undefined && !!row.progress.from
            Layout.fillWidth: true
            text: String(row.progress.from) === String(row.progress.to)
                ? row.win.shortDate(row.progress.from)
                : row.win.shortDate(row.progress.from) + " – " + row.win.shortDate(row.progress.to)
            textFormat: Text.PlainText
            color: row.win.muted
            font.pixelSize: 11
        }
        GoalScopeEditor {
            id: scopeEditor
            objectName: "goalRowScopeEditor"
            visible: row.editing && !!row.goal.scope
            Layout.fillWidth: true
            horizonProjects: row.horizonProjects
            win: row.win
            note: qsTr("Changes to the tier or to what counts apply from this period; past periods keep theirs.")
        }
        Flow {
            objectName: "goalRowKindChips"
            visible: row.editing
            Layout.fillWidth: true
            spacing: 6
            Label {
                height: 30
                verticalAlignment: Text.AlignVCenter
                text: qsTr("Kind")
                textFormat: Text.PlainText
                color: row.win.muted
                font.pixelSize: 12
            }
            Repeater {
                model: GoalText.kinds()
                ChoiceChip {
                    required property var modelData
                    objectName: "goalRowKind_" + (modelData.id || "none")
                    win: row.win
                    implicitHeight: 30
                    text: modelData.name
                    selected: row.editKind === modelData.id
                    onClicked: row.editKind = modelData.id
                }
            }
        }
        // The tier: floor, target, ceiling.
        RowLayout {
            visible: row.editing
            Layout.fillWidth: true
            spacing: 6
            TextField {
                id: floorField
                objectName: "goalFloorField"
                visible: !row.atMost
                Layout.preferredWidth: 90
                implicitHeight: 36
                placeholderText: qsTr("Floor")
                inputMethodHints: Qt.ImhFormattedNumbersOnly
                function submitForm() { row.commitEdit() }
                function cancelForm() { row.editing = false }
            }
            TextField {
                id: targetField
                objectName: "goalTargetField"
                Layout.preferredWidth: 90
                implicitHeight: 36
                placeholderText: qsTr("Target")
                inputMethodHints: Qt.ImhFormattedNumbersOnly
                function submitForm() { row.commitEdit() }
                function cancelForm() { row.editing = false }
            }
            TextField {
                id: ceilingField
                objectName: "goalCeilingField"
                Layout.preferredWidth: 90
                implicitHeight: 36
                placeholderText: qsTr("Ceiling")
                inputMethodHints: Qt.ImhFormattedNumbersOnly
                function submitForm() { row.commitEdit() }
                function cancelForm() { row.editing = false }
            }
            Item { Layout.fillWidth: true }
        }
        // Delete (red) and End on the left, each with a confirm; Cancel and
        // Save (primary) on the right.
        RowLayout {
            visible: row.editing
            Layout.fillWidth: true
            spacing: 8
            AppButton {
                objectName: "goalRemoveButton"
                visible: row.canRemove && row.confirming === ""
                win: row.win
                compact: true
                role: "destructive"
                text: qsTr("Delete")
                onClicked: {
                    row.confirming = "delete"
                    removeConfirm.forceActiveFocus()
                }
            }
            Item { visible: row.canRemove && row.confirming === ""; implicitWidth: 6 }
            AppButton {
                objectName: "goalEndButton"
                visible: !row.goal.ends_on && row.confirming === ""
                win: row.win
                compact: true
                text: qsTr("End")
                onClicked: {
                    row.confirming = "end"
                    endConfirm.forceActiveFocus()
                }
            }
            Label {
                visible: row.confirming !== ""
                text: row.confirming === "delete" ? qsTr("Delete this goal and its history?") : qsTr("End this goal today?")
                textFormat: Text.PlainText
                color: row.win.text
                font.pixelSize: 13
            }
            AppButton {
                id: removeConfirm
                objectName: "goalRemoveConfirm"
                function submitForm() { row.removeGoal() }
                function cancelForm() { row.confirming = "" }
                visible: row.confirming === "delete"
                win: row.win
                compact: true
                role: "destructive"
                text: qsTr("Delete goal")
                onClicked: row.removeGoal()
            }
            AppButton {
                id: endConfirm
                objectName: "goalEndConfirm"
                function submitForm() { row.endGoal() }
                function cancelForm() { row.confirming = "" }
                visible: row.confirming === "end"
                win: row.win
                compact: true
                text: qsTr("End goal")
                onClicked: row.endGoal()
            }
            AppButton {
                objectName: "goalConfirmKeep"
                visible: row.confirming !== ""
                win: row.win
                compact: true
                text: qsTr("Keep")
                onClicked: row.confirming = ""
            }
            Item { Layout.fillWidth: true }
            AppButton {
                objectName: "goalEditCancel"
                win: row.win
                compact: true
                text: qsTr("Cancel")
                onClicked: {
                    row.confirming = ""
                    row.editing = false
                }
            }
            AppButton {
                objectName: "goalEditSave"
                win: row.win
                compact: true
                role: "primary"
                text: qsTr("Save")
                enabled: row.validTarget && row.validScope
                onClicked: row.commitEdit()
            }
        }
    }
}
