import QtQuick
import QtQuick.Controls
import QtQuick.Layouts
import "../controls"
import "../reports/ReportText.js" as ReportText

// One attachment (a project's span in a horizon): who, its type and dates,
// with Edit (type, joined on, left on), Detach (an open span leaves from
// today) and Delete (behind a confirm). `label`/`dotColor` name the other
// side: the project on the Horizons page, the horizon in the project editor.
// `readOnly` (the Horizons page outside edit mode) shows the row without any
// action.
ColumnLayout {
    id: row
    property var win
    property var member: ({})
    property string label: ""
    property color dotColor: "transparent"
    readonly property string memberId: String(member.id || "")
    readonly property bool open: member.left_on === null || member.left_on === undefined
    property bool readOnly: false
    property bool editing: false
    property bool saving: false
    property string errorText: ""
    property string editKind: ""
    property bool reopen: false
    readonly property var kinds: [
        { id: "growth", name: qsTr("Growth") }, { id: "maintenance", name: qsTr("Maintenance") },
        { id: "process", name: qsTr("Process") }, { id: "limit", name: qsTr("Limit") }
    ]
    spacing: 6
    Layout.fillWidth: true
    onReadOnlyChanged: if (readOnly) { editing = false; errorText = "" }

    function startEdit() {
        editKind = String(member.kind || "growth")
        joinedField.text = String(member.joined_on || "")
        leftField.text = open ? "" : String(member.left_on || "")
        reopen = open
        errorText = ""
        editing = true
    }
    function save() {
        errorText = ""
        saving = true
        var fields = { kind: editKind, joined_on: joinedField.day }
        if (reopen || leftField.empty) fields.reopen = true
        else fields.left_on = leftField.day
        backend.editAttachment(memberId, fields)
    }
    function datesText() {
        var from = qsTr("since %1").arg(win.dateLabel(member.joined_on))
        return open ? from : qsTr("%1 – %2").arg(win.dateLabel(member.joined_on)).arg(win.dateLabel(member.left_on))
    }
    Connections {
        target: backend
        function onHorizonWriteFinished(kind, ok, message) {
            if (!row.saving) return
            if (kind !== "attachment" && kind !== "detach" && kind !== "attachment_remove") return
            row.saving = false
            if (ok) row.editing = false
            else row.errorText = message
        }
    }

    RowLayout {
        Layout.fillWidth: true
        spacing: 10
        Rectangle {
            width: 10
            height: 10
            radius: 5
            color: row.dotColor.a > 0 ? row.dotColor : row.win.muted
            opacity: row.open ? 1 : 0.5
        }
        Label {
            objectName: "attachmentLabel_" + row.memberId
            text: row.label
            textFormat: Text.PlainText
            elide: Text.ElideRight
            Layout.maximumWidth: 260
            color: row.open ? row.win.text : row.win.muted
            font.pixelSize: 14
            font.weight: Font.Medium
        }
        Label {
            text: ReportText.kindText(row.member.kind)
            textFormat: Text.PlainText
            color: row.win.muted
            font.pixelSize: 13
        }
        Label {
            Layout.fillWidth: true
            text: row.datesText()
            textFormat: Text.PlainText
            elide: Text.ElideRight
            color: row.win.muted
            font.pixelSize: 12
        }
        AppButton {
            objectName: "attachmentEdit_" + row.memberId
            visible: !row.readOnly && !row.editing
            win: row.win
            implicitHeight: 32
            text: qsTr("Edit")
            onClicked: row.startEdit()
        }
        AppButton {
            objectName: "attachmentDetach_" + row.memberId
            visible: !row.readOnly && !row.editing && row.open
            enabled: !row.saving
            win: row.win
            implicitHeight: 32
            text: qsTr("Detach")
            onClicked: detachDialog.ask()
        }
        AppButton {
            objectName: "attachmentDelete_" + row.memberId
            visible: !row.readOnly && !row.editing
            enabled: !row.saving
            win: row.win
            implicitHeight: 32
            text: qsTr("Delete")
            onClicked: deleteDialog.ask()
        }
    }

    ColumnLayout {
        visible: row.editing && !row.readOnly
        Layout.fillWidth: true
        Layout.leftMargin: 20
        spacing: 8
        Flow {
            Layout.fillWidth: true
            spacing: 6
            Repeater {
                model: row.kinds
                ChoiceChip {
                    required property var modelData
                    objectName: "attachmentKind_" + row.memberId + "_" + modelData.id
                    win: row.win
                    implicitHeight: 32
                    text: modelData.name
                    selected: row.editKind === modelData.id
                    onClicked: row.editKind = modelData.id
                }
            }
        }
        RowLayout {
            spacing: 8
            Label { text: qsTr("Joined"); color: row.win.muted; font.pixelSize: 13 }
            DayField {
                id: joinedField
                objectName: "attachmentJoined_" + row.memberId
                Layout.preferredWidth: 140
            }
            Label { text: qsTr("Left"); color: row.win.muted; font.pixelSize: 13; Layout.leftMargin: 8 }
            DayField {
                id: leftField
                objectName: "attachmentLeft_" + row.memberId
                enabled: !row.reopen
                Layout.preferredWidth: 140
            }
            ChoiceChip {
                objectName: "attachmentOpen_" + row.memberId
                win: row.win
                implicitHeight: 32
                text: (row.reopen ? "✓ " : "") + qsTr("Still attached")
                selected: row.reopen
                onClicked: row.reopen = !row.reopen
            }
        }
        RowLayout {
            spacing: 8
            AppButton {
                objectName: "attachmentSave_" + row.memberId
                win: row.win
                primary: true
                enabled: !row.saving && joinedField.valid && (row.reopen || leftField.empty || leftField.valid)
                text: qsTr("Save")
                onClicked: row.save()
            }
            AppButton {
                win: row.win
                text: qsTr("Cancel")
                onClicked: { row.editing = false; row.errorText = "" }
            }
        }
    }
    Label {
        visible: row.errorText !== ""
        Layout.fillWidth: true
        text: row.errorText
        textFormat: Text.PlainText
        wrapMode: Text.WordWrap
        color: "#b5574a"
        font.pixelSize: 13
    }

    ConfirmDialog {
        id: detachDialog
        objectName: "attachmentDetachDialog_" + row.memberId
        win: row.win
        title: qsTr("Detach %1?").arg(row.label)
        message: qsTr("It stays in the horizon's history until yesterday and stops counting from today. Sessions, goals and the project itself are kept.")
        confirmText: qsTr("Detach")
        danger: false
        onConfirmed: {
            row.errorText = ""
            row.saving = true
            backend.detachProject(row.memberId)
        }
    }
    ConfirmDialog {
        id: deleteDialog
        objectName: "attachmentDeleteDialog_" + row.memberId
        win: row.win
        title: qsTr("Delete this attachment?")
        message: qsTr("The span is removed as if it never existed, so its days no longer count for the horizon. Sessions, goals and the project itself are kept.")
        onConfirmed: {
            row.errorText = ""
            row.saving = true
            backend.removeAttachment(row.memberId)
        }
    }
}
