import QtQuick
import QtQuick.Controls
import QtQuick.Layouts
import "../controls"
import "../statistics"
import "../goals/GoalText.js" as GoalText

// Every goal live in the week, grouped by horizon, with its scored periods.
Pane {
    id: goalStates
    required property var page
    component SectionTitle: ReviewSectionTitle { win: goalStates.page.win }
    objectName: "reviewGoalStates"
    visible: page.weekGoals.length > 0
    Layout.fillWidth: true
    padding: 18
    background: Card { win: page.win }
    contentItem: ColumnLayout {
        spacing: 8
        SectionTitle {
            text: qsTr("Goals this week") + "  ·  " + page.weekGoalsCount
        }
        Repeater {
            model: page.goalGroups
            ColumnLayout {
                id: goalGroup
                required property var modelData
                objectName: "reviewGoalGroup_" + modelData.id
                Layout.fillWidth: true
                spacing: 6
                Label {
                    objectName: "reviewGoalGroupName_" + goalGroup.modelData.id
                    Layout.topMargin: 4
                    text: goalGroup.modelData.name
                    textFormat: Text.PlainText
                    color: page.win.muted
                    font.pixelSize: 12
                    font.weight: Font.DemiBold
                }
                Repeater {
                    model: goalGroup.modelData.goals
                    RowLayout {
                        id: weekGoal
                        required property var modelData
                        readonly property var periods: modelData.periods || []
                        readonly property var last: periods.length ? periods[periods.length - 1] : null
                        readonly property var counts: modelData.counts || ({})
                        Layout.fillWidth: true
                        spacing: 12
                        Label {
                            Layout.fillWidth: true
                            text: String(weekGoal.modelData.counts_text || "") + "  ·  "
                                + GoalText.metricName(page.win, weekGoal.modelData) + "  ·  "
                                + GoalText.periodText(weekGoal.modelData, qsTr("Day"), qsTr("Week"), qsTr("Month"))
                            textFormat: Text.PlainText
                            elide: Text.ElideRight
                            color: page.win.text
                            font.pixelSize: 13
                        }
                        // One dot per scored period (the week's days for a day goal).
                        Row {
                            spacing: 4
                            Repeater {
                                model: weekGoal.periods
                                Rectangle {
                                    required property var modelData
                                    readonly property string periodState: GoalText.state(weekGoal.modelData, modelData)
                                    width: 10
                                    height: 10
                                    radius: 2
                                    color: page.win.stateTint(periodState, "transparent")
                                    border.width: periodState === "none" || periodState === "paused" ? 1 : 0
                                    border.color: page.win.muted
                                }
                            }
                        }
                        Label {
                            Layout.preferredWidth: 190
                            horizontalAlignment: Text.AlignRight
                            text: weekGoal.modelData.period === "day"
                                ? qsTr("%1 of %2 reached").arg((weekGoal.counts.green || 0) + (weekGoal.counts.over || 0))
                                    .arg(weekGoal.periods.length)
                                : weekGoal.last ? GoalText.amount(page.win, weekGoal.modelData, weekGoal.last.value) + " / "
                                    + GoalText.amount(page.win, weekGoal.modelData, weekGoal.last.target) + "  "
                                    + GoalText.stateText(GoalText.state(null, weekGoal.last)) : "—"
                            textFormat: Text.PlainText
                            color: weekGoal.modelData.period === "day" ? page.win.text
                                : page.win.stateTint(weekGoal.last ? GoalText.state(null, weekGoal.last) : "none", page.win.muted)
                            font.pixelSize: 13
                            font.features: { "tnum": 1 }
                        }
                    }
                }
            }
        }
    }
}
