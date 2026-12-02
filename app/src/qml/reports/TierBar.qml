import QtQuick
import "../goals/GoalText.js" as GoalText

// Minutes against a goal's floor / standard / ceiling: a track with tick
// marks at each tier and a fill in the period's state colour. Without a goal
// the fill is the muted plain bar of `value` against `scale`.
Item {
    id: bar
    property var win
    property var goal: null
    property real value: 0
    // Without a goal: the largest value of the rows beside it.
    property real maxValue: 0
    // Without a goal: an optional reference tick (the planned minutes).
    property real mark: -1
    readonly property real floorValue: goal && goal.floor !== null && goal.floor !== undefined ? Number(goal.floor) : -1
    readonly property real targetValue: goal ? Number(goal.target || 0) : 0
    readonly property real ceilingValue: goal && goal.ceiling !== null && goal.ceiling !== undefined ? Number(goal.ceiling) : -1
    readonly property real topValue: Math.max(1, value, mark, goal ? Math.max(targetValue * 1.25, ceilingValue * 1.08) : maxValue)
    readonly property string goalState: goal ? GoalText.state(goal) : "none"
    implicitHeight: 12
    implicitWidth: 160

    function offset(at) { return Math.round(Math.max(0, Math.min(1, at / topValue)) * width) }

    Rectangle {
        anchors.verticalCenter: parent.verticalCenter
        width: parent.width
        height: 6
        radius: 3
        color: bar.win.border
    }
    Rectangle {
        anchors.verticalCenter: parent.verticalCenter
        width: bar.offset(bar.value)
        height: 6
        radius: 3
        color: bar.goal ? GoalText.stateTint(bar.goalState, bar.win.muted) : "#7d786e"
        opacity: bar.goal && (bar.goalState === "none" || bar.goalState === "paused") ? 0.5 : 1
    }
    Rectangle {
        visible: !bar.goal && bar.mark > 0
        x: bar.offset(bar.mark) - 1
        width: 2
        height: bar.height
        color: bar.win.text
        opacity: 0.8
    }
    Repeater {
        model: bar.goal ? [bar.floorValue, bar.targetValue, bar.ceilingValue] : []
        Rectangle {
            required property real modelData
            required property int index
            visible: modelData >= 0
            x: bar.offset(modelData) - width / 2
            width: index === 1 ? 2 : 1
            height: bar.height
            color: index === 1 ? bar.win.text : bar.win.muted
            opacity: 0.8
        }
    }
}
