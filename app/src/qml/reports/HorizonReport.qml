import QtQuick
import QtQuick.Controls
import QtQuick.Layouts
import "ReportText.js" as ReportText

// report.horizon: Day N, then per goal (each project span) its goal day of
// its length, type and outcome, adherence per block, the checkpoints with
// their decisions and the outcome-test values; past checkpoint reviews last.
ColumnLayout {
    id: view
    objectName: "horizonReport"
    property var win
    property var report: ({})
    property var reviews: []
    readonly property var horizon: report.horizon || ({})
    readonly property var goals: report.goals || []
    spacing: 12

    ReportSection {
        win: view.win
        RowLayout {
            Layout.fillWidth: true
            spacing: 12
            Label {
                objectName: "horizonReportDay"
                text: qsTr("Day %1").arg(view.horizon.day || 0)
                textFormat: Text.PlainText
                color: view.win.text
                font.pixelSize: 20
                font.weight: Font.DemiBold
            }
            Label {
                text: qsTr("Block %1 of %2 days").arg(view.horizon.block || 0).arg(view.horizon.block_days || 100)
                textFormat: Text.PlainText
                color: view.win.muted
                font.pixelSize: 14
            }
            Item { Layout.fillWidth: true }
            Label {
                text: view.horizon.start_day ? qsTr("Since %1").arg(view.win.dateLabel(view.horizon.start_day)) : ""
                textFormat: Text.PlainText
                color: view.win.muted
                font.pixelSize: 13
            }
        }
    }

    Repeater {
        model: view.goals
        ReportSection {
            id: row
            required property var modelData
            readonly property bool open: modelData.length_days === null || modelData.length_days === undefined
            readonly property bool closed: !!modelData.left_on
            objectName: "horizonReportGoal_" + modelData.membership_id
            win: view.win
            title: modelData.project.name + (closed ? "  ·  " + qsTr("ended %1").arg(view.win.dateLabel(modelData.left_on)) : "")
            dotColor: modelData.project.color || view.win.muted
            detail: ReportText.kindText(modelData.kind)
            opacity: closed ? 0.75 : 1
            Label {
                visible: !!row.modelData.outcome
                Layout.fillWidth: true
                text: qsTr("Outcome: %1").arg(row.modelData.outcome || "")
                textFormat: Text.PlainText
                wrapMode: Text.WordWrap
                color: view.win.text
                font.pixelSize: 13
            }
            RowLayout {
                Layout.fillWidth: true
                spacing: 12
                Label {
                    objectName: "horizonGoalDay_" + row.modelData.membership_id
                    text: row.open ? qsTr("Goal day %1 / ∞").arg(row.modelData.goal_day)
                        : qsTr("Goal day %1 / %2").arg(row.modelData.goal_day).arg(row.modelData.length_days)
                    textFormat: Text.PlainText
                    color: view.win.text
                    font.pixelSize: 14
                    font.weight: Font.DemiBold
                }
                Label {
                    Layout.fillWidth: true
                    text: qsTr("joined %1").arg(view.win.dateLabel(row.modelData.joined_on))
                        + (row.modelData.ends_on ? "  ·  " + qsTr("ends %1").arg(view.win.dateLabel(row.modelData.ends_on)) : "")
                        + "  ·  " + qsTr("checkpoint every %1 days").arg(row.modelData.checkpoint_every)
                        + (row.modelData.next_checkpoint ? "  ·  " + qsTr("next in %1 days").arg(row.modelData.next_checkpoint.days_left) : "")
                    textFormat: Text.PlainText
                    elide: Text.ElideRight
                    color: view.win.muted
                    font.pixelSize: 12
                }
            }
            CheckpointTrack {
                Layout.fillWidth: true
                win: view.win
                goal: row.modelData
            }
            Label {
                visible: (row.modelData.adherence || []).length > 0
                text: qsTr("Adherence per block")
                color: view.win.muted
                font.pixelSize: 12
            }
            Flow {
                Layout.fillWidth: true
                spacing: 12
                Repeater {
                    model: row.modelData.adherence || []
                    ColumnLayout {
                        id: block
                        required property var modelData
                        spacing: 3
                        AdherenceBar {
                            Layout.preferredWidth: 96
                            win: view.win
                            adherence: block.modelData
                        }
                        Label {
                            text: qsTr("B%1").arg(block.modelData.block) + "  " + (block.modelData.scored
                                ? qsTr("%1 green").arg(ReportText.percent(block.modelData.green_percent)) : "—")
                            textFormat: Text.PlainText
                            color: view.win.muted
                            font.pixelSize: 11
                            font.features: { "tnum": 1 }
                        }
                    }
                }
            }
            TestList {
                Layout.fillWidth: true
                win: view.win
                tests: row.modelData.tests || []
            }
        }
    }

    ReportSection {
        objectName: "horizonReportReviews"
        visible: view.reviews.length > 0
        win: view.win
        title: qsTr("Checkpoint reviews")
        detail: String(view.reviews.length)
        ReviewHistory {
            Layout.fillWidth: true
            win: view.win
            reviews: view.reviews
        }
    }
}
