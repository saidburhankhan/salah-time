import QtQuick
import QtQuick.Controls
import QtQuick.Layouts
import "../controls"

// Confirms archiving a project after showing what it pauses.
Popup {
    required property var projects
    id: archiveDialog
    objectName: "projectArchiveDialog"
    property int request: 0
    property var project: ({})
    property var counts: null
    property string errorText: ""
    readonly property bool saving: projects.savingArchiveId !== ""
    readonly property var current: projects.win.projectById(project.id)
    readonly property bool stale: !current || current.archived || current.version !== project.version

    modal: true
    focus: true
    anchors.centerIn: Overlay.overlay
    width: Math.min(480, projects.win.width - 48)
    padding: 22
    closePolicy: Popup.NoAutoClose
    Overlay.modal: Rectangle { color: "#b3000000" }
    background: Card { win: projects.win }

    function preview(row) {
        project = row
        counts = null
        errorText = ""
        open()
        backend.loadProjectPausePreview(++request, project.id)
    }
    Connections {
        target: backend
        function onProjectPausePreviewLoaded(request, counts, error) {
            if (!archiveDialog.visible || request !== archiveDialog.request) return
            archiveDialog.counts = error ? null : counts
            archiveDialog.errorText = error
        }
    }
    function submit() {
        if (!counts || stale || saving) return
        errorText = ""
        projects.savingArchiveId = project.id
        backend.setProjectArchived(project.id, true, project.version ?? -1)
    }

    contentItem: ColumnLayout {
        focus: true
        function submitForm() { archiveDialog.submit() }
        function cancelForm() { if (!archiveDialog.saving) archiveDialog.close() }
        spacing: 12
        Label {
            Layout.fillWidth: true
            text: qsTr("Archive %1?").arg(archiveDialog.project.name || "")
            textFormat: Text.PlainText
            wrapMode: Text.Wrap
            color: projects.win.text
            font.pixelSize: 20
            font.weight: Font.DemiBold
        }
        Label {
            objectName: "projectPauseCounts"
            Layout.fillWidth: true
            readonly property var counts: archiveDialog.counts
            text: counts ? qsTr("Pauses %1, %2 and %3.")
                .arg(counts.goals === 1 ? qsTr("1 goal") : qsTr("%1 goals").arg(counts.goals))
                .arg(counts.routines === 1 ? qsTr("1 routine") : qsTr("%1 routines").arg(counts.routines))
                .arg(counts.open_tasks === 1 ? qsTr("1 open task") : qsTr("%1 open tasks").arg(counts.open_tasks))
                : archiveDialog.errorText || qsTr("Loading pause counts…")
            textFormat: Text.PlainText
            wrapMode: Text.WordWrap
            color: projects.win.text
        }
        Label {
            visible: !archiveDialog.saving && archiveDialog.stale
            Layout.fillWidth: true
            text: qsTr("The project changed. Close this dialog and reopen it for current counts.")
            wrapMode: Text.WordWrap
            color: projects.win.muted
        }
        Label {
            visible: !!archiveDialog.counts && !!archiveDialog.errorText
            Layout.fillWidth: true
            text: archiveDialog.errorText
            textFormat: Text.PlainText
            color: projects.win.muted
            wrapMode: Text.WordWrap
        }
        Label {
            Layout.fillWidth: true
            text: qsTr("Past work stays in Statistics.")
            color: projects.win.muted
            wrapMode: Text.WordWrap
        }
        RowLayout {
            Layout.fillWidth: true
            Item { Layout.fillWidth: true }
            AppButton {
                win: projects.win
                text: qsTr("Cancel")
                enabled: !archiveDialog.saving
                onClicked: archiveDialog.close()
            }
            AppButton {
                objectName: "projectArchiveConfirm"
                win: projects.win
                primary: true
                text: qsTr("Archive project")
                enabled: !!archiveDialog.counts && !archiveDialog.stale && !archiveDialog.saving
                onClicked: {
                    archiveDialog.submit()
                }
            }
        }
    }
}
