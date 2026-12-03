import QtQuick
import QtQuick.Controls
import QtQuick.Layouts
import "ReportText.js" as ReportText

// report.month: colour counts, then each horizon with its own colour counts
// and its month goals against their tiers, and all work with its change
// against the previous month.
ColumnLayout {
    id: view
    objectName: "monthReport"
    property var win
    property var report: ({})
    readonly property var groups: report.horizons || []
    readonly property var allWork: report.all_work || ({})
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
                { key: "over", tint: "#6a8fb3", label: qsTr("over") }
            ]
            Row {
                required property var modelData
                visible: Number(counts.colours[modelData.key] || 0) > 0 || modelData.key !== "over"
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
        model: view.groups
        HorizonGoals {
            required property var modelData
            win: view.win
            horizon: modelData
            period: "month"
        }
    }

    ReportSection {
        objectName: "monthReportAllWork"
        win: view.win
        title: qsTr("All work")
        detail: view.win.durationText(view.allWork.minutes) + "  ·  "
            + qsTr("%1 vs last month").arg(ReportText.change(view.win, view.allWork.change_minutes))
    }
}
