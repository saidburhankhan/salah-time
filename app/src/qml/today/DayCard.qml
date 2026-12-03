import QtQuick
import QtQuick.Controls
import QtQuick.Layouts
import "../controls"
import "../goals/GoalText.js" as GoalText

// The selected day across the horizons: its colour and streak, each
// horizon's Day N (up to three, then "+n"), and today the nearest checkpoint
// and a link to a due checkpoint review. Hidden without a live horizon.
Card {
    id: dayCard
    objectName: "horizonDayCard"
    property var win
    readonly property var summary: backend.dayHorizon
    readonly property var clock: backend.statusHorizon
    readonly property var horizons: summary.horizons || []
    readonly property var shown: horizons.slice(0, 3)
    readonly property bool started: horizons.some(h => h.day !== null && h.day !== undefined)
    readonly property bool isToday: backend.selectedDay === backend.todayDay
    readonly property var checkpoint: clock.next_checkpoint || null

    visible: horizons.length > 0
    implicitHeight: visible ? body.implicitHeight + 36 : 0

    function colourText() {
        var colour = summary.colour
        if (!started) return qsTr("Before every horizon's Day 1")
        if (!colour) return qsTr("No day goal scored")
        var text = GoalText.stateText(colour)
        return summary.over ? qsTr("%1 · over a ceiling").arg(text) : text
    }
    function tint() {
        if (!summary.colour) return win.muted
        return win.dayTint(summary.colour, summary.over, win.muted)
    }
    function dayText(h) {
        if (h.day === null || h.day === undefined)
            return h.starts_in === 1 ? qsTr("starts tomorrow") : qsTr("starts in %1 d").arg(h.starts_in || 0)
        const day = h.length_days ? qsTr("Day %1 / %2").arg(h.day).arg(h.length_days) : qsTr("Day %1 / ∞").arg(h.day)
        return h.final_review_due ? day + "  ·  " + qsTr("final review due") : day
    }

    ColumnLayout {
        id: body
        anchors.left: parent.left
        anchors.right: parent.right
        anchors.top: parent.top
        anchors.margins: 18
        spacing: 6

        RowLayout {
            Layout.fillWidth: true
            spacing: 10
            Rectangle {
                objectName: "horizonDayDot"
                width: 14
                height: 14
                radius: 7
                color: dayCard.summary.colour ? dayCard.tint() : "transparent"
                border.width: dayCard.summary.colour ? 0 : 1
                border.color: dayCard.win.muted
            }
            Label {
                Layout.fillWidth: true
                text: dayCard.colourText()
                textFormat: Text.PlainText
                elide: Text.ElideRight
                color: dayCard.summary.colour ? dayCard.tint() : dayCard.win.muted
                font.pixelSize: 15
                font.weight: Font.DemiBold
            }
            Label {
                objectName: "horizonStreak"
                visible: dayCard.started
                text: dayCard.summary.streak === 1 ? qsTr("Streak 1 day") : qsTr("Streak %1 days").arg(dayCard.summary.streak || 0)
                textFormat: Text.PlainText
                color: dayCard.win.text
                font.pixelSize: 13
            }
        }

        // Each horizon's Day N, compact.
        Repeater {
            model: dayCard.shown
            RowLayout {
                required property var modelData
                objectName: "horizonDayLine_" + modelData.id
                Layout.fillWidth: true
                spacing: 8
                Label {
                    Layout.fillWidth: true
                    text: String(modelData.name || "")
                    textFormat: Text.PlainText
                    elide: Text.ElideRight
                    color: "#c4c0b8"
                    font.pixelSize: 13
                }
                Label {
                    text: dayCard.dayText(modelData)
                    textFormat: Text.PlainText
                    color: modelData.day ? dayCard.win.text : dayCard.win.muted
                    font.pixelSize: 13
                    font.family: dayCard.win.mono
                }
            }
        }
        Label {
            objectName: "horizonDayMore"
            visible: dayCard.horizons.length > 3
            text: qsTr("+%1 more").arg(dayCard.horizons.length - 3)
            textFormat: Text.PlainText
            color: dayCard.win.muted
            font.pixelSize: 12
        }

        Label {
            objectName: "horizonNextCheckpoint"
            visible: dayCard.isToday && !!dayCard.checkpoint
            Layout.fillWidth: true
            text: !dayCard.checkpoint ? ""
                : dayCard.checkpoint.days_left === 0
                    ? qsTr("%1: checkpoint %2 today").arg(dayCard.checkpoint.horizon_name).arg(dayCard.checkpoint.checkpoint)
                    : qsTr("%1: checkpoint %2 in %3 d").arg(dayCard.checkpoint.horizon_name)
                        .arg(dayCard.checkpoint.checkpoint).arg(dayCard.checkpoint.days_left)
            textFormat: Text.PlainText
            color: dayCard.win.muted
            font.pixelSize: 12
            wrapMode: Text.WordWrap
        }
        // Checkpoints wait for their review.
        RowLayout {
            objectName: "horizonCheckpointDue"
            visible: dayCard.isToday && Number(dayCard.clock.checkpoints_due || 0) > 0
            Layout.fillWidth: true
            spacing: 8
            Rectangle {
                width: 8
                height: 8
                radius: 2
                color: dayCard.win.accentColor
            }
            Label {
                Layout.fillWidth: true
                text: Number(dayCard.clock.checkpoints_due) === 1 ? qsTr("Checkpoint review due")
                    : qsTr("%1 checkpoint reviews due").arg(dayCard.clock.checkpoints_due)
                textFormat: Text.PlainText
                wrapMode: Text.WordWrap
                color: dayCard.win.attentionText
                font.pixelSize: 13
            }
            AppButton {
                objectName: "horizonCheckpointOpen"
                win: dayCard.win
                compact: true
                role: "primary"
                text: qsTr("Review checkpoint")
                onClicked: dayCard.win.showPage("checkpoint")
            }
        }
    }
}
