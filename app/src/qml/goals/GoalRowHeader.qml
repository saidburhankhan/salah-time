import QtQuick
import QtQuick.Controls
import QtQuick.Layouts
import "../controls"
import "GoalText.js" as GoalText

// A goal row's title line: what it measures, its marks, value and Edit.
RowLayout {
    id: header
    required property var row
    Layout.fillWidth: true
    spacing: 10
    ColumnLayout {
        Layout.fillWidth: true
        spacing: 2
        Label {
            objectName: "goalTitle"
            Layout.fillWidth: true
            text: row.scopeText !== "" ? row.scopeText : GoalText.metricName(row.win, row.goal)
            textFormat: Text.PlainText
            color: row.win.text
            font.pixelSize: 14
            elide: Text.ElideRight
        }
        Label {
            objectName: "goalSubtitle"
            Layout.fillWidth: true
            text: (row.showHorizon && row.goal.horizon_name ? String(row.goal.horizon_name) + "  ·  " : "")
                + (row.goal.kind ? GoalText.kindText(row.goal.kind) + "  ·  " : "")
                + (row.scopeText !== "" ? GoalText.metricName(row.win, row.goal) + "  ·  " : "")
                + GoalText.periodText(row.goal, qsTr("Day"), qsTr("Week"), qsTr("Month")) + "  ·  "
                + GoalText.tierText(row.win, row.goal)
            textFormat: Text.PlainText
            color: row.win.muted
            font.family: row.win.mono
            font.pixelSize: 11
            elide: Text.ElideRight
        }
    }
    // Empty Counts after its last project left the horizon: it
    // counts nothing until Edit gives it Counts.
    Label {
        objectName: "goalNeedsCounts"
        visible: row.needsCounts
        text: qsTr("Needs Counts")
        textFormat: Text.PlainText
        color: row.win.attentionText
        font.pixelSize: 11
        leftPadding: 6
        rightPadding: 6
        topPadding: 2
        bottomPadding: 2
        background: Rectangle {
            radius: 4
            color: row.win.attentionFill
            border.color: row.win.attentionBorder
        }
    }
    Label {
        objectName: "goalShared"
        visible: GoalText.shared(row.goal)
        text: qsTr("shared")
        textFormat: Text.PlainText
        color: row.win.muted
        font.pixelSize: 11
        leftPadding: 6
        rightPadding: 6
        topPadding: 2
        bottomPadding: 2
        background: Rectangle {
            radius: 4
            color: "transparent"
            border.color: row.win.border
        }
    }
    Label {
        objectName: "goalMet"
        visible: row.met
        text: row.goalState === "over" ? "▲" : "✓"
        color: row.win.stateTint(row.goalState, row.win.muted)
        font.pixelSize: 16
    }
    Label {
        objectName: "goalValue"
        text: GoalText.progressAmount(row.win, row.goal, row.progress)
        textFormat: Text.PlainText
        color: row.win.text
        font.family: row.win.mono
        font.pixelSize: 13
    }
    AppButton {
        objectName: "goalEditButton"
        visible: row.showActions && !row.editing && !row.ended
        win: row.win
        compact: true
        text: qsTr("Edit")
        onClicked: row.startEdit()
    }
}
