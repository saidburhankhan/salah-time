import QtQuick
import QtQuick.Controls
import QtQuick.Layouts
import "../controls"
import "GoalText.js" as GoalText

// One goal: what it measures, a progress bar tinted by the period's state
// (red, yellow, green, over; neutral when paused or without a value), a mark
// once the target is reached, and optional actions (edit the tier, end,
// remove, history). Shown in the
// editors' Goals sections and on the Goals page.
Rectangle {
    id: row
    property var win
    property var goal: ({})
    // Scope name for the Goals page; the editors already name their scope.
    property string scopeText: ""
    property bool showActions: true
    property bool showHistoryButton: false
    property bool historyOpen: false
    signal historyToggled()
    readonly property var progress: goal.progress || {}
    readonly property bool paused: !!goal.paused
    readonly property string goalState: GoalText.state(goal)
    readonly property bool met: GoalText.reached(goalState)
    readonly property bool atMost: goal.direction === "at_most"
    readonly property bool canRemove: !!goal.starts_on && !goal.ends_on && String(goal.starts_on) === String(progress.from)
    property bool editing: false
    property bool confirming: false
    objectName: "goalRow_" + String(goal.id)
    Layout.fillWidth: true
    implicitHeight: column.implicitHeight + 24
    radius: theme.radius
    color: win.card
    border.color: win.border

    function endGoal() {
        confirming = false
        backend.endGoal(String(goal.id))
    }
    function boundText(value) { return value === null || value === undefined ? "" : String(value) }
    function startEdit() {
        confirming = false
        floorField.text = boundText(goal.floor)
        targetField.text = String(goal.target)
        ceilingField.text = boundText(goal.ceiling)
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
    function commitEdit() {
        if (!validTarget)
            return
        editing = false
        var oldFloor = atMost || goal.floor === undefined ? null : goal.floor
        var oldCeiling = goal.ceiling === undefined ? null : goal.ceiling
        if (editTarget === Number(goal.target) && editFloor === oldFloor && editCeiling === oldCeiling)
            return
        var tier = { target: editTarget }
        if (editFloor !== null) tier.floor = editFloor
        if (editCeiling !== null) tier.ceiling = editCeiling
        backend.editGoal(String(goal.id), tier)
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
                    text: (row.scopeText !== "" ? GoalText.metricName(row.win, row.goal) + "  ·  " : "")
                        + GoalText.periodText(row.goal, qsTr("Day"), qsTr("Week"), qsTr("Month")) + "  ·  "
                        + GoalText.tierText(row.win, row.goal)
                    textFormat: Text.PlainText
                    color: row.win.muted
                    font.family: row.win.mono
                    font.pixelSize: 11
                    elide: Text.ElideRight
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
        RowLayout {
            visible: row.showActions
            Layout.fillWidth: true
            spacing: 6
            Item { Layout.fillWidth: true }
            TextField {
                id: floorField
                objectName: "goalFloorField"
                visible: row.editing && !row.atMost
                Layout.preferredWidth: 80
                implicitHeight: 36
                placeholderText: qsTr("Floor")
                inputMethodHints: Qt.ImhFormattedNumbersOnly
                function submitForm() { row.commitEdit() }
                function cancelForm() { row.editing = false }
            }
            TextField {
                id: targetField
                objectName: "goalTargetField"
                visible: row.editing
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
                visible: row.editing
                Layout.preferredWidth: 80
                implicitHeight: 36
                placeholderText: qsTr("Ceiling")
                inputMethodHints: Qt.ImhFormattedNumbersOnly
                function submitForm() { row.commitEdit() }
                function cancelForm() { row.editing = false }
            }
            AppButton {
                objectName: "goalEditSave"
                visible: row.editing
                win: row.win
                implicitHeight: 34
                primary: true
                text: qsTr("Save")
                enabled: row.validTarget
                onClicked: row.commitEdit()
            }
            AppButton {
                visible: row.editing
                win: row.win
                implicitHeight: 34
                text: qsTr("Cancel")
                onClicked: row.editing = false
            }
            AppButton {
                objectName: "goalHistoryButton"
                visible: row.showHistoryButton && !row.editing && !row.confirming
                win: row.win
                implicitHeight: 34
                text: row.historyOpen ? qsTr("Hide history") : qsTr("History")
                onClicked: row.historyToggled()
            }
            AppButton {
                objectName: "goalEditButton"
                visible: !row.editing && !row.confirming
                win: row.win
                implicitHeight: 34
                text: qsTr("Edit tier")
                onClicked: row.startEdit()
            }
            AppButton {
                objectName: "goalEndButton"
                visible: !row.editing && !row.confirming
                win: row.win
                implicitHeight: 34
                text: qsTr("End")
                onClicked: {
                    row.confirming = true
                    endConfirm.forceActiveFocus()
                }
            }
            AppButton {
                objectName: "goalRemoveButton"
                visible: !row.editing && !row.confirming && row.canRemove
                win: row.win
                implicitHeight: 34
                text: qsTr("Remove")
                onClicked: backend.removeGoal(String(row.goal.id))
            }
            AppButton {
                id: endConfirm
                objectName: "goalEndConfirm"
                function submitForm() { row.endGoal() }
                function cancelForm() { row.confirming = false }
                visible: row.confirming
                win: row.win
                implicitHeight: 34
                text: qsTr("End goal")
                onClicked: row.endGoal()
            }
            AppButton {
                visible: row.confirming
                win: row.win
                implicitHeight: 34
                text: qsTr("Keep")
                onClicked: row.confirming = false
            }
        }
    }
}
