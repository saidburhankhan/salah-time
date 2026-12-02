import QtQuick
import QtQuick.Controls
import QtQuick.Layouts
import "ReportText.js" as ReportText

// Past checkpoint reviews, newest first: the day, focus project, note and
// each goal's decision.
ColumnLayout {
    id: history
    property var win
    property var reviews: []
    spacing: 10
    Repeater {
        model: history.reviews
        ColumnLayout {
            id: review
            required property var modelData
            Layout.fillWidth: true
            spacing: 3
            RowLayout {
                Layout.fillWidth: true
                spacing: 10
                Label {
                    text: history.win.dateLabel(review.modelData.day)
                    textFormat: Text.PlainText
                    color: history.win.text
                    font.pixelSize: 13
                    font.weight: Font.DemiBold
                }
                Label {
                    Layout.fillWidth: true
                    visible: !!review.modelData.focus_project
                    text: review.modelData.focus_project ? qsTr("Focus: %1").arg(review.modelData.focus_project.name) : ""
                    textFormat: Text.PlainText
                    color: history.win.muted
                    font.pixelSize: 12
                }
            }
            Repeater {
                model: review.modelData.decisions || []
                Label {
                    required property var modelData
                    Layout.fillWidth: true
                    text: modelData.project.name + "  ·  " + qsTr("goal day %1").arg(modelData.checkpoint)
                        + (modelData.final ? " " + qsTr("(final)") : "") + "  ·  " + ReportText.decisionText(modelData.decision)
                        + (modelData.note ? "  —  " + modelData.note : "")
                    textFormat: Text.PlainText
                    wrapMode: Text.WordWrap
                    color: history.win.text
                    font.pixelSize: 12
                }
            }
            Label {
                visible: !!review.modelData.note
                Layout.fillWidth: true
                text: String(review.modelData.note || "")
                textFormat: Text.PlainText
                wrapMode: Text.WordWrap
                color: history.win.muted
                font.pixelSize: 12
            }
        }
    }
}
