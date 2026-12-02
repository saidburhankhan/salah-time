import QtQuick
import QtQuick.Controls
import QtQuick.Layouts
import "ReportText.js" as ReportText

// report.week: the seven days' colours, each horizon project's planned vs
// done, its week goals and distractions per hour, and all work.
ColumnLayout {
    id: view
    objectName: "weekReport"
    property var win
    property var report: ({})
    readonly property var projects: report.projects || []
    readonly property var allWork: report.all_work || ({})
    // Monday to Sunday; days after today (or before Day 1) stay empty.
    readonly property var strip: {
        var out = []
        if (!report.week) return out
        var first = Date.fromLocaleString(Qt.locale(), report.week, "yyyy-MM-dd")
        var byDate = {}
        for (var d of (report.days || [])) byDate[d.date] = d
        for (var i = 0; i < 7; i++) {
            var day = new Date(first.getFullYear(), first.getMonth(), first.getDate() + i)
            var iso = win.iso(day)
            out.push({ date: iso, label: Qt.locale("en_US").toString(day, "ddd d"), info: byDate[iso] || null })
        }
        return out
    }
    readonly property real largest: projects.reduce((m, p) => Math.max(m, Number(p.minutes || 0), Number(p.planned_minutes || 0)), 1)
    spacing: 12

    ReportSection {
        objectName: "weekReportDays"
        win: view.win
        title: qsTr("Days")
        detail: ReportText.countsText(view.report.colours)
        RowLayout {
            Layout.fillWidth: true
            spacing: 6
            Repeater {
                model: view.strip
                ColumnLayout {
                    id: cell
                    required property var modelData
                    Layout.preferredWidth: 64
                    spacing: 4
                    ColourDot {
                        objectName: "weekDay_" + cell.modelData.date
                        Layout.alignment: Qt.AlignHCenter
                        win: view.win
                        size: 22
                        square: true
                        opacity: cell.modelData.info ? 1 : 0.25
                        colour: cell.modelData.info ? cell.modelData.info.colour : null
                        over: cell.modelData.info ? !!cell.modelData.info.over : false
                        excused: cell.modelData.info ? !!cell.modelData.info.excused : false
                    }
                    Label {
                        Layout.alignment: Qt.AlignHCenter
                        text: cell.modelData.label + "\n" + (cell.modelData.info && cell.modelData.info.day ? qsTr("Day %1").arg(cell.modelData.info.day) : " ")
                        horizontalAlignment: Text.AlignHCenter
                        textFormat: Text.PlainText
                        color: view.win.muted
                        font.pixelSize: 11
                    }
                }
            }
        }
    }

    Repeater {
        model: view.projects
        ReportSection {
            id: row
            required property var modelData
            objectName: "weekReportProject_" + modelData.project.id
            win: view.win
            title: modelData.project.name
            dotColor: modelData.project.color || view.win.muted
            detail: ReportText.kindText(modelData.kind)
            RowLayout {
                Layout.fillWidth: true
                spacing: 12
                Label {
                    Layout.preferredWidth: 60
                    text: qsTr("Done")
                    color: view.win.muted
                    font.pixelSize: 12
                }
                TierBar {
                    Layout.fillWidth: true
                    win: view.win
                    value: Number(row.modelData.minutes || 0)
                    mark: Number(row.modelData.planned_minutes || 0) || -1
                    maxValue: view.largest
                }
                Label {
                    Layout.preferredWidth: 170
                    horizontalAlignment: Text.AlignRight
                    text: view.win.durationText(row.modelData.minutes)
                        + (row.modelData.planned_minutes ? " " + qsTr("of %1 planned").arg(view.win.durationText(row.modelData.planned_minutes)) : "")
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
            Label {
                Layout.fillWidth: true
                text: ReportText.countsText(row.modelData.colours)
                    + "  ·  " + qsTr("%1 sessions").arg(row.modelData.sessions || 0)
                    + "  ·  " + qsTr("distractions/h %1").arg(view.win.numberText(row.modelData.distractions_per_hour))
                textFormat: Text.PlainText
                wrapMode: Text.WordWrap
                color: view.win.muted
                font.pixelSize: 12
            }
        }
    }

    ReportSection {
        objectName: "weekReportAllWork"
        win: view.win
        title: qsTr("All work")
        detail: view.win.durationText(view.allWork.minutes)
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
