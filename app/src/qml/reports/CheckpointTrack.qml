import QtQuick
import QtQuick.Controls
import QtQuick.Layouts
import "ReportText.js" as ReportText

// A horizon's checkpoints on one line: a track from Day 1 to its length (or
// to the last listed checkpoint when open-ended) with today's Day N, a marker
// per checkpoint and, below, each checkpoint's date and review.
// `checkpoints` are CheckpointViews {checkpoint, date, final, scheduled,
// review_id, horizon_decision}.
ColumnLayout {
    id: track
    property var win
    property var horizon: ({})
    property var checkpoints: []
    readonly property int today: Number(horizon.day || 0)
    readonly property real span: Math.max(1, Number(horizon.length_days || 0),
        checkpoints.length ? Number(checkpoints[checkpoints.length - 1].checkpoint) : 0, today)
    // Labels: every reached or decided checkpoint, the next two ahead and
    // the final one; the track still marks all of them.
    readonly property var labelled: {
        var ahead = 0
        return checkpoints.filter(function(cp) {
            if (cp.review_id || Number(cp.checkpoint) <= today || cp.final) return true
            return ahead++ < 2
        })
    }
    spacing: 6

    // reviewed; passed (unreviewed, but a later one was reviewed); reached
    // (due, waiting for the review); ahead.
    function cpState(cp) {
        if (cp.review_id) return "decided"
        if (checkpoints.some(c => c.review_id && Number(c.checkpoint) > Number(cp.checkpoint))) return "passed"
        return Number(cp.checkpoint) <= track.today && !horizon.ended_on ? "reached" : "ahead"
    }
    function tint(cp) {
        var s = cpState(cp)
        return s === "decided" ? track.win.stateGreen : s === "reached" ? track.win.stateYellow : track.win.muted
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
                x: parent.width * Number(modelData.checkpoint) / track.span - width / 2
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
                text: qsTr("Day %1").arg(modelData.checkpoint) + (modelData.final ? " " + qsTr("(final)") : "")
                    + " · " + track.win.dateLabel(modelData.date)
                    + (modelData.review_id ? " · " + (modelData.horizon_decision ? ReportText.decisionText(modelData.horizon_decision) : qsTr("reviewed"))
                        : track.cpState(modelData) === "reached" ? " · " + qsTr("due")
                        : track.cpState(modelData) === "passed" ? " · " + qsTr("passed") : "")
                textFormat: Text.PlainText
                color: track.tint(modelData)
                font.pixelSize: 12
            }
        }
    }
}
