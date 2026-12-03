import QtQuick
import QtQuick.Controls
import QtQuick.Layouts
import "../controls"
import "../statistics"
import "../goals/GoalText.js" as GoalText

// Each goal's period totals against its target.
ReportSection {
    id: trendSection
    property var view
    component EmptyLine: ReportEmptyLine { win: trendSection.view.win }
    objectName: "horizonTrendSection"
    visible: !!view.series
    win: view.win
    title: qsTr("Goals")
    detail: view.dayView ? qsTr("that day against floor, standard and ceiling") : qsTr("each period against its standard")
    EmptyLine {
        objectName: "horizonTrendEmpty"
        visible: view.goals.length === 0
        text: qsTr("No goal of this horizon is live in this range.")
    }
    // Day: each goal's meter for that day (its period containing it).
    ColumnLayout {
        objectName: "horizonDayGoals"
        visible: view.dayView && view.goals.length > 0
        Layout.fillWidth: true
        spacing: 10
        Repeater {
            model: view.dayView ? view.goals : []
            GoalMeter {
                required property var modelData
                required property int index
                win: view.win
                goal: view.pointGoal(modelData, index, String(view.shownRange.from || ""), String(view.shownRange.to || ""))
            }
        }
    }
    // Every goal's periods as a line (a lone period shows its value and
    // its labelled standard); a dot selects the bucket it falls in.
    GridLayout {
        visible: !view.dayView
        Layout.fillWidth: true
        columns: view.width > 900 ? 2 : 1
        columnSpacing: 12
        rowSpacing: 12
        Repeater {
            model: view.dayView ? [] : view.goals
            LineChart {
                id: trend
                required property var modelData
                required property int index
                // The server's points (goal_buckets, in the order of goals).
                readonly property var buckets: view.goalBuckets[index] || {}
                readonly property var rows: buckets.points || []
                readonly property var own: modelData.periods || []
                readonly property int reached: own.filter(p => GoalText.reached(p.state)).length
                readonly property int bucketIndex: view.selected && rows.length
                    ? rows.findIndex(r => r.from <= view.selected.to && r.to >= view.selected.from) : -1
                objectName: "horizonTrend_" + modelData.id
                Layout.fillWidth: true
                Layout.preferredHeight: 170
                win: view.win
                tip: view.tip
                border.color: "transparent"
                asLine: true
                weekly: true
                lineColour: view.win.neutralMark
                dotRadius: 3.5
                targetColour: "#c4c0b8"
                series: ({
                    name: String(buckets.label || modelData.counts_text || "") + "  ·  " + GoalText.periodText(modelData, qsTr("day"), qsTr("week"), qsTr("month")),
                    unit: modelData.metric_id ? "" : "min",
                    rollup: "sum",
                    points: rows.map(p => ({ day: p.from, value: p.value === null || p.value === undefined ? null : Number(p.value) }))
                })
                targets: rows.map(p => p.target === null || p.target === undefined ? null : Number(p.target))
                floors: rows.map(p => p.floor === null || p.floor === undefined ? null : Number(p.floor))
                pointColours: rows.map(p => view.win.stateTint(p.state, String(view.win.muted)))
                summaryText: own.length === 0 ? qsTr("no period yet")
                    : rows.length === 1 ? qsTr("1 period so far (%1)").arg(view.spanText(rows[0].from, rows[0].to))
                    : qsTr("%1 of %2 reached").arg(reached).arg(own.length)
                labelOf: p => view.shortDay(p.day)
                axisFormat: modelData.metric_id ? null : (v => view.minutesText(v))
                valueFormat: v => GoalText.amount(view.win, modelData, v)
                selectable: true
                selectedIndex: bucketIndex
                onPointClicked: index => {
                    var r = rows[index]
                    var at = view.periods.findIndex(p => p.from <= r.from && p.to >= r.from)
                    if (at >= 0) view.selectBar(view.periods[at], at)
                }
                onPointDoubleClicked: index => { if (rows[index].from === rows[index].to) view.openDay(rows[index].from) }
                tooltipOf: index => {
                    var r = rows[index]
                    var parts = [view.spanText(r.from, r.to), GoalText.amount(view.win, modelData, r.value)]
                    if (r.target !== null && r.target !== undefined) parts.push(qsTr("standard %1").arg(GoalText.amount(view.win, modelData, r.target)))
                    if (r.floor !== null && r.floor !== undefined) parts.push(qsTr("floor %1").arg(GoalText.amount(view.win, modelData, r.floor)))
                    if (r.state) parts.push(GoalText.stateText(r.state))
                    return parts.join("  ·  ")
                }
            }
        }
    }
}
