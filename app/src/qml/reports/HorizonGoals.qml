import QtQuick
import QtQuick.Controls
import QtQuick.Layouts
import "ReportText.js" as ReportText
import "../goals/GoalText.js" as GoalText

// One horizon of a Day / Week / Month report: its name and Day N, its own
// colour (the day's, or its colour counts over the range) and its goals of
// that period, each against its tiers. A horizon with no goal for the
// period says so.
ReportSection {
    id: group
    property var horizon: ({})
    // "day", "week" or "month": what the empty line names.
    property string period: "day"
    readonly property var goals: horizon.goals || []
    objectName: "reportHorizon_" + String(horizon.id || "")
    title: String(horizon.name || "")
    detail: ReportText.horizonDayText(win, horizon)
    dotColor: horizon.colour ? ReportText.dayTint(horizon.colour, horizon.over, win.muted) : "transparent"

    Label {
        visible: !!group.horizon.colours
        Layout.fillWidth: true
        text: ReportText.countsText(group.horizon.colours)
        textFormat: Text.PlainText
        wrapMode: Text.WordWrap
        color: group.win.muted
        font.pixelSize: 12
    }
    Label {
        visible: group.horizon.running === false
        Layout.fillWidth: true
        text: qsTr("Not running that day: its goals do not colour it.")
        textFormat: Text.PlainText
        color: group.win.muted
        font.pixelSize: 12
    }
    Repeater {
        model: group.goals
        GoalMeter {
            required property var modelData
            win: group.win
            goal: modelData
        }
    }
    Label {
        visible: group.goals.length === 0
        Layout.fillWidth: true
        text: group.period === "week" ? qsTr("No week goal in this horizon.")
            : group.period === "month" ? qsTr("No month goal in this horizon.")
            : qsTr("No day goal in this horizon.")
        textFormat: Text.PlainText
        color: group.win.muted
        font.pixelSize: 12
    }
}
