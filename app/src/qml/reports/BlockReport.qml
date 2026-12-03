import QtQuick
import QtQuick.Controls
import QtQuick.Layouts
import "ReportText.js" as ReportText
import "../goals/GoalText.js" as GoalText

// report.block (one horizon): the share of green / yellow / red days, then
// each of its goals with its periods in the block (one square per period in
// its state colour) and their counts, and the outcome-test values by day.
ColumnLayout {
    id: view
    objectName: "blockReport"
    property var win
    property var report: ({})
    readonly property var goals: report.goals || []
    spacing: 12

    component Shares: RowLayout {
        id: shares
        property var adherence: ({})
        Layout.fillWidth: true
        spacing: 12
        AdherenceBar {
            Layout.fillWidth: true
            win: view.win
            adherence: shares.adherence
            implicitHeight: 10
        }
        Label {
            Layout.preferredWidth: 260
            horizontalAlignment: Text.AlignRight
            text: shares.adherence.scored
                ? qsTr("%1 green · %2 yellow · %3 red").arg(ReportText.percent(shares.adherence.green_percent))
                    .arg(ReportText.percent(shares.adherence.yellow_percent)).arg(ReportText.percent(shares.adherence.red_percent))
                : qsTr("No scored days")
            textFormat: Text.PlainText
            color: view.win.text
            font.pixelSize: 12
            font.features: { "tnum": 1 }
        }
    }

    ReportSection {
        objectName: "blockReportAdherence"
        win: view.win
        title: qsTr("Every day")
        detail: qsTr("%1 scored · %2 without goal").arg(view.report.adherence ? view.report.adherence.scored : 0)
            .arg(view.report.adherence ? view.report.adherence.none : 0)
        Shares { adherence: view.report.adherence || ({}) }
        Label {
            text: qsTr("All work %1").arg(view.win.durationText(view.report.all_work_minutes))
            textFormat: Text.PlainText
            color: view.win.muted
            font.pixelSize: 12
        }
    }

    Label {
        visible: view.goals.length === 0
        Layout.fillWidth: true
        text: qsTr("This horizon has no goal in the block. Add goals on the Horizons page.")
        textFormat: Text.PlainText
        wrapMode: Text.WordWrap
        color: view.win.muted
    }

    Repeater {
        model: view.goals
        ReportSection {
            id: row
            required property var modelData
            objectName: "blockReportGoal_" + modelData.id
            win: view.win
            title: GoalText.scopeText(modelData)
            detail: [GoalText.periodText(modelData, qsTr("Day"), qsTr("Week"), qsTr("Month")),
                     GoalText.kindText(modelData.kind), GoalText.tierText(view.win, modelData)].filter(Boolean).join("  ·  ")
            Shares { adherence: ReportText.stateShares(row.modelData.counts) }
            Flow {
                Layout.fillWidth: true
                spacing: 3
                Repeater {
                    model: row.modelData.periods || []
                    Rectangle {
                        required property var modelData
                        width: 10
                        height: 10
                        radius: 2
                        color: GoalText.stateTint(GoalText.state(null, modelData), "transparent")
                        border.width: color.a === 0 ? 1 : 0
                        border.color: view.win.border
                    }
                }
            }
            Label {
                Layout.fillWidth: true
                text: ReportText.stateCountsText(row.modelData.counts)
                textFormat: Text.PlainText
                wrapMode: Text.WordWrap
                color: view.win.muted
                font.pixelSize: 12
            }
        }
    }

    ReportSection {
        objectName: "blockReportTests"
        visible: (view.report.tests || []).length > 0
        win: view.win
        TestList {
            Layout.fillWidth: true
            win: view.win
            tests: view.report.tests || []
        }
    }
}
