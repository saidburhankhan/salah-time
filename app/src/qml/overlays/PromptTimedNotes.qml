import QtQuick
import QtQuick.Controls
import QtQuick.Layouts
import "../controls"
import "../notes"

// The timed notes of a session being edited or paused.
ColumnLayout {
    required property var prompt
    property alias addEditor: addEditor
    visible: (prompt.mode === "edit" || prompt.pauseMode) && !!prompt.sessionId
    Layout.fillWidth: true
    spacing: 8
    RowLayout {
        Layout.fillWidth: true
        Label {
            Layout.fillWidth: true
            text: qsTr("Timed notes")
            color: prompt.win.muted
            font.pixelSize: 13
        }
        AppButton {
            objectName: "addTimedNote"
            visible: !prompt.pauseMode
            win: prompt.win
            text: qsTr("+ Add note")
            enabled: prompt.editVersion >= 0 && !prompt.waiting && !prompt.editingEntry && !prompt.notesLoading
            onClicked: {
                if (addEditor.begin("add", prompt.sessionId, null, prompt.editVersion))
                    prompt.revealEditor(addEditor)
            }
        }
    }
    Repeater {
        model: prompt.notes
        InlineNote {
            id: entry
            required property var modelData
            win: prompt.win
            session: prompt.noteSession
            entry: modelData
            removable: true
            buttonName: "editTimedNote_" + modelData.id
            enabled: !prompt.waiting && !prompt.notesLoading
            onSaved: session => Qt.callLater(prompt.applyNoteChange, session)
            onEditingChanged: if (editing) prompt.revealEditor(entry)
        }
    }
    AppButton {
        objectName: "loadTimedNotes"
        visible: prompt.notesPreview
        enabled: !prompt.notesLoading && !prompt.editingEntry
        win: prompt.win
        text: prompt.notesLoading ? qsTr("Loading…") : qsTr("Load timed notes")
        onClicked: prompt.requestNotes()
    }
    Label {
        visible: !!prompt.notesError
        Layout.fillWidth: true
        text: prompt.notesError
        textFormat: Text.PlainText
        color: "#ef8068"
        wrapMode: Text.Wrap
    }
    NoteEditor {
        id: addEditor
        visible: !!draft
        Layout.fillWidth: true
        win: prompt.win
        onCompleted: session => Qt.callLater(prompt.applyNoteChange, session)
    }
}
