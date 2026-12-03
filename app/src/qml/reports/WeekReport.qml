import QtQuick
import QtQuick.Controls
import QtQuick.Layouts
import "ReportText.js" as ReportText

// report.week: the seven days' colours, then each horizon with its own
// colour counts and its week goals against their tiers, and all work.
ColumnLayout {
    id: view
    objectName: "weekReport"
    property var win
    property var report: ({})
    readonly property var groups: report.horizons || []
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
                    }
                    Label {
                        Layout.alignment: Qt.AlignHCenter
                        text: cell.modelData.label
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
        model: view.groups
        HorizonGoals {
            required property var modelData
            win: view.win
            horizon: modelData
            period: "week"
        }
    }

    ReportSection {
        objectName: "weekReportAllWork"
        win: view.win
        title: qsTr("All work")
        detail: view.win.durationText(view.report.all_work_minutes || 0)
    }
}
