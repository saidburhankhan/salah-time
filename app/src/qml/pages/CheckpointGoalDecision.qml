import QtQuick
import QtQuick.Controls
import QtQuick.Layouts
import "../controls"
import "../reports"
import "../reports/ReportText.js" as ReportText
import "../goals/GoalText.js" as GoalText

// One goal at the checkpoint: its periods' states, the decision and its note, and the Adjust tier.
ReportSection {
    id: goalRow
    // The Repeater hands over { goal, page } so both exist before any binding runs.
    required property var modelData
    readonly property var page: modelData.page
    readonly property var goal: modelData.goal
    readonly property string goalId: String(goalRow.goal.id)
    readonly property bool adjusting: page.decisionOf(goalId) === "adjust"
    readonly property bool atMost: goalRow.goal.direction === "at_most"
    objectName: "checkpointGoal_" + goalId
    win: page.win
    title: String(goalRow.goal.counts_text || "")
    detail: [GoalText.kindText(goalRow.goal.kind),
             GoalText.periodText(goalRow.goal, qsTr("Day"), qsTr("Week"), qsTr("Month")),
             GoalText.tierText(page.win, goalRow.goal)].filter(Boolean).join("  ·  ")
    RowLayout {
        Layout.fillWidth: true
        spacing: 12
        AdherenceBar {
            Layout.fillWidth: true
            win: page.win
            adherence: ReportText.stateShares(goalRow.goal.counts)
            implicitHeight: 10
        }
        Label {
            text: ReportText.stateCountsText(goalRow.goal.counts)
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
                onClicked: page.setDecision(goalRow.goalId, "decision", modelData, goalRow.goal)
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
            text: page.tierOf(goalRow.goalId, "target").trim() === "" ? qsTr("Empty target: only record the adjust.")
                : qsTr("Applies from the current period; past periods keep theirs.")
            textFormat: Text.PlainText
            elide: Text.ElideRight
            color: page.win.muted
            font.pixelSize: 12
        }
    }
}
