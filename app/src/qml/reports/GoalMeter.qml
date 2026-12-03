import QtQuick
import QtQuick.Controls
import QtQuick.Layouts
import "../goals/GoalText.js" as GoalText
import "ReportText.js" as ReportText

// One goal with its period's value against floor / standard / ceiling: a
// state dot, what it counts ("Counts: Quran" / "All work except Work"), a tier bar and the amount in the state colour;
// below, period, kind and the tiers. Used on the horizon cards and in the
// Day / Week / Month reports.
ColumnLayout {
    id: meter
    property var win
    property var goal: ({})
    readonly property string goalState: GoalText.state(goal)
    readonly property var progress: goal.progress || {}
    objectName: "goalMeter_" + String(goal.id || "")
    Layout.fillWidth: true
    spacing: 2

    RowLayout {
        Layout.fillWidth: true
        spacing: 8
        Rectangle {
            width: 8
            height: 8
            radius: 4
            color: meter.win.stateTint(meter.goalState, "transparent")
            border.width: meter.goalState === "none" || meter.goalState === "paused" ? 1 : 0
            border.color: meter.win.muted
        }
        Label {
            objectName: "goalMeterTitle"
            Layout.fillWidth: true
            text: String(meter.goal.counts_text || "")
            textFormat: Text.PlainText
            elide: Text.ElideRight
            color: meter.win.text
            font.pixelSize: 13
        }
        TierBar {
            Layout.preferredWidth: 180
            win: meter.win
            goal: meter.goal
            value: Number(meter.progress.value || 0)
        }
        Label {
            objectName: "goalMeterAmount"
            Layout.preferredWidth: 150
            horizontalAlignment: Text.AlignRight
            text: GoalText.progressAmount(meter.win, meter.goal, meter.progress)
                + " / " + GoalText.amount(meter.win, meter.goal, meter.goal.target)
            textFormat: Text.PlainText
            color: meter.win.stateTint(meter.goalState, meter.win.muted)
            font.pixelSize: 13
            font.features: { "tnum": 1 }
        }
    }
    Label {
        Layout.fillWidth: true
        Layout.leftMargin: 16
        text: [GoalText.periodText(meter.goal, qsTr("Day"), qsTr("Week"), qsTr("Month")),
               GoalText.metricName(meter.win, meter.goal), GoalText.kindText(meter.goal.kind),
               GoalText.tierText(meter.win, meter.goal),
               meter.goal.paused ? qsTr("paused") : ""].filter(Boolean).join("  ·  ")
        textFormat: Text.PlainText
        elide: Text.ElideRight
        color: meter.win.muted
        font.pixelSize: 11
    }
}
