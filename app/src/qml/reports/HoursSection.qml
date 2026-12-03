import QtQuick
import QtQuick.Controls
import QtQuick.Layouts
import "../controls"
import "../statistics"
import "../goals/GoalText.js" as GoalText

// 1. Hours per bucket (day, week or month): a line through one dot per
// bucket, each dot in the bucket's state colour, floor and standard as
// dashed reference lines. (Day: section 4 draws that day by hour.)
ReportSection {
    property var view
    component EmptyLine: ReportEmptyLine { win: hoursSection.view.win }
    id: hoursSection
    objectName: "horizonHoursSection"
    visible: !!view.series && !view.dayView
    win: view.win
    title: qsTr("Hours per %1").arg(view.intervalName((view.series || {}).interval))
    detail: (view.periods.some(p => p.partial) ? qsTr("* partial  ·  ") : "")
        + qsTr("dots in the state colour  ·  dashed: standard  ·  dotted: floor  ·  click a dot for details")
    readonly property bool empty: !view.periods.some(p => Number(p.minutes) > 0 || p.target !== null && p.target !== undefined)
    EmptyLine {
        objectName: "horizonHoursEmpty"
        visible: hoursSection.empty
        text: qsTr("No time counted toward this horizon's goals in this range.")
    }
    LineChart {
        id: hoursChart
        objectName: "horizonHoursChart"
        visible: !hoursSection.empty
        Layout.fillWidth: true
        Layout.preferredHeight: 250
        win: view.win
        tip: view.tip
        border.color: "transparent"
        asLine: true
        lineColour: view.win.neutralMark
        dotRadius: 4
        targetColour: "#c4c0b8"
        showToggle: true
        // A bucket after today has no minutes yet (no dot).
        readonly property var rows: view.periods.map(p => ({ from: p.from, to: p.to, label: p.label, partial: !!p.partial,
                                      minutes: p.minutes === null || p.minutes === undefined ? null : Number(p.minutes),
                                      floor: p.floor, target: p.target, colour: p.colour, over: p.over }))
        series: ({ name: "", unit: "min", rollup: "sum", points: rows.map(r => ({ day: r.from, value: r.minutes })) })
        pointColours: rows.map(r => view.tint(r.colour, r.over))
        targets: rows.map(r => r.target === null || r.target === undefined ? null : Number(r.target))
        floors: rows.map(r => r.floor === null || r.floor === undefined ? null : Number(r.floor))
        showSummary: false
        axisFormat: v => view.minutesText(v)
        valueFormat: v => view.win.durationText(Math.round(v))
        selectable: true
        selectedIndex: view.selected ? view.selected.index : -1
        onPointClicked: index => view.selectBar(rows[index], index)
        onPointDoubleClicked: index => { if (rows[index].from === rows[index].to) view.openDay(rows[index].from) }
        xLabelOf: function(point, index) {
            var n = rows.length
            var every = n <= 10 ? 1 : Math.ceil(n / 10)
            return index % every === 0 ? view.barLabel(rows[index]) : ""
        }
        tooltipOf: function(index) {
            var row = rows[index]
            var parts = [view.barText(row), row.minutes === null ? qsTr("not yet") : view.win.durationText(row.minutes)]
            if (row.target !== null && row.target !== undefined)
                parts.push(qsTr("standard %1").arg(view.win.durationText(Math.round(row.target))))
            if (row.floor !== null && row.floor !== undefined)
                parts.push(qsTr("floor %1").arg(view.win.durationText(Math.round(row.floor))))
            if (row.colour) parts.push(GoalText.stateText(row.over ? "over" : row.colour))
            return parts.join("  ·  ")
        }
        tableHeads: [(view.series || {}).interval === "week" ? qsTr("WEEK") : (view.series || {}).interval === "month" ? qsTr("MONTH") : qsTr("DAY"),
               qsTr("TIME"), qsTr("FLOOR"), qsTr("STANDARD")]
        tableOf: function(point, index) {
            var row = rows[index]
            return [view.barLabel(row), row.minutes === null ? "—" : view.win.formatMinutes(row.minutes),
                    row.floor === null || row.floor === undefined ? "—" : view.win.formatMinutes(Math.round(row.floor)),
                    row.target === null || row.target === undefined ? "—" : view.win.formatMinutes(Math.round(row.target))]
        }
    }
    BucketDetails { view: hoursSection.view }
}
