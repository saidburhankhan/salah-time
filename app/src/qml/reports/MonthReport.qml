import QtQuick
import QtQuick.Controls
import QtQuick.Layouts
import "ReportText.js" as ReportText

// report.month: colour counts, each horizon project's total with its change
// against the previous month, its month goals, and all work.
ColumnLayout {
    id: view
    objectName: "monthReport"
    property var win
    property var report: ({})
    readonly property var projects: report.projects || []
    readonly property var allWork: report.all_work || ({})
    readonly property real largest: projects.reduce((m, p) => Math.max(m, Number(p.minutes || 0), Number(p.previous_minutes || 0)), 1)
    spacing: 12

    component Counts: RowLayout {
        id: counts
        property var colours: ({})
        spacing: 14
        Repeater {
            model: [
                { key: "green", tint: "#6c9a64", label: qsTr("green") },
                { key: "yellow", tint: "#c49a45", label: qsTr("yellow") },
                { key: "red", tint: "#b5574a", label: qsTr("red") },
                { key: "over", tint: "#6a8fb3", label: qsTr("over") },
                { key: "excused", tint: "transparent", label: qsTr("excused") }
            ]
            Row {
                required property var modelData
                visible: Number(counts.colours[modelData.key] || 0) > 0 || modelData.key !== "excused" && modelData.key !== "over"
                spacing: 5
                Rectangle {
                    anchors.verticalCenter: parent.verticalCenter
                    width: 10
                    height: 10
                    radius: 3
                    color: modelData.tint
                    border.width: modelData.tint === "transparent" ? 1 : 0
                    border.color: view.win.muted
                }
                Label {
                    text: Number(counts.colours[modelData.key] || 0) + " " + modelData.label
                    textFormat: Text.PlainText
                    color: view.win.text
                    font.pixelSize: 13
                }
            }
        }
    }

    ReportSection {
        objectName: "monthReportColours"
        win: view.win
        title: qsTr("Days")
        Counts { colours: view.report.colours || ({}) }
    }

    Repeater {
        model: view.projects
        ReportSection {
            id: row
            required property var modelData
            objectName: "monthReportProject_" + modelData.project.id
            win: view.win
            title: modelData.project.name
            dotColor: modelData.project.color || view.win.muted
            detail: ReportText.kindText(modelData.kind)
            RowLayout {
                Layout.fillWidth: true
                spacing: 12
                TierBar {
                    Layout.fillWidth: true
                    win: view.win
                    value: Number(row.modelData.minutes || 0)
                    maxValue: view.largest
                }
                Label {
                    Layout.preferredWidth: 200
                    horizontalAlignment: Text.AlignRight
                    text: view.win.durationText(row.modelData.minutes) + "  ·  "
                        + qsTr("%1 vs last month").arg(ReportText.change(view.win, row.modelData.change_minutes))
                    textFormat: Text.PlainText
                    color: view.win.text
                    font.pixelSize: 13
                    font.features: { "tnum": 1 }
                }
            }
            Repeater {
                model: row.modelData.goals || []
                GoalLine {
                    required property var modelData
                    win: view.win
                    goal: modelData
                }
            }
            Counts { colours: row.modelData.colours || ({}) }
        }
    }

    ReportSection {
        objectName: "monthReportAllWork"
        win: view.win
        title: qsTr("All work")
        detail: view.win.durationText(view.allWork.minutes) + "  ·  "
            + qsTr("%1 vs last month").arg(ReportText.change(view.win, view.allWork.change_minutes))
        Repeater {
            model: view.allWork.goals || []
            GoalLine {
                required property var modelData
                win: view.win
                goal: modelData
            }
        }
    }
}
