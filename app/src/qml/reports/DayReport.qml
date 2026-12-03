import QtQuick
import QtQuick.Controls
import QtQuick.Layouts
import "ReportText.js" as ReportText
import "../goals/GoalText.js" as GoalText

// report.day (global): the day's colour, streak and each horizon's Day N,
// then each attached project's minutes against its day goal tiers (with the
// horizons it is in) and the plan lines of its routines and tasks, and the
// all-work line.
ColumnLayout {
    id: view
    objectName: "dayReport"
    property var win
    property var report: ({})
    readonly property var horizon: report.horizon || ({})
    readonly property var projects: report.projects || []
    readonly property var allWork: report.all_work || ({})
    readonly property real largest: projects.reduce((m, p) => Math.max(m, Number(p.minutes || 0)), 1)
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
        model: view.projects
        ReportSection {
            id: row
            required property var modelData
            readonly property var goal: ReportText.minutesGoal(modelData.goals, modelData.project.id)
            readonly property var lines: (modelData.routines || []).map(r => Object.assign({ routine: true }, r))
                .concat((modelData.tasks || []).map(t => Object.assign({ routine: false }, t)))
            objectName: "dayReportProject_" + modelData.project.id
            win: view.win
            title: modelData.project.name
            dotColor: modelData.project.color || view.win.muted
            detail: ReportText.attachmentsText(modelData.horizons, modelData.kind)
            RowLayout {
                Layout.fillWidth: true
                spacing: 12
                ColourDot {
                    win: view.win
                    colour: row.modelData.colour
                    over: !!row.modelData.over
                }
                TierBar {
                    Layout.fillWidth: true
                    win: view.win
                    goal: row.goal
                    value: Number(row.modelData.minutes || 0)
                    maxValue: view.largest
                }
                Label {
                    Layout.preferredWidth: 230
                    horizontalAlignment: Text.AlignRight
                    text: view.win.durationText(row.modelData.minutes)
                        + (row.goal ? " / " + GoalText.amount(view.win, row.goal, row.goal.target) : "")
                        + (row.modelData.planned_minutes ? "  ·  " + qsTr("plan %1").arg(view.win.durationText(row.modelData.planned_minutes)) : "")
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
            Repeater {
                model: row.lines
                RowLayout {
                    id: plan
                    required property var modelData
                    Layout.fillWidth: true
                    spacing: 8
                    Label {
                        text: plan.modelData.done ? "✓" : plan.modelData.routine ? "↻" : "•"
                        color: plan.modelData.done ? "#6c9a64" : view.win.muted
                        font.pixelSize: 12
                        Layout.preferredWidth: 14
                    }
                    Label {
                        Layout.fillWidth: true
                        text: plan.modelData.title
                        textFormat: Text.PlainText
                        elide: Text.ElideRight
                        color: view.win.text
                        font.pixelSize: 13
                    }
                    Label {
                        text: view.win.durationText(plan.modelData.minutes)
                            + (plan.modelData.planned_minutes ? " / " + view.win.durationText(plan.modelData.planned_minutes) : "")
                        textFormat: Text.PlainText
                        color: Number(plan.modelData.minutes) >= Number(plan.modelData.planned_minutes || 0) && plan.modelData.minutes > 0
                            ? "#6c9a64" : view.win.muted
                        font.pixelSize: 12
                        font.features: { "tnum": 1 }
                    }
                }
            }
            Label {
                visible: !row.goal && (row.modelData.goals || []).length === 0 && row.lines.length === 0
                text: qsTr("No day goal and nothing planned.")
                color: view.win.muted
                font.pixelSize: 12
            }
        }
    }

    ReportSection {
        objectName: "dayReportAllWork"
        win: view.win
        title: qsTr("All work")
        detail: view.win.durationText(view.allWork.minutes)
        visible: true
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
