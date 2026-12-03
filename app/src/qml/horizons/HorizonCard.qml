import QtQuick
import QtQuick.Controls
import QtQuick.Layouts
import "../controls"
import "../reports"
import "../reports/ReportText.js" as ReportText

// One horizon on the Horizons page: where it stands (Day N of its length,
// or when it starts), its outcome and next checkpoint, links to its reports
// and to a due checkpoint review, its attached projects (each editable) and
// an attach form; then Edit, move up / down, End or Reopen, and Delete.
Pane {
    id: card
    property var win
    property var horizon: ({})
    property var detail: ({})
    property bool first: false
    property bool last: false
    readonly property string horizonId: String(horizon.id || "")
    readonly property bool ended: !!horizon.ended_on
    readonly property bool started: horizon.day !== null && horizon.day !== undefined
    readonly property int due: Number(horizon.checkpoints_due || 0)
    readonly property var members: detail.members || []
    readonly property var openMembers: members.filter(m => m.left_on === null || m.left_on === undefined)
    readonly property var leftMembers: members.filter(m => m.left_on !== null && m.left_on !== undefined)
    property bool editing: false
    property bool attaching: false
    property bool showLeft: false
    property bool busy: false
    property string errorText: ""
    // The attach form.
    property string attachProjectId: ""
    property string attachKind: "growth"
    readonly property var kinds: [
        { id: "growth", name: qsTr("Growth") }, { id: "maintenance", name: qsTr("Maintenance") },
        { id: "process", name: qsTr("Process") }, { id: "limit", name: qsTr("Limit") }
    ]
    // Projects that can join: live, not archived, without an open span here.
    readonly property var attachChoices: (backend.projects || []).filter(function(p) {
        return !p.archived && !card.openMembers.some(m => String(m.project_id) === String(p.id))
    })
    objectName: "horizonCard_" + horizonId
    Layout.fillWidth: true
    padding: 18
    background: Card { win: card.win }

    function startAttach() {
        attachProjectId = attachChoices.length ? String(attachChoices[0].id) : ""
        attachKind = "growth"
        joinedField.text = ""
        errorText = ""
        attaching = true
    }
    function attach() {
        if (!attachProjectId) return
        errorText = ""
        busy = true
        backend.attachProject(horizonId, attachProjectId, attachKind, joinedField.empty ? "" : joinedField.day)
    }
    function settingsText() {
        var h = horizon
        var parts = [qsTr("From %1").arg(win.dateLabel(h.start_day))]
        if (h.ends_on) parts.push(qsTr("to %1").arg(win.dateLabel(h.ends_on)))
        parts.push(h.length_days && h.length_days <= h.checkpoint_every
            ? qsTr("checkpoints halfway and at the end")
            : qsTr("checkpoint every %1 d").arg(h.checkpoint_every))
        var size = Number(h.effective_block_days || h.block_days)
        parts.push(h.length_days && size >= h.length_days
            ? qsTr("1 block of %1 d").arg(size)
            : qsTr("blocks of %1 d").arg(size))
        return parts.join("  ·  ")
    }
    Connections {
        target: backend
        function onHorizonWriteFinished(kind, ok, message) {
            if (!card.busy || ["attach", "end", "remove", "horizon"].indexOf(kind) < 0) return
            card.busy = false
            if (ok) card.attaching = false
            else card.errorText = message
        }
    }

    contentItem: ColumnLayout {
        spacing: 8

        RowLayout {
            Layout.fillWidth: true
            spacing: 12
            Label {
                objectName: "horizonName_" + card.horizonId
                text: String(card.horizon.name || "")
                textFormat: Text.PlainText
                elide: Text.ElideRight
                Layout.maximumWidth: 360
                color: card.ended ? card.win.muted : card.win.text
                font.pixelSize: 18
                font.weight: Font.DemiBold
            }
            Label {
                objectName: "horizonDay_" + card.horizonId
                text: ReportText.horizonDayText(card.win, card.horizon)
                textFormat: Text.PlainText
                color: card.started && !card.ended ? card.win.text : card.win.muted
                font.pixelSize: 15
                font.features: { "tnum": 1 }
            }
            Item { Layout.fillWidth: true }
            AppButton {
                objectName: "horizonUp_" + card.horizonId
                win: card.win
                implicitHeight: 32
                implicitWidth: 36
                text: "↑"
                Accessible.name: qsTr("Move up")
                enabled: !card.first
                onClicked: backend.moveHorizon(card.horizonId, -1)
            }
            AppButton {
                objectName: "horizonDown_" + card.horizonId
                win: card.win
                implicitHeight: 32
                implicitWidth: 36
                text: "↓"
                Accessible.name: qsTr("Move down")
                enabled: !card.last
                onClicked: backend.moveHorizon(card.horizonId, 1)
            }
            AppButton {
                objectName: "horizonEdit_" + card.horizonId
                win: card.win
                implicitHeight: 32
                text: qsTr("Edit")
                onClicked: card.editing = !card.editing
            }
            AppButton {
                objectName: "horizonEnd_" + card.horizonId
                visible: !card.ended && card.started
                enabled: !card.busy
                win: card.win
                implicitHeight: 32
                text: qsTr("End")
                onClicked: endDialog.ask()
            }
            AppButton {
                objectName: "horizonReopen_" + card.horizonId
                visible: card.ended
                enabled: !card.busy
                win: card.win
                implicitHeight: 32
                text: qsTr("Reopen")
                onClicked: {
                    card.busy = true
                    backend.editHorizon(card.horizonId, { reopen: true })
                }
            }
            AppButton {
                objectName: "horizonDelete_" + card.horizonId
                enabled: !card.busy
                win: card.win
                implicitHeight: 32
                text: qsTr("Delete")
                onClicked: deleteDialog.ask()
            }
        }

        Label {
            visible: !!card.horizon.outcome
            Layout.fillWidth: true
            text: String(card.horizon.outcome || "")
            textFormat: Text.PlainText
            wrapMode: Text.WordWrap
            color: "#c4c0b8"
            font.pixelSize: 14
            font.italic: true
        }
        Label {
            Layout.fillWidth: true
            text: card.settingsText()
            textFormat: Text.PlainText
            wrapMode: Text.WordWrap
            color: card.win.muted
            font.pixelSize: 12
        }

        // Next checkpoint, a due review and the reports.
        RowLayout {
            Layout.fillWidth: true
            Layout.topMargin: 2
            spacing: 10
            Label {
                objectName: "horizonNext_" + card.horizonId
                text: card.horizon.next_checkpoint
                    ? ReportText.checkpointText(card.horizon.next_checkpoint) + "  ·  " + card.win.dateLabel(card.horizon.next_checkpoint.date)
                    : card.ended ? qsTr("Ended: no more checkpoints") : qsTr("No checkpoint ahead")
                textFormat: Text.PlainText
                color: card.win.text
                font.pixelSize: 13
            }
            Rectangle {
                visible: card.due > 0
                implicitWidth: dueLabel.implicitWidth + 16
                implicitHeight: 24
                radius: 12
                color: Qt.rgba(0.77, 0.6, 0.27, 0.14)
                border.color: "#8a6d34"
                Label {
                    id: dueLabel
                    anchors.centerIn: parent
                    text: card.due === 1 ? qsTr("1 checkpoint due") : qsTr("%1 checkpoints due").arg(card.due)
                    textFormat: Text.PlainText
                    color: "#d8b46a"
                    font.pixelSize: 12
                }
            }
            Item { Layout.fillWidth: true }
            AppButton {
                objectName: "horizonReview_" + card.horizonId
                visible: card.due > 0
                win: card.win
                primary: true
                implicitHeight: 34
                text: qsTr("Review checkpoint")
                onClicked: card.win.openCheckpointFor(card.horizonId)
            }
            AppButton {
                objectName: "horizonReport_" + card.horizonId
                win: card.win
                implicitHeight: 34
                text: qsTr("Report")
                onClicked: card.win.openHorizonReport(card.horizonId, "horizon")
            }
            AppButton {
                objectName: "horizonBlockReport_" + card.horizonId
                win: card.win
                implicitHeight: 34
                text: qsTr("Block")
                onClicked: card.win.openHorizonReport(card.horizonId, "block")
            }
        }

        HorizonForm {
            visible: card.editing
            Layout.topMargin: 6
            win: card.win
            horizon: card.editing ? card.horizon : null
            onDone: card.editing = false
        }

        Rectangle { Layout.fillWidth: true; Layout.topMargin: 4; height: 1; color: card.win.border }

        RowLayout {
            Layout.fillWidth: true
            spacing: 10
            Label {
                text: card.openMembers.length
                    ? qsTr("Projects (%1)").arg(card.openMembers.length) : qsTr("No project attached yet")
                textFormat: Text.PlainText
                color: card.win.muted
                font.pixelSize: 13
            }
            Item { Layout.fillWidth: true }
            AppButton {
                objectName: "horizonAttach_" + card.horizonId
                visible: !card.attaching && !card.ended
                win: card.win
                implicitHeight: 32
                text: qsTr("Attach project…")
                onClicked: card.startAttach()
            }
        }
        Repeater {
            model: card.openMembers
            AttachmentRow {
                required property var modelData
                win: card.win
                member: modelData
                label: String((modelData.project || {}).name || "")
                dotColor: (modelData.project || {}).color || card.win.muted
            }
        }

        // Attach: project, type and (optionally) the first attached day.
        ColumnLayout {
            visible: card.attaching
            Layout.fillWidth: true
            spacing: 8
            Label {
                text: qsTr("Attach a project: pick it, its type here and (optionally) its first day")
                textFormat: Text.PlainText
                color: card.win.muted
                font.pixelSize: 12
            }
            Label {
                visible: card.attachChoices.length === 0
                text: qsTr("Every project is already attached. Add projects in Settings → Projects.")
                textFormat: Text.PlainText
                color: card.win.muted
                font.pixelSize: 13
            }
            Flow {
                Layout.fillWidth: true
                spacing: 6
                Repeater {
                    model: card.attachChoices
                    ChoiceChip {
                        required property var modelData
                        objectName: "horizonAttachProject_" + card.horizonId + "_" + modelData.id
                        win: card.win
                        implicitHeight: 32
                        text: modelData.name
                        dotColor: modelData.color || "transparent"
                        selected: card.attachProjectId === String(modelData.id)
                        onClicked: card.attachProjectId = String(modelData.id)
                    }
                }
            }
            RowLayout {
                spacing: 6
                Repeater {
                    model: card.kinds
                    ChoiceChip {
                        required property var modelData
                        objectName: "horizonAttachKind_" + card.horizonId + "_" + modelData.id
                        win: card.win
                        implicitHeight: 32
                        text: modelData.name
                        selected: card.attachKind === modelData.id
                        onClicked: card.attachKind = modelData.id
                    }
                }
                Label { text: qsTr("from"); color: card.win.muted; font.pixelSize: 13; Layout.leftMargin: 8 }
                DayField {
                    id: joinedField
                    objectName: "horizonAttachFrom_" + card.horizonId
                    Layout.preferredWidth: 140
                    placeholderText: qsTr("today")
                }
            }
            RowLayout {
                spacing: 8
                AppButton {
                    objectName: "horizonAttachSave_" + card.horizonId
                    win: card.win
                    primary: true
                    enabled: !card.busy && card.attachProjectId !== "" && (joinedField.empty || joinedField.valid)
                    text: qsTr("Attach")
                    onClicked: card.attach()
                }
                AppButton {
                    win: card.win
                    text: qsTr("Cancel")
                    onClicked: card.attaching = false
                }
            }
        }

        // Spans that left: collapsed under a toggle.
        AppButton {
            objectName: "horizonShowLeft_" + card.horizonId
            visible: card.leftMembers.length > 0
            win: card.win
            implicitHeight: 30
            text: (card.showLeft ? "▾ " : "▸ ") + qsTr("Left earlier (%1)").arg(card.leftMembers.length)
            onClicked: card.showLeft = !card.showLeft
        }
        Repeater {
            model: card.showLeft ? card.leftMembers : []
            AttachmentRow {
                required property var modelData
                win: card.win
                member: modelData
                label: String((modelData.project || {}).name || "")
                dotColor: (modelData.project || {}).color || card.win.muted
            }
        }

        Label {
            visible: card.errorText !== ""
            Layout.fillWidth: true
            text: card.errorText
            textFormat: Text.PlainText
            wrapMode: Text.WordWrap
            color: "#b5574a"
            font.pixelSize: 13
        }
    }

    ConfirmDialog {
        id: endDialog
        objectName: "horizonEndDialog_" + card.horizonId
        win: card.win
        title: qsTr("End %1?").arg(String(card.horizon.name || ""))
        message: qsTr("Yesterday becomes its last day and its attached projects leave with it. Its reports, reviews and history stay, and Reopen undoes this.")
        confirmText: qsTr("End horizon")
        danger: false
        onConfirmed: {
            card.errorText = ""
            card.busy = true
            backend.endHorizon(card.horizonId)
        }
    }
    ConfirmDialog {
        id: deleteDialog
        objectName: "horizonDeleteDialog_" + card.horizonId
        win: card.win
        title: qsTr("Delete %1?").arg(String(card.horizon.name || ""))
        message: qsTr("This removes the horizon, its project attachments and its checkpoint reviews. Sessions, projects, tasks and goals are never touched.")
        confirmText: qsTr("Delete horizon")
        onConfirmed: {
            card.errorText = ""
            card.busy = true
            backend.removeHorizon(card.horizonId)
        }
    }
}
