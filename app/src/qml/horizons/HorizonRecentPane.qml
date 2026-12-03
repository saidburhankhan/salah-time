import QtQuick
import QtQuick.Controls
import QtQuick.Layouts
import "../controls"
import "../goals"
import "../reports"
import "../statistics"
import "../reports/ReportText.js" as ReportText
import "../goals/GoalText.js" as GoalText

// The last 14 days' hours as a line chart, then "Open report".
Pane {
    id: recentPane
    required property var detail
    Layout.fillWidth: true
    padding: 18
    background: Card { win: detail.win }
    contentItem: ColumnLayout {
        spacing: 8
        RowLayout {
            Layout.fillWidth: true
            Label {
                text: qsTr("Last 14 days")
                color: detail.win.text
                font.pixelSize: 14
                font.weight: Font.Medium
            }
            Label {
                Layout.fillWidth: true
                text: detail.recent ? qsTr("%1 counted  ·  dashed: standard  ·  dotted: floor")
                                      .arg(detail.win.durationText(Number(detail.recent.minutes || 0))) : ""
                textFormat: Text.PlainText
                elide: Text.ElideRight
                color: detail.win.muted
                font.pixelSize: 12
            }
            AppButton {
                objectName: "horizonOpenReport_" + detail.horizonId
                win: detail.win
                compact: true
                flat: true
                text: qsTr("Open report →")
                onClicked: detail.openReport()
            }
        }
        Label {
            visible: !detail.recent
            text: backend.offlineMode ? qsTr("Connect to the daemon to see its hours.") : qsTr("Loading…")
            color: detail.win.muted
            font.pixelSize: 12
        }
        LineChart {
            objectName: "horizonRecentChart_" + detail.horizonId
            visible: !!detail.recent
            Layout.fillWidth: true
            Layout.preferredHeight: 190
            win: detail.win
            tip: detail.tip
            border.color: "transparent"
            color: "transparent"
            asLine: true
            lineColour: detail.win.neutralMark
            dotRadius: 4
            targetColour: "#c4c0b8"
            readonly property var rows: detail.recentRows
            series: ({ name: "", unit: "min", rollup: "sum",
                       points: rows.map(p => ({ day: p.from, value: p.from > backend.todayDay ? null : Number(p.minutes || 0) })) })
            pointColours: rows.map(p => p.colour ? detail.win.dayTint(p.colour, p.over, detail.win.muted) : "#4a4740")
            targets: rows.map(p => p.target === null || p.target === undefined ? null : Number(p.target))
            floors: rows.map(p => p.floor === null || p.floor === undefined ? null : Number(p.floor))
            showSummary: false
            showToggle: false
            axisFormat: v => detail.minutesText(v)
            valueFormat: v => detail.win.durationText(Math.round(v))
            // Every other day, counted back from the last one.
            xLabelOf: (p, index) => (rows.length - 1 - index) % 2 === 0 ? detail.win.shortDate(p.day) : ""
            tooltipOf: index => {
                var p = rows[index]
                var parts = [detail.win.dateLabel(p.from), detail.win.durationText(Number(p.minutes || 0))]
                if (p.target !== null && p.target !== undefined) parts.push(qsTr("standard %1").arg(detail.win.durationText(Math.round(p.target))))
                if (p.floor !== null && p.floor !== undefined) parts.push(qsTr("floor %1").arg(detail.win.durationText(Math.round(p.floor))))
                if (p.colour) parts.push(GoalText.stateText(p.over ? "over" : p.colour))
                return parts.join("  ·  ")
            }
        }
    }
}
