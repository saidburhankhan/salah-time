import QtQuick
import QtQuick.Controls
import QtQuick.Layouts
import "../controls"

// A project's place in the horizon: join it as a long-term goal (type,
// length or open-ended, checkpoint interval, one-line outcome), edit the
// membership, or leave. Projects outside the horizon are tracked as before.
ColumnLayout {
    id: section
    property var win
    property string projectId: ""
    readonly property var clock: backend.horizon.horizon || null
    readonly property var member: {
        backend.horizon
        return projectId !== "" ? backend.membershipFor(projectId) : ({})
    }
    readonly property bool joined: !!member.id
    property bool editing: false
    property bool saving: false
    property bool confirmLeave: false
    property string errorText: ""
    property string kind: "growth"
    property bool openEnded: false
    readonly property var kinds: [
        { id: "growth", name: qsTr("Growth") },
        { id: "maintenance", name: qsTr("Maintenance") },
        { id: "process", name: qsTr("Process") },
        { id: "limit", name: qsTr("Limit") }
    ]
    spacing: 8

    function kindName(id) {
        for (var i = 0; i < kinds.length; i++) if (kinds[i].id === id) return kinds[i].name
        return String(id || "")
    }
    function reset() {
        editing = false
        confirmLeave = false
        errorText = ""
        kind = joined ? String(member.kind) : "growth"
        openEnded = joined ? member.length_days === null || member.length_days === undefined : false
        lengthField.text = joined && !openEnded ? String(member.length_days) : ""
        everyField.text = joined ? String(member.checkpoint_every) : ""
        outcomeField.text = joined ? String(member.outcome || "") : ""
    }
    function submit() {
        errorText = ""
        saving = true
        var fields = {
            kind: kind,
            open: openEnded,
            length_days: openEnded ? "" : lengthField.text,
            checkpoint_every: everyField.text,
            outcome: outcomeField.text
        }
        if (joined) backend.editMembership(projectId, fields)
        else backend.joinHorizon(projectId, fields)
    }
    function summaryText() {
        var parts = [kindName(member.kind)]
        if (member.goal_day > 0)
            parts.push(member.length_days ? qsTr("goal day %1 of %2").arg(member.goal_day).arg(member.length_days)
                                          : qsTr("goal day %1, open-ended").arg(member.goal_day))
        else
            parts.push(member.length_days ? qsTr("%1 days from %2").arg(member.length_days).arg(member.joined_on)
                                          : qsTr("open-ended from %1").arg(member.joined_on))
        // A goal no longer than its interval is checked halfway and at the end.
        parts.push(member.length_days && member.length_days <= member.checkpoint_every
            ? qsTr("checkpoints halfway and at the end")
            : qsTr("checkpoint every %1 days").arg(member.checkpoint_every))
        return parts.join("  ·  ")
    }

    onProjectIdChanged: reset()
    onJoinedChanged: if (!saving) reset()
    Component.onCompleted: {
        backend.loadHorizon()
        reset()
    }
    Connections {
        target: backend
        function onHorizonWriteFinished(kind, ok, message) {
            if ((kind !== "membership" && kind !== "leave") || !section.saving) return
            section.saving = false
            if (ok) section.reset()
            else section.errorText = message
        }
    }

    Label {
        text: qsTr("Horizon")
        color: section.win.muted
        font.pixelSize: 13
    }

    // No horizon yet: it starts in Settings.
    RowLayout {
        visible: !section.clock
        Layout.fillWidth: true
        spacing: 10
        Label {
            Layout.fillWidth: true
            text: qsTr("Set the horizon's start day to make this project a long-term goal.")
            color: section.win.muted
            wrapMode: Text.WordWrap
        }
        AppButton {
            win: section.win
            text: qsTr("Horizon settings")
            onClicked: section.win.openSettings("general")
        }
    }

    // A member: what it is, with edit and leave.
    ColumnLayout {
        visible: !!section.clock && section.joined && !section.editing
        Layout.fillWidth: true
        spacing: 4
        Label {
            objectName: "projectHorizonSummary"
            Layout.fillWidth: true
            text: section.joined ? section.summaryText() : ""
            textFormat: Text.PlainText
            color: section.win.text
            wrapMode: Text.WordWrap
        }
        Label {
            visible: section.joined && !!section.member.outcome
            Layout.fillWidth: true
            text: qsTr("Outcome: %1").arg(String(section.member.outcome || ""))
            textFormat: Text.PlainText
            color: section.win.muted
            wrapMode: Text.WordWrap
        }
        Label {
            visible: section.joined && !!section.member.next_checkpoint
            Layout.fillWidth: true
            text: section.member.next_checkpoint
                ? qsTr("Next checkpoint: goal day %1 on %2 (%3 days)").arg(section.member.next_checkpoint.goal_day)
                    .arg(section.member.next_checkpoint.date).arg(section.member.next_checkpoint.days_left)
                : ""
            textFormat: Text.PlainText
            color: section.win.muted
            font.pixelSize: 12
        }
        RowLayout {
            Layout.topMargin: 4
            spacing: 8
            AppButton {
                objectName: "projectHorizonEdit"
                win: section.win
                text: qsTr("Edit membership")
                onClicked: {
                    section.reset()
                    section.editing = true
                }
            }
            AppButton {
                objectName: "projectHorizonLeave"
                win: section.win
                enabled: !section.saving
                text: section.confirmLeave ? qsTr("Leave from today?") : qsTr("Leave horizon")
                onClicked: {
                    if (!section.confirmLeave) {
                        section.confirmLeave = true
                        return
                    }
                    section.errorText = ""
                    section.saving = true
                    backend.leaveHorizon(section.projectId)
                }
            }
            AppButton {
                visible: section.confirmLeave
                win: section.win
                text: qsTr("Keep")
                onClicked: section.confirmLeave = false
            }
        }
    }

    // Join (or edit): type, length or open-ended, checkpoint interval, outcome.
    ColumnLayout {
        visible: !!section.clock && (!section.joined || section.editing)
        Layout.fillWidth: true
        spacing: 8
        Label {
            visible: !section.joined
            Layout.fillWidth: true
            text: qsTr("Join the horizon to count this project's work toward a long-term goal.")
            color: section.win.muted
            wrapMode: Text.WordWrap
        }
        Flow {
            Layout.fillWidth: true
            spacing: 6
            Repeater {
                model: section.kinds
                ChoiceChip {
                    required property var modelData
                    objectName: "projectHorizonKind_" + modelData.id
                    win: section.win
                    implicitHeight: 32
                    text: modelData.name
                    selected: section.kind === modelData.id
                    onClicked: section.kind = modelData.id
                }
            }
        }
        RowLayout {
            Layout.fillWidth: true
            spacing: 8
            TextField {
                id: lengthField
                objectName: "projectHorizonLength"
                Layout.preferredWidth: 150
                enabled: !section.openEnded
                placeholderText: qsTr("Length (days)")
                inputMethodHints: Qt.ImhDigitsOnly
                validator: IntValidator { bottom: 1; top: 36500 }
            }
            ChoiceChip {
                objectName: "projectHorizonOpen"
                win: section.win
                implicitHeight: 32
                text: (section.openEnded ? "✓ " : "") + qsTr("Open-ended")
                selected: section.openEnded
                onClicked: section.openEnded = !section.openEnded
            }
            TextField {
                id: everyField
                objectName: "projectHorizonEvery"
                Layout.preferredWidth: 230
                placeholderText: qsTr("Checkpoint every (100)")
                inputMethodHints: Qt.ImhDigitsOnly
                validator: IntValidator { bottom: 7; top: 36500 }
            }
        }
        TextField {
            id: outcomeField
            objectName: "projectHorizonOutcome"
            Layout.fillWidth: true
            maximumLength: 200
            placeholderText: qsTr("Outcome at the end, one line (optional)")
        }
        RowLayout {
            spacing: 8
            AppButton {
                objectName: "projectHorizonSubmit"
                win: section.win
                primary: true
                enabled: !section.saving && (section.openEnded || lengthField.text.trim() !== "")
                text: section.joined ? qsTr("Save membership") : qsTr("Join horizon")
                onClicked: section.submit()
            }
            AppButton {
                visible: section.editing
                win: section.win
                text: qsTr("Cancel")
                onClicked: section.reset()
            }
        }
    }

    Label {
        visible: section.errorText !== ""
        Layout.fillWidth: true
        text: section.errorText
        textFormat: Text.PlainText
        color: "#b5574a"
        wrapMode: Text.WordWrap
    }
}
