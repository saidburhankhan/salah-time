import QtQuick
import QtQuick.Controls
import QtQuick.Layouts
import "../controls"
import "../reports"
import "../reports/ReportText.js" as ReportText
import "../goals/GoalText.js" as GoalText

// The horizon and its checkpoint: day, outcome, adherence since the last one.
ReportSection {
    id: summary
    required property var page
    objectName: "checkpointHorizon"
    visible: page.due
    win: page.win
    title: page.due ? String(page.current.horizon.name || "") : ""
    detail: page.due ? ReportText.horizonDayText(page.win, page.current.horizon) : ""
    Label {
        Layout.fillWidth: true
        text: !page.due ? ""
            : (page.current.final ? qsTr("Final checkpoint: Day %1 · %2") : qsTr("Checkpoint: Day %1 · %2"))
                .arg(page.current.checkpoint).arg(page.win.dateLabel(page.current.date))
                + ((page.current.passed || []).length
                    ? "  ·  " + qsTr("also passes Day %1").arg(page.current.passed.join(", ")) : "")
        textFormat: Text.PlainText
        wrapMode: Text.WordWrap
        color: page.due && page.current.final ? page.win.attentionText : page.win.text
        font.pixelSize: 15
        font.weight: Font.DemiBold
    }
    Label {
        visible: page.due && !!page.current.horizon.outcome
        Layout.fillWidth: true
        text: page.due ? qsTr("Outcome: %1").arg(page.current.horizon.outcome || "") : ""
        textFormat: Text.PlainText
        wrapMode: Text.WordWrap
        color: "#c4c0b8"
        font.pixelSize: 13
    }
    RowLayout {
        Layout.fillWidth: true
        spacing: 12
        Label {
            text: page.due ? qsTr("Since %1").arg(page.win.dateLabel(page.current.since)) : ""
            textFormat: Text.PlainText
            color: page.win.muted
            font.pixelSize: 12
        }
        AdherenceBar {
            Layout.fillWidth: true
            win: page.win
            adherence: page.due ? (page.current.adherence || ({})) : ({})
            implicitHeight: 10
        }
        Label {
            text: page.due && page.current.adherence && page.current.adherence.scored
                ? qsTr("%1 green").arg(ReportText.percent(page.current.adherence.green_percent))
                    + " · " + qsTr("%1 red").arg(ReportText.percent(page.current.adherence.red_percent))
                : qsTr("No scored days")
            textFormat: Text.PlainText
            color: page.win.text
            font.pixelSize: 12
            font.features: { "tnum": 1 }
        }
    }
    Label {
        visible: page.due && (!!page.current.last_review || !!page.current.focus)
        Layout.fillWidth: true
        text: !page.due ? "" : [page.current.last_review
                ? qsTr("Last review %1 (checkpoint %2)").arg(page.win.dateLabel(page.current.last_review.day)).arg(page.current.last_review.checkpoint) : "",
               page.current.focus ? qsTr("Focus: %1").arg(page.current.focus.name) : ""].filter(Boolean).join("  ·  ")
        textFormat: Text.PlainText
        color: page.win.muted
        font.pixelSize: 12
    }
}
