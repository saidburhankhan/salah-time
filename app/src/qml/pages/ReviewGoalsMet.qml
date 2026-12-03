import QtQuick
import QtQuick.Controls
import QtQuick.Layouts
import "../controls"
import "../statistics"
import "../goals/GoalText.js" as GoalText

// The goals met in the week.
Pane {
    id: met
    required property var page
    component SectionTitle: ReviewSectionTitle { win: met.page.win }
    Layout.fillWidth: true
    padding: 18
    background: Card { win: page.win }
    contentItem: ColumnLayout {
        spacing: 8
        SectionTitle {
            objectName: "reviewGoalsTitle"
            text: qsTr("Goals met") + "  ·  " + page.goalsMetCount
                + (page.goalsMet.length < page.goalsMetCount
                    ? "  ·  " + qsTr("%1 shown").arg(page.goalsMet.length) : "")
        }
        Repeater {
            model: page.goalsMet
            RowLayout {
                id: met
                required property var modelData
                Layout.fillWidth: true
                spacing: 12
                Label {
                    Layout.fillWidth: true
                    text: (met.modelData.horizon_name ? String(met.modelData.horizon_name) + "  ·  " : "")
                        + String(met.modelData.counts_text || "") + "  ·  " + GoalText.metricName(page.win, met.modelData)
                    textFormat: Text.PlainText
                    elide: Text.ElideRight
                    color: page.win.text
                    font.pixelSize: 13
                }
                Label {
                    text: met.modelData.period === "day" ? page.win.shortDate(met.modelData.progress.from)
                        : GoalText.periodText(met.modelData, "", qsTr("Week"), qsTr("Month"))
                    textFormat: Text.PlainText
                    color: page.win.muted
                    font.pixelSize: 13
                }
                Label {
                    Layout.preferredWidth: 150
                    horizontalAlignment: Text.AlignRight
                    text: GoalText.amount(page.win, met.modelData, met.modelData.progress.value)
                        + " / " + GoalText.amount(page.win, met.modelData, met.modelData.target)
                    textFormat: Text.PlainText
                    // green, or the muted blue of a period over its ceiling
                    color: page.win.stateTint(GoalText.state(met.modelData), page.win.text)
                    font.pixelSize: 13
                    font.features: { "tnum": 1 }
                }
            }
        }
        Label {
            visible: page.goalsMet.length === 0
            text: page.goalsMetCount ? qsTr("No goal details available.") : qsTr("No goals met this week.")
            color: page.win.muted
            font.pixelSize: 13
        }
    }
}
