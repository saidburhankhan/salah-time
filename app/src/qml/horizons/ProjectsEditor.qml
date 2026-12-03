import QtQuick
import QtQuick.Controls
import QtQuick.Layouts
import "../controls"
import "../goals/GoalText.js" as GoalText

// The Projects section of a horizon's Edit form (schema v12: the horizon
// keeps its own project list). Each project is a chip with ×; "+ Add
// project" opens a picker of the live projects not on it yet
// (horizon.project_add). × first asks horizon.project_remove {preview}: when
// no goal counts the project it goes at once; otherwise a confirm names the
// goals that lose it and those left with empty Counts (flagged "Needs
// Counts" in the goals list, never turned into all work).
ColumnLayout {
    id: editor
    property var win
    property var horizon: ({})
    readonly property string horizonId: String(horizon.id || "")
    readonly property var projects: horizon.projects ? Array.prototype.slice.call(horizon.projects) : []
    readonly property var candidates: (backend.projects || []).filter(p => !p.archived
        && !projects.some(own => String(own.id) === String(p.id)))
        .slice().sort((a, b) => String(a.name || "").localeCompare(String(b.name || "")))
    property bool picking: false
    property bool busy: false
    property string errorText: ""
    // The removal waiting for its confirm: {project, goals, left_empty}.
    property var pending: null
    spacing: 8

    function askRemove(project) {
        errorText = ""
        busy = true
        backend.previewHorizonProjectRemoval(horizonId, String(project.id))
    }
    function goalName(goal) {
        return "“" + String(goal.counts_text || "") + "” (" + GoalText.periodText(goal, qsTr("day"), qsTr("week"), qsTr("month")) + ")"
    }
    function removalMessage(preview) {
        var goals = Array.prototype.slice.call(preview.goals || [])
        var empty = Array.prototype.slice.call(preview.left_empty || []).map(String)
        var text = goals.length === 1 ? qsTr("1 goal counts it: %1.").arg(goalName(goals[0]))
            : qsTr("%1 goals count it: %2.").arg(goals.length).arg(goals.map(goalName).join(", "))
        text += " " + qsTr("It leaves their Counts from this period on; past periods keep theirs.")
        var left = goals.filter(g => empty.indexOf(String(g.id)) >= 0)
        if (left.length)
            text += " " + (left.length === 1
                ? qsTr("%1 is left with no Counts: it counts nothing until you choose its Counts.").arg(goalName(left[0]))
                : qsTr("%1 are left with no Counts: they count nothing until you choose their Counts.").arg(left.map(goalName).join(", ")))
        return text
    }
    Connections {
        target: backend
        function onHorizonProjectPreview(horizonId, projectId, preview, error) {
            if (!editor.busy || horizonId !== editor.horizonId) return
            editor.busy = false
            if (error) { editor.errorText = error; return }
            if (!(preview.goals || []).length) {
                backend.removeHorizonProject(editor.horizonId, projectId)
                return
            }
            editor.pending = preview
            removeDialog.ask()
        }
        function onHorizonWriteFinished(kind, ok, message) {
            if (kind === "project" && !ok) editor.errorText = message
        }
    }

    RowLayout {
        Layout.fillWidth: true
        spacing: 8
        Label {
            text: qsTr("Projects")
            color: editor.win.text
            font.pixelSize: 14
            font.weight: Font.Medium
        }
        Label {
            Layout.fillWidth: true
            text: qsTr("its goals count these by default")
            textFormat: Text.PlainText
            elide: Text.ElideRight
            color: editor.win.muted
            font.pixelSize: 12
        }
        AppButton {
            objectName: "horizonProjectAdd_" + editor.horizonId
            win: editor.win
            compact: true
            enabled: !backend.offlineMode
            text: editor.picking ? qsTr("Done") : qsTr("+  Add project")
            onClicked: editor.picking = !editor.picking
        }
    }
    Flow {
        objectName: "horizonProjectsEditor_" + editor.horizonId
        Layout.fillWidth: true
        spacing: 6
        Repeater {
            model: editor.projects
            Rectangle {
                id: chip
                required property var modelData
                readonly property color tint: String(modelData.color || "") !== "" ? String(modelData.color) : editor.win.muted
                objectName: "horizonProjectChip_" + editor.horizonId + "_" + String(modelData.id)
                property string text: String(modelData.name || "")
                implicitWidth: chipRow.implicitWidth + 12
                implicitHeight: 32
                radius: 16
                color: editor.win.raised
                border.color: editor.win.raisedBorder
                Row {
                    id: chipRow
                    x: 10
                    anchors.verticalCenter: parent.verticalCenter
                    spacing: 6
                    Rectangle {
                        width: 8
                        height: 8
                        radius: 4
                        anchors.verticalCenter: parent.verticalCenter
                        color: chip.tint
                    }
                    Label {
                        anchors.verticalCenter: parent.verticalCenter
                        text: chip.text
                        textFormat: Text.PlainText
                        color: editor.win.text
                        font.pixelSize: 13
                    }
                    AppButton {
                        objectName: "horizonProjectRemove_" + editor.horizonId + "_" + String(chip.modelData.id)
                        anchors.verticalCenter: parent.verticalCenter
                        win: editor.win
                        compact: true
                        implicitHeight: 28
                        implicitWidth: 28
                        leftPadding: 0
                        rightPadding: 0
                        flat: true
                        enabled: !editor.busy && !backend.offlineMode
                        text: "×"
                        Accessible.name: qsTr("Take %1 off this horizon").arg(chip.text)
                        onClicked: editor.askRemove(chip.modelData)
                    }
                }
            }
        }
        Label {
            objectName: "horizonNoProjects_" + editor.horizonId
            visible: editor.projects.length === 0
            height: 32
            verticalAlignment: Text.AlignVCenter
            text: qsTr("No projects yet: add the ones this horizon is about.")
            textFormat: Text.PlainText
            color: editor.win.muted
            font.pixelSize: 12
        }
    }
    Rectangle {
        objectName: "horizonProjectPicker_" + editor.horizonId
        visible: editor.picking
        Layout.fillWidth: true
        Layout.preferredHeight: pickerColumn.implicitHeight + 20
        radius: theme.radius
        color: editor.win.panel
        border.color: editor.win.border
        ColumnLayout {
            id: pickerColumn
            anchors.left: parent.left
            anchors.right: parent.right
            anchors.top: parent.top
            anchors.margins: 10
            spacing: 6
            Label {
                text: editor.candidates.length ? qsTr("Add a project to this horizon")
                                               : qsTr("Every live project is on this horizon.")
                textFormat: Text.PlainText
                color: editor.win.muted
                font.pixelSize: 12
            }
            Flow {
                Layout.fillWidth: true
                spacing: 6
                Repeater {
                    model: editor.candidates
                    ChoiceChip {
                        required property var modelData
                        objectName: "horizonProjectOption_" + editor.horizonId + "_" + String(modelData.id)
                        win: editor.win
                        implicitHeight: 30
                        dotColor: String(modelData.color || "") !== "" ? String(modelData.color) : "transparent"
                        text: String(modelData.name || "")
                        onClicked: {
                            editor.errorText = ""
                            backend.addHorizonProject(editor.horizonId, String(modelData.id))
                            editor.picking = false
                        }
                    }
                }
            }
        }
    }
    Label {
        visible: editor.errorText !== ""
        Layout.fillWidth: true
        text: editor.errorText
        textFormat: Text.PlainText
        wrapMode: Text.WordWrap
        color: editor.win.danger
        font.pixelSize: 12
    }

    ConfirmDialog {
        id: removeDialog
        objectName: "horizonProjectRemoveDialog_" + editor.horizonId
        win: editor.win
        title: editor.pending ? qsTr("Take %1 off %2?").arg(String((editor.pending.project || {}).name || ""))
                                                       .arg(String(editor.horizon.name || "")) : ""
        message: editor.pending ? editor.removalMessage(editor.pending) : ""
        confirmText: qsTr("Take it off")
        danger: true
        onConfirmed: {
            var p = editor.pending
            editor.pending = null
            if (p) backend.removeHorizonProject(editor.horizonId, String((p.project || {}).id || ""))
        }
    }
}
