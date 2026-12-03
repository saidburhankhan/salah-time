import QtQuick
import QtQuick.Controls
import QtQuick.Layouts
import "../reports"
import "../statistics"
import "../reports/ReportText.js" as ReportText
import "../goals/GoalText.js" as GoalText

// The day report under the calendar: report.day for the calendar's selected
// day, one block per horizon running that day (name, Day N), then each of
// its day goals: what it counts and its kind, the value against floor /
// standard / ceiling as a tier bar in the state colour, and the amounts;
// under them its counted minutes by start hour as a line chart. A horizon's name
// row opens its report, like its card on Horizons and Reports.
ReportSection {
    id: card
    objectName: "todayDayReport"
    readonly property string day: backend.selectedDay
    readonly property var report: backend.dayReport.day ? backend.dayReport : null
    // The report is for the selected day once it arrives.
    readonly property bool current: !!report && String(report.day || "") === day
    readonly property var running: current ? (report.horizons || []).filter(h => h.running) : []
    title: qsTr("Day report")
    detail: day ? win.dateLabel(day) : ""

    function load() { if (card.visible && card.day) backend.loadDayReport(card.day) }
    onDayChanged: load()
    onVisibleChanged: load()
    Component.onCompleted: load()

    Label {
        objectName: "todayDayReportEmpty"
        visible: card.running.length === 0
        Layout.fillWidth: true
        text: backend.offlineMode ? qsTr("Connect to the daemon to see the day report.")
            : !card.current ? qsTr("Loading…") : qsTr("No horizon runs on this day.")
        textFormat: Text.PlainText
        wrapMode: Text.WordWrap
        color: card.win.muted
        font.pixelSize: 12
    }

    Repeater {
        model: card.running
        ColumnLayout {
            id: block
            required property var modelData
            required property int index
            objectName: "todayDayHorizon_" + modelData.id
            Layout.fillWidth: true
            Layout.topMargin: index > 0 ? 8 : 0
            spacing: 6
            RowLayout {
                objectName: "todayDayHorizonHead_" + block.modelData.id
                Layout.fillWidth: true
                spacing: 8
                function openReport() { card.win.openHorizonReport(String(block.modelData.id), "horizon") }
                TapHandler { onTapped: card.win.openHorizonReport(String(block.modelData.id), "horizon") }
                HoverHandler { cursorShape: Qt.PointingHandCursor }
                ColourDot {
                    win: card.win
                    size: 10
                    colour: block.modelData.colour || null
                    over: !!block.modelData.over
                }
                Label {
                    Layout.fillWidth: true
                    text: String(block.modelData.name || "")
                    textFormat: Text.PlainText
                    elide: Text.ElideRight
                    color: card.win.text
                    font.pixelSize: 13
                    font.weight: Font.DemiBold
                }
                Label {
                    objectName: "todayDayHorizonDay"
                    text: (block.modelData.length_days ? qsTr("Day %1 / %2").arg(block.modelData.day).arg(block.modelData.length_days)
                                                       : qsTr("Day %1 / ∞").arg(block.modelData.day))
                        + (block.modelData.final_review_due ? "  ·  " + qsTr("final review due") : "")
                    textFormat: Text.PlainText
                    color: card.win.muted
                    font.pixelSize: 12
                    font.features: { "tnum": 1 }
                }
            }
            Label {
                visible: (block.modelData.goals || []).length === 0
                text: qsTr("No day goal.")
                textFormat: Text.PlainText
                color: card.win.muted
                font.pixelSize: 12
            }
            Repeater {
                model: block.modelData.goals || []
                ColumnLayout {
                    id: goalRow
                    required property var modelData
                    readonly property string goalState: GoalText.state(modelData)
                    objectName: "todayDayGoal_" + modelData.id
                    Layout.fillWidth: true
                    spacing: 2
                    RowLayout {
                        Layout.fillWidth: true
                        spacing: 6
                        Label {
                            objectName: "todayDayGoalCounts"
                            Layout.fillWidth: true
                            text: String(goalRow.modelData.counts_text || "")
                                + (goalRow.modelData.kind ? "  ·  " + ReportText.kindText(goalRow.modelData.kind) : "")
                            textFormat: Text.PlainText
                            elide: Text.ElideRight
                            color: "#c4c0b8"
                            font.pixelSize: 12
                        }
                        Label {
                            objectName: "todayDayGoalAmount"
                            text: GoalText.progressAmount(card.win, goalRow.modelData, goalRow.modelData.progress || {})
                                + " / " + GoalText.amount(card.win, goalRow.modelData, goalRow.modelData.target)
                            textFormat: Text.PlainText
                            color: card.win.stateTint(goalRow.goalState, card.win.muted)
                            font.pixelSize: 12
                            font.features: { "tnum": 1 }
                        }
                    }
                    TierBar {
                        Layout.fillWidth: true
                        win: card.win
                        goal: goalRow.modelData
                        value: Number((goalRow.modelData.progress || {}).value || 0)
                    }
                    Label {
                        Layout.fillWidth: true
                        text: GoalText.tierText(card.win, goalRow.modelData)
                        textFormat: Text.PlainText
                        elide: Text.ElideRight
                        color: card.win.muted
                        font.pixelSize: 10
                    }
                }
            }
            // When in the day its counted work happened: a line through one
            // dot per start hour, each dot in the horizon's day colour (a
            // chart by default; Table is the secondary view).
            LineChart {
                id: hourChart
                readonly property var hours: block.modelData.by_hour || []
                objectName: "todayDayHours_" + block.modelData.id
                visible: hours.some(h => Number(h.minutes) > 0)
                Layout.fillWidth: true
                Layout.preferredHeight: 150
                win: card.win
                border.color: "transparent"
                color: "transparent"
                asLine: true
                lineColour: card.win.neutralMark
                dotRadius: 3.5
                series: ({ name: qsTr("%1 by hour").arg(card.win.durationText(Number(block.modelData.minutes || 0))),
                           unit: "min", rollup: "sum",
                           points: hours.map(h => ({ day: String(h.hour), value: Number(h.minutes || 0) })) })
                // An hour with work in the horizon's day colour; empty hours neutral.
                pointColours: hours.map(h => Number(h.minutes) > 0
                    ? card.win.dayTint(block.modelData.colour, block.modelData.over, card.win.neutralMark) : card.win.neutralMark)
                showSummary: false
                axisFormat: v => card.win.durationText(Math.round(v))
                xLabelOf: (p, index) => index % 6 === 0 ? String(p.day).padStart(2, "0") : ""
                tableHeads: [qsTr("HOUR"), qsTr("TIME")]
                tableOf: p => [String(p.day).padStart(2, "0") + ":00", card.win.formatMinutes(p.value)]
            }
        }
    }
}
