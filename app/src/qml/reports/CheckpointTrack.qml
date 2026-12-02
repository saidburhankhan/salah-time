import QtQuick
import QtQuick.Controls
import QtQuick.Layouts
import "ReportText.js" as ReportText

// A goal's checkpoints on one line: a track from goal day 1 to its length
// (or to the last listed checkpoint when open-ended) with today's goal day,
// a marker per checkpoint and, below, each checkpoint's date and decision.
ColumnLayout {
    id: track
    property var win
    property var goal: ({})
    readonly property var checkpoints: goal.checkpoints || []
    readonly property int today: Number(goal.goal_day || 0)
    readonly property real span: Math.max(1, Number(goal.length_days || 0),
        checkpoints.length ? Number(checkpoints[checkpoints.length - 1].goal_day) : 0, today)
    // Labels: every reached or decided checkpoint, the next two ahead and
    // the final one; the track still marks all of them.
    readonly property var labelled: {
        var ahead = 0
        return checkpoints.filter(function(cp) {
            if (cp.decision || Number(cp.goal_day) <= today || cp.final) return true
            return ahead++ < 2
        })
    }
    spacing: 6

    // decided; passed (undecided, but a later one was decided); reached
    // (due, waiting for the review); ahead.
    function cpState(cp) {
        if (cp.decision) return "decided"
        if (checkpoints.some(c => c.decision && Number(c.goal_day) > Number(cp.goal_day))) return "passed"
        return Number(cp.goal_day) <= track.today ? "reached" : "ahead"
    }
    function tint(cp) {
        var s = cpState(cp)
        return s === "decided" ? "#6c9a64" : s === "reached" ? "#c49a45" : track.win.muted
    }

    Item {
        Layout.fillWidth: true
        implicitHeight: 16
        Rectangle {
            anchors.verticalCenter: parent.verticalCenter
            width: parent.width
            height: 2
            color: track.win.border
        }
        Rectangle {
            anchors.verticalCenter: parent.verticalCenter
            width: parent.width * Math.min(1, track.today / track.span)
            height: 2
            color: track.win.selectedBorder
        }
        Repeater {
            model: track.checkpoints
            Rectangle {
                required property var modelData
                x: parent.width * Number(modelData.goal_day) / track.span - width / 2
                anchors.verticalCenter: parent.verticalCenter
                width: modelData.final ? 12 : 10
                height: width
                radius: modelData.final ? 2 : width / 2
                color: track.cpState(modelData) === "ahead" || track.cpState(modelData) === "passed" ? track.win.panel : track.tint(modelData)
                border.width: 1
                border.color: track.tint(modelData)
            }
        }
        Rectangle {
            visible: track.today > 0
            x: parent.width * Math.min(1, track.today / track.span) - 1
            width: 2
            height: parent.height
            color: track.win.text
        }
    }
    Flow {
        Layout.fillWidth: true
        spacing: 14
        Repeater {
            model: track.labelled
            Label {
                required property var modelData
                text: qsTr("Day %1").arg(modelData.goal_day) + (modelData.final ? " " + qsTr("(final)") : "")
                    + " · " + track.win.shortDate(modelData.date)
                    + (modelData.decision ? " · " + ReportText.decisionText(modelData.decision)
                        : track.cpState(modelData) === "reached" ? " · " + qsTr("due")
                        : track.cpState(modelData) === "passed" ? " · " + qsTr("passed") : "")
                textFormat: Text.PlainText
                color: track.tint(modelData)
                font.pixelSize: 12
            }
        }
    }
}
