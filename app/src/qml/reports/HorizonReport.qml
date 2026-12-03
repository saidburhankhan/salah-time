import QtQuick
import QtQuick.Controls
import QtQuick.Layouts
import "ReportText.js" as ReportText
import "../goals/GoalText.js" as GoalText

// report.horizon (one horizon): Day N of its length, outcome and checkpoints
// with their reviews, the horizon's adherence per block, then each of its
// goals (ended ones too) with its periods' states per block, the outcome
// tests, and the horizon's past checkpoint reviews last.
ColumnLayout {
    id: view
    objectName: "horizonReport"
    property var win
    property var report: ({})
    property var reviews: []
    readonly property var horizon: report.horizon || ({})
    readonly property var goals: report.goals || []
    readonly property var ownReviews: (reviews || []).filter(r => String(r.horizon_id) === String(view.horizon.id))
    spacing: 12

    component BlockStrip: Flow {
        id: strip
        property var blocks: []
        Layout.fillWidth: true
        spacing: 12
        Repeater {
            model: strip.blocks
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

    ReportSection {
        win: view.win
        RowLayout {
            Layout.fillWidth: true
            spacing: 12
            Label {
                objectName: "horizonReportDay"
                text: ReportText.horizonDayText(view.win, view.horizon)
                textFormat: Text.PlainText
                color: view.win.text
                font.pixelSize: 20
                font.weight: Font.DemiBold
            }
            Label {
                visible: !!view.horizon.block
                text: qsTr("Block %1 of %2 days").arg(view.horizon.block || 0).arg(view.horizon.effective_block_days || view.horizon.block_days || 100)
                textFormat: Text.PlainText
                color: view.win.muted
                font.pixelSize: 14
            }
            Item { Layout.fillWidth: true }
            Label {
                text: view.horizon.start_day ? qsTr("Since %1").arg(view.win.dateLabel(view.horizon.start_day))
                    + (view.horizon.ends_on ? "  ·  " + qsTr("ends %1").arg(view.win.dateLabel(view.horizon.ends_on)) : "") : ""
                textFormat: Text.PlainText
                color: view.win.muted
                font.pixelSize: 13
            }
        }
        Label {
            visible: !!view.horizon.outcome
            Layout.fillWidth: true
            text: qsTr("Outcome: %1").arg(view.horizon.outcome || "")
            textFormat: Text.PlainText
            wrapMode: Text.WordWrap
            color: "#c4c0b8"
            font.pixelSize: 13
        }
        CheckpointTrack {
            objectName: "horizonReportTrack"
            Layout.fillWidth: true
            Layout.topMargin: 4
            win: view.win
            horizon: view.horizon
            checkpoints: view.report.checkpoints || []
        }
        Label {
            visible: (view.report.adherence || []).length > 0
            text: qsTr("Every day, per block")
            color: view.win.muted
            font.pixelSize: 12
        }
        BlockStrip { blocks: view.report.adherence || [] }
    }

    Label {
        visible: view.goals.length === 0
        Layout.fillWidth: true
        text: qsTr("This horizon has no goal yet. Add goals on the Horizons page.")
        textFormat: Text.PlainText
        wrapMode: Text.WordWrap
        color: view.win.muted
    }

    Repeater {
        model: view.goals
        ReportSection {
            id: row
            required property var modelData
            readonly property bool closed: !!modelData.ends_on
            objectName: "horizonReportGoal_" + modelData.id
            win: view.win
            title: GoalText.scopeText(modelData) + (closed ? "  ·  " + qsTr("ended %1").arg(view.win.dateLabel(modelData.ends_on)) : "")
            detail: [GoalText.periodText(modelData, qsTr("Day"), qsTr("Week"), qsTr("Month")),
                     GoalText.kindText(modelData.kind), GoalText.tierText(view.win, modelData)].filter(Boolean).join("  ·  ")
            opacity: closed ? 0.75 : 1
            BlockStrip { blocks: (row.modelData.blocks || []).map(b => Object.assign({ block: b.block }, ReportText.stateShares(b))) }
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
        objectName: "horizonReportTests"
        visible: (view.report.tests || []).length > 0
        win: view.win
        TestList {
            Layout.fillWidth: true
            win: view.win
            tests: view.report.tests || []
        }
    }

    ReportSection {
        objectName: "horizonReportReviews"
        visible: view.ownReviews.length > 0
        win: view.win
        title: qsTr("Checkpoint reviews")
        detail: String(view.ownReviews.length)
        ReviewHistory {
            Layout.fillWidth: true
            win: view.win
            reviews: view.ownReviews
        }
    }
}
