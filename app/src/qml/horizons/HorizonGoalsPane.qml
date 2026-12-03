import QtQuick
import QtQuick.Controls
import QtQuick.Layouts
import "../controls"
import "../goals"
import "../reports"
import "../statistics"
import "../reports/ReportText.js" as ReportText
import "../goals/GoalText.js" as GoalText

// The horizon's goals, a row each, with the inline trend of the picked one.
Pane {
    id: goalsPane
    required property var detail
    Layout.fillWidth: true
    padding: 18
    background: Card { win: detail.win }
    contentItem: ColumnLayout {
        spacing: 10
        RowLayout {
            Layout.fillWidth: true
            Label {
                text: qsTr("Goals")
                color: detail.win.text
                font.pixelSize: 14
                font.weight: Font.Medium
            }
            Label {
                objectName: "horizonGoalsTitle_" + detail.horizonId
                Layout.fillWidth: true
                text: detail.activeGoals.length === 0 ? qsTr("none yet")
                    : detail.activeGoals.length === 1 ? qsTr("1 goal  ·  click one for its trend")
                    : qsTr("%1 goals  ·  click one for its trend").arg(detail.activeGoals.length)
                textFormat: Text.PlainText
                color: detail.win.muted
                font.pixelSize: 12
            }
        }
        Label {
            objectName: "horizonNoGoals_" + detail.horizonId
            visible: detail.activeGoals.length === 0
            Layout.fillWidth: true
            text: detail.ended ? qsTr("Its goals ended with it.")
                : qsTr("Add a goal with Edit: what it counts, a day, week or month target, and an optional floor and ceiling.")
            textFormat: Text.PlainText
            wrapMode: Text.WordWrap
            color: detail.win.muted
            font.pixelSize: 12
        }
        Repeater {
            model: detail.activeGoals
            ColumnLayout {
                id: goalEntry
                required property var modelData
                readonly property bool open: detail.trendGoal === String(modelData.id)
                readonly property var history: open && backend.goalHistoryId === String(modelData.id)
                    ? Array.prototype.slice.call(backend.goalHistory || []).sort((a, b) => String(a.from).localeCompare(String(b.from))) : []
                objectName: "horizonGoal_" + modelData.id
                Layout.fillWidth: true
                spacing: 6
                function toggle() { detail.toggleTrend(modelData) }
                Rectangle {
                    Layout.fillWidth: true
                    implicitHeight: goalLine.implicitHeight + 12
                    radius: 6
                    color: goalTap.hovered || goalEntry.open ? detail.win.hoverFill : "transparent"
                    HoverHandler { id: goalTap; cursorShape: Qt.PointingHandCursor }
                    TapHandler {
                        objectName: "horizonGoalTap_" + goalEntry.modelData.id
                        gesturePolicy: TapHandler.ReleaseWithinBounds
                        onTapped: goalEntry.toggle()
                    }
                    RowLayout {
                        id: goalLine
                        x: 6
                        y: 6
                        width: parent.width - 12
                        spacing: 8
                        GoalMeter {
                            Layout.fillWidth: true
                            win: detail.win
                            goal: goalEntry.modelData
                        }
                        Label {
                            objectName: "horizonGoalNeedsCounts_" + goalEntry.modelData.id
                            visible: GoalText.needsCounts(goalEntry.modelData)
                            text: qsTr("Needs Counts")
                            textFormat: Text.PlainText
                            color: detail.win.attentionText
                            font.pixelSize: 11
                            leftPadding: 6
                            rightPadding: 6
                            topPadding: 2
                            bottomPadding: 2
                            background: Rectangle {
                                radius: 4
                                color: detail.win.attentionFill
                                border.color: detail.win.attentionBorder
                            }
                        }
                        Label {
                            text: goalEntry.open ? "▾" : "▸"
                            color: detail.win.muted
                            font.pixelSize: 12
                        }
                    }
                }
                Label {
                    visible: goalEntry.open && goalEntry.history.length === 0
                    Layout.leftMargin: 16
                    text: qsTr("Loading its periods…")
                    color: detail.win.muted
                    font.pixelSize: 12
                }
                LineChart {
                    objectName: "horizonGoalTrend_" + goalEntry.modelData.id
                    visible: goalEntry.open && goalEntry.history.length > 0
                    Layout.fillWidth: true
                    Layout.preferredHeight: 170
                    win: detail.win
                    tip: detail.tip
                    border.color: "transparent"
                    asLine: true
                    weekly: true
                    lineColour: detail.win.neutralMark
                    dotRadius: 3.5
                    targetColour: "#c4c0b8"
                    readonly property var rows: goalEntry.history
                    series: ({ name: GoalText.periodText(goalEntry.modelData, qsTr("Each day"), qsTr("Each week"), qsTr("Each month")),
                               unit: goalEntry.modelData.metric_id ? "" : "min", rollup: "sum",
                               points: rows.map(r => ({ day: r.from, value: r.value === null || r.value === undefined ? null : Number(r.value) })) })
                    targets: rows.map(r => r.target === null || r.target === undefined ? null : Number(r.target))
                    floors: rows.map(r => r.floor === null || r.floor === undefined ? null : Number(r.floor))
                    pointColours: rows.map(r => detail.win.stateTint(r.state, String(detail.win.muted)))
                    summaryText: qsTr("%1 of %2 reached").arg(rows.filter(r => GoalText.reached(r.state)).length).arg(rows.length)
                    labelOf: p => detail.win.shortDate(p.day)
                    axisFormat: goalEntry.modelData.metric_id ? null : (v => detail.minutesText(v))
                    valueFormat: v => GoalText.amount(detail.win, goalEntry.modelData, v)
                    tooltipOf: index => {
                        var r = rows[index]
                        var parts = [r.from === r.to ? detail.win.dateLabel(r.from) : detail.win.dateLabel(r.from) + " – " + detail.win.dateLabel(r.to),
                                     GoalText.amount(detail.win, goalEntry.modelData, r.value)]
                        if (r.target !== null && r.target !== undefined) parts.push(qsTr("standard %1").arg(GoalText.amount(detail.win, goalEntry.modelData, r.target)))
                        if (r.floor !== null && r.floor !== undefined) parts.push(qsTr("floor %1").arg(GoalText.amount(detail.win, goalEntry.modelData, r.floor)))
                        parts.push(GoalText.stateText(r.state))
                        return parts.join("  ·  ")
                    }
                }
            }
        }
    }
}
