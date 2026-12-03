import QtQuick
import QtQuick.Controls
import QtQuick.Layouts
import "ReportText.js" as ReportText
import "../goals/GoalText.js" as GoalText

// report.day (global): the day's colour, streak and each horizon's Day N,
// then each horizon with its day goals against their tiers (a goal shows
// under its own horizon), and the all-work minutes.
ColumnLayout {
    id: view
    objectName: "dayReport"
    property var win
    property var report: ({})
    readonly property var horizon: report.horizon || ({})
    readonly property var groups: report.horizons || []
    spacing: 12

    function colourText() {
        if (!horizon.colour) return qsTr("No day goal scored")
        var text = GoalText.stateText(horizon.colour)
        return horizon.over ? qsTr("%1 · over a ceiling").arg(text) : text
    }

    ReportSection {
        win: view.win
        RowLayout {
            Layout.fillWidth: true
            spacing: 12
            ColourDot {
                win: view.win
                size: 16
                colour: view.horizon.colour || null
                over: !!view.horizon.over
            }
            Label {
                objectName: "dayReportDay"
                text: view.colourText()
                textFormat: Text.PlainText
                color: view.horizon.colour
                    ? ReportText.dayTint(view.horizon.colour, view.horizon.over, view.win.muted) : view.win.muted
                font.pixelSize: 18
                font.weight: Font.DemiBold
            }
            Item { Layout.fillWidth: true }
            Label {
                text: view.horizon.streak === 1 ? qsTr("Streak 1 day") : qsTr("Streak %1 days").arg(view.horizon.streak || 0)
                textFormat: Text.PlainText
                color: view.win.muted
                font.pixelSize: 13
            }
        }
        Flow {
            Layout.fillWidth: true
            spacing: 18
            Repeater {
                model: view.horizon.horizons || []
                Label {
                    required property var modelData
                    objectName: "dayReportHorizon_" + modelData.id
                    text: String(modelData.name || "") + "  " + (modelData.day
                        ? (modelData.length_days ? qsTr("Day %1 / %2").arg(modelData.day).arg(modelData.length_days)
                                                 : qsTr("Day %1 / ∞").arg(modelData.day))
                        : qsTr("starts in %1 d").arg(modelData.starts_in || 0))
                    textFormat: Text.PlainText
                    color: modelData.day ? "#c4c0b8" : view.win.muted
                    font.pixelSize: 13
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
            period: "day"
        }
    }

    ReportSection {
        objectName: "dayReportAllWork"
        win: view.win
        title: qsTr("All work")
        detail: view.win.durationText(view.report.all_work_minutes || 0)
    }
}
