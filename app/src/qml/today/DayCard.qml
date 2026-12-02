import QtQuick
import QtQuick.Controls
import QtQuick.Layouts
import "../controls"
import "../goals/GoalText.js" as GoalText

// The selected day in the horizon: its colour, Day N, block and streak, the
// nearest goal checkpoint (today), and the day's excuse or an action to
// excuse it (sick / travel / other). Hidden without a horizon.
Card {
    id: dayCard
    objectName: "horizonDayCard"
    property var win
    readonly property var summary: backend.dayHorizon
    readonly property var clock: backend.statusHorizon
    readonly property var excuse: backend.dayExcuse
    readonly property bool hasHorizon: !!summary.day || !!clock.id
    readonly property bool started: summary.day !== undefined && summary.day !== null
    readonly property bool excused: !!excuse.day
    readonly property bool isToday: backend.selectedDay === backend.todayDay
    readonly property var checkpoint: clock.next_checkpoint || null
    property bool choosing: false
    property bool saving: false
    property string errorText: ""

    visible: hasHorizon
    implicitHeight: visible ? body.implicitHeight + 36 : 0

    function reasonText(reason) {
        return reason === "sick" ? qsTr("Sick") : reason === "travel" ? qsTr("Travel") : qsTr("Other")
    }
    function colourText() {
        if (excused) return qsTr("Excused · %1").arg(reasonText(excuse.reason))
        var colour = summary.colour
        if (!colour) return qsTr("No day goal scored")
        var text = GoalText.stateText(colour)
        return summary.over ? qsTr("%1 · over a ceiling").arg(text) : text
    }
    function tint() {
        if (excused || !summary.colour) return win.muted
        return GoalText.stateTint(summary.colour === "green" && summary.over ? "over" : summary.colour, win.muted)
    }
    function excuseAs(reason) {
        errorText = ""
        saving = true
        backend.excuseDay(backend.selectedDay, reason, noteField.text)
    }

    onExcusedChanged: choosing = false
    Connections {
        target: backend
        function onHorizonWriteFinished(kind, ok, message) {
            if (kind !== "excuse" || !dayCard.saving) return
            dayCard.saving = false
            dayCard.errorText = ok ? "" : message
            if (ok) {
                dayCard.choosing = false
                noteField.text = ""
            }
        }
        function onSelectedDayChanged() {
            dayCard.choosing = false
            dayCard.errorText = ""
        }
    }

    ColumnLayout {
        id: body
        anchors.left: parent.left
        anchors.right: parent.right
        anchors.top: parent.top
        anchors.margins: 18
        spacing: 8

        // Before Day 1 the card only counts down.
        Label {
            visible: !dayCard.started
            Layout.fillWidth: true
            text: dayCard.clock.starts_in !== undefined && dayCard.clock.starts_in !== null
                ? (dayCard.clock.starts_in === 1 ? qsTr("The horizon starts tomorrow")
                    : qsTr("The horizon starts in %1 days").arg(dayCard.clock.starts_in))
                : qsTr("Before the horizon")
            textFormat: Text.PlainText
            color: dayCard.win.muted
            wrapMode: Text.WordWrap
        }

        RowLayout {
            visible: dayCard.started
            Layout.fillWidth: true
            spacing: 10
            Rectangle {
                objectName: "horizonDayDot"
                width: 14
                height: 14
                radius: 7
                color: dayCard.excused || dayCard.summary.colour ? dayCard.tint() : "transparent"
                border.width: dayCard.excused || dayCard.summary.colour ? 0 : 1
                border.color: dayCard.win.muted
            }
            Label {
                text: qsTr("Day %1").arg(dayCard.summary.day || 0)
                textFormat: Text.PlainText
                color: dayCard.win.text
                font.pixelSize: 18
                font.weight: Font.DemiBold
            }
            Item { Layout.fillWidth: true }
            Label {
                text: qsTr("Block %1").arg(dayCard.summary.block || 0)
                textFormat: Text.PlainText
                color: dayCard.win.muted
                font.family: dayCard.win.mono
            }
        }
        Label {
            visible: dayCard.started
            Layout.fillWidth: true
            text: dayCard.colourText()
            textFormat: Text.PlainText
            color: dayCard.excused || !dayCard.summary.colour ? dayCard.win.muted : dayCard.tint()
            wrapMode: Text.WordWrap
        }
        Label {
            visible: dayCard.started
            Layout.fillWidth: true
            text: dayCard.summary.streak === 1 ? qsTr("Streak 1 day") : qsTr("Streak %1 days").arg(dayCard.summary.streak || 0)
            textFormat: Text.PlainText
            color: dayCard.win.text
        }
        Label {
            visible: dayCard.started && dayCard.isToday && !!dayCard.checkpoint
            Layout.fillWidth: true
            text: !dayCard.checkpoint ? ""
                : dayCard.checkpoint.days_left === 0
                    ? qsTr("%1 checkpoint today (goal day %2)").arg(dayCard.checkpoint.project.name).arg(dayCard.checkpoint.goal_day)
                    : qsTr("%1 checkpoint in %2 days (goal day %3)").arg(dayCard.checkpoint.project.name)
                        .arg(dayCard.checkpoint.days_left).arg(dayCard.checkpoint.goal_day)
            textFormat: Text.PlainText
            color: dayCard.win.muted
            font.pixelSize: 12
            wrapMode: Text.WordWrap
        }
        // Goal checkpoints wait for the checkpoint review.
        RowLayout {
            objectName: "horizonCheckpointDue"
            visible: dayCard.started && dayCard.isToday && Number(dayCard.clock.checkpoints_due || 0) > 0
            Layout.fillWidth: true
            spacing: 8
            Rectangle {
                width: 8
                height: 8
                radius: 2
                color: "#c49a45"
            }
            Label {
                Layout.fillWidth: true
                text: qsTr("Checkpoint review due")
                textFormat: Text.PlainText
                color: "#c49a45"
                font.pixelSize: 13
            }
            AppButton {
                objectName: "horizonCheckpointOpen"
                win: dayCard.win
                implicitHeight: 32
                primary: true
                text: qsTr("Review")
                onClicked: dayCard.win.showPage("checkpoint")
            }
        }
        Label {
            visible: dayCard.excused && !!dayCard.excuse.note
            Layout.fillWidth: true
            text: String(dayCard.excuse.note || "")
            textFormat: Text.PlainText
            color: dayCard.win.muted
            font.pixelSize: 12
            wrapMode: Text.WordWrap
        }

        // One action on the day: excuse it, or undo the excuse.
        RowLayout {
            visible: dayCard.started && !dayCard.choosing
            Layout.fillWidth: true
            Item { Layout.fillWidth: true }
            AppButton {
                objectName: dayCard.excused ? "horizonUnexcuse" : "horizonExcuse"
                win: dayCard.win
                enabled: !dayCard.saving
                text: dayCard.excused ? qsTr("Undo excuse") : qsTr("Excuse day")
                onClicked: {
                    if (dayCard.excused) {
                        dayCard.errorText = ""
                        dayCard.saving = true
                        backend.unexcuseDay(backend.selectedDay)
                    } else {
                        dayCard.choosing = true
                    }
                }
            }
        }
        ColumnLayout {
            visible: dayCard.choosing
            Layout.fillWidth: true
            spacing: 6
            Label {
                Layout.fillWidth: true
                text: qsTr("Neutral for day goals; keeps the streak.")
                color: dayCard.win.muted
                font.pixelSize: 12
                wrapMode: Text.WordWrap
            }
            TextField {
                id: noteField
                objectName: "horizonExcuseNote"
                Layout.fillWidth: true
                placeholderText: qsTr("Note (optional)")
                maximumLength: 500
            }
            Flow {
                Layout.fillWidth: true
                spacing: 6
                Repeater {
                    model: ["sick", "travel", "other"]
                    ChoiceChip {
                        required property string modelData
                        objectName: "horizonReason_" + modelData
                        win: dayCard.win
                        implicitHeight: 32
                        enabled: !dayCard.saving
                        text: dayCard.reasonText(modelData)
                        onClicked: dayCard.excuseAs(modelData)
                    }
                }
                AppButton {
                    win: dayCard.win
                    implicitHeight: 32
                    text: qsTr("Cancel")
                    onClicked: dayCard.choosing = false
                }
            }
        }
        Label {
            visible: dayCard.errorText !== ""
            Layout.fillWidth: true
            text: dayCard.errorText
            textFormat: Text.PlainText
            color: "#b5574a"
            wrapMode: Text.WordWrap
        }
    }
}
