import QtQuick
import QtQuick.Controls
import QtQuick.Layouts
import "ReportText.js" as ReportText

// report.block: the share of green / yellow / red days overall and per
// horizon project, hours, and outcome-test values by day.
ColumnLayout {
    id: view
    objectName: "blockReport"
    property var win
    property var report: ({})
    readonly property var projects: report.projects || []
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
        detail: qsTr("%1 scored · %2 excused · %3 without goal").arg(view.report.adherence ? view.report.adherence.scored : 0)
            .arg(view.report.adherence ? view.report.adherence.excused : 0).arg(view.report.adherence ? view.report.adherence.none : 0)
        Shares { adherence: view.report.adherence || ({}) }
        Label {
            text: qsTr("All work %1").arg(view.win.durationText(view.report.all_work_minutes))
            textFormat: Text.PlainText
            color: view.win.muted
            font.pixelSize: 12
        }
    }

    Repeater {
        model: view.projects
        ReportSection {
            id: row
            required property var modelData
            objectName: "blockReportProject_" + modelData.project.id
            win: view.win
            title: modelData.project.name
            dotColor: modelData.project.color || view.win.muted
            detail: ReportText.kindText(modelData.kind) + "  ·  " + qsTr("%1 h").arg(view.win.numberText(modelData.hours))
                + "  ·  " + qsTr("%1 sessions").arg(modelData.sessions || 0)
            Shares { adherence: row.modelData.adherence || ({}) }
            TestList {
                Layout.fillWidth: true
                win: view.win
                tests: row.modelData.tests || []
            }
        }
    }
}
