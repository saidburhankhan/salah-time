import QtQuick
import QtQuick.Controls
import QtQuick.Layouts
import "GoalText.js" as GoalText

// A goal's history as a small table: one row per period with the value, the
// tier that period had, and its state. Periods that reached the target (green
// or over) are counted, so a short history reads as a count rather than a
// rate; paused periods are left out of the count and the streak.
ColumnLayout {
    id: history
    objectName: "goalHistory"
    property var win
    property var goal: ({})
    property var rows: []
    readonly property var scored: rows.filter(row => GoalText.state(null, row) !== "paused")
    readonly property int metCount: scored.filter(row => GoalText.reached(GoalText.state(null, row))).length
    readonly property int pausedCount: rows.length - scored.length
    readonly property int streak: {
        var latest = scored.slice().sort((a, b) => String(b.from).localeCompare(String(a.from)))
        var count = 0
        for (var period of latest) {
            if (!GoalText.reached(GoalText.state(null, period))) break
            ++count
        }
        return count
    }
    spacing: 4

    function periodText(row) {
        return row.from === row.to ? history.win.shortDate(row.from)
            : history.win.shortDate(row.from) + " – " + history.win.shortDate(row.to)
    }

    Label {
        objectName: "goalHistorySummary"
        Layout.fillWidth: true
        text: rows.length === 0 ? qsTr("No finished or current periods yet.")
            : history.scored.length ? qsTr("Met in %1 of %2 periods").arg(history.metCount).arg(history.scored.length)
            : qsTr("No scored periods.")
        color: history.win.muted
        font.pixelSize: 12
    }
    Label {
        objectName: "goalHistoryPauseSummary"
        visible: history.pausedCount > 0
        Layout.fillWidth: true
        text: (history.pausedCount === 1 ? qsTr("1 paused period") : qsTr("%1 paused periods").arg(history.pausedCount))
            + (history.scored.length ? "  ·  " + qsTr("%1-period streak").arg(history.streak) : "")
        textFormat: Text.PlainText
        color: history.win.muted
        font.pixelSize: 12
    }
    RowLayout {
        visible: history.rows.length > 0
        Layout.fillWidth: true
        spacing: 8
        Repeater {
            model: [qsTr("Period"), qsTr("Value"), qsTr("Target"), qsTr("State")]
            Label {
                required property string modelData
                required property int index
                Layout.fillWidth: index === 0
                Layout.preferredWidth: index === 0 ? -1 : (index === 3 ? 70 : index === 2 ? 120 : 96)
                horizontalAlignment: index === 0 ? Text.AlignLeft : Text.AlignRight
                text: modelData
                color: history.win.muted
                font.pixelSize: 11
            }
        }
    }
    Repeater {
        model: history.rows
        ColumnLayout {
            id: periodRow
            required property var modelData
            required property int index
            objectName: "goalHistoryRow_" + index
            readonly property string rowState: GoalText.state(null, modelData)
            readonly property bool paused: rowState === "paused"
            Layout.fillWidth: true
            spacing: 1
            RowLayout {
                Layout.fillWidth: true
                spacing: 8
                Label {
                    Layout.fillWidth: true
                    text: history.periodText(modelData)
                    textFormat: Text.PlainText
                    color: paused ? history.win.muted : history.win.text
                    font.pixelSize: 12
                    elide: Text.ElideRight
                }
                Label {
                    Layout.preferredWidth: 96
                    horizontalAlignment: Text.AlignRight
                    objectName: "goalHistoryValue"
                    text: GoalText.progressAmount(history.win, history.goal, modelData)
                    textFormat: Text.PlainText
                    color: paused ? history.win.muted : history.win.text
                    font.family: history.win.mono
                    font.pixelSize: 12
                }
                Label {
                    Layout.preferredWidth: 120
                    horizontalAlignment: Text.AlignRight
                    text: GoalText.amount(history.win, history.goal, modelData.target)
                        + (modelData.ceiling !== null && modelData.ceiling !== undefined
                           ? " – " + GoalText.amount(history.win, history.goal, modelData.ceiling) : "")
                    textFormat: Text.PlainText
                    color: history.win.muted
                    font.family: history.win.mono
                    font.pixelSize: 12
                }
                Label {
                    Layout.preferredWidth: 70
                    horizontalAlignment: Text.AlignRight
                    text: GoalText.stateText(rowState)
                    textFormat: Text.PlainText
                    color: history.win.stateTint(rowState, history.win.muted)
                    font.pixelSize: 12
                }
            }
            // A period whose scope differs from the goal's current one
            // (goals.history sends `scope` only then, without a Counts text).
            Label {
                objectName: "goalHistoryScope"
                visible: !!periodRow.modelData.scope
                Layout.fillWidth: true
                text: periodRow.modelData.counts_text ? String(periodRow.modelData.counts_text) : qsTr("Counted other work then")
                textFormat: Text.PlainText
                elide: Text.ElideRight
                color: history.win.muted
                font.pixelSize: 11
            }
        }
    }
}
