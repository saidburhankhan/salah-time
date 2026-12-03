import QtQuick
import QtQuick.Controls
import QtQuick.Layouts
import "../goals/GoalText.js" as GoalText

// One goal of a report: scope · tiers, its value and the period's state. A
// shared goal (listed under each of its projects) says so.
RowLayout {
    id: line
    property var win
    property var goal: ({})
    readonly property string goalState: GoalText.state(goal)
    Layout.fillWidth: true
    spacing: 8
    Rectangle {
        width: 8
        height: 8
        radius: 4
        color: GoalText.stateTint(line.goalState, "transparent")
        border.width: line.goalState === "none" || line.goalState === "paused" ? 1 : 0
        border.color: line.win.muted
    }
    Label {
        Layout.fillWidth: true
        text: String(line.goal.counts_text || "") + (GoalText.shared(line.goal) ? "  ·  " + qsTr("shared") : "")
            + "  ·  " + GoalText.tierText(line.win, line.goal)
        textFormat: Text.PlainText
        elide: Text.ElideRight
        color: line.win.muted
        font.pixelSize: 12
    }
    Label {
        text: GoalText.progressAmount(line.win, line.goal, line.goal.progress || {})
            + "  " + GoalText.stateText(line.goalState)
        textFormat: Text.PlainText
        color: GoalText.stateTint(line.goalState, line.win.muted)
        font.pixelSize: 12
        font.features: { "tnum": 1 }
    }
}
