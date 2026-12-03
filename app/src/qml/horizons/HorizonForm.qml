import QtQuick
import QtQuick.Controls
import QtQuick.Layouts
import "../controls"

// Add or edit a horizon: name, start day, length or open-ended, checkpoint
// interval, block length and a one-line outcome. With `horizon` set the form
// edits it (every field stays editable; checkpoints are recomputed and past
// reviews stay as history); otherwise it adds one. `sections` go between
// the fields and the buttons (the Horizons editor puts its Projects and
// Goals there, so the whole edit is one form). Save (primary) and Cancel
// sit bottom right; End and Delete (`leftActions`) bottom left.
ColumnLayout {
    id: form
    property var win
    property var horizon: null
    readonly property bool editing: !!horizon
    property bool openEnded: false
    property bool saving: false
    property string errorText: ""
    signal done()
    // End / Reopen and Delete while editing a horizon (bottom left).
    property alias leftActions: leftActionsRow.data
    property alias sections: sectionsColumn.data
    // Small actions top right (the editor's reorder ↑ ↓).
    property alias headerActions: headerActionsRow.data
    // Save is the form's one primary; a nested form with its own primary
    // (the editor's goal form) makes it neutral meanwhile (docs/design.md).
    property bool savePrimary: true
    // The horizon the fields were loaded from: a refreshed copy of the same
    // horizon (a project added, a goal saved) keeps what was typed.
    property string loadedId: ""
    spacing: 8
    Layout.fillWidth: true

    function reset() {
        var h = horizon || {}
        // Read `horizon` directly: onHorizonChanged may run before `editing` updates.
        var editing = !!horizon
        loadedId = editing ? String(h.id || "") : ""
        nameField.text = editing ? String(h.name || "") : ""
        startField.text = editing ? String(h.start_day || "") : backend.todayDay
        openEnded = editing ? (h.length_days === null || h.length_days === undefined) : false
        lengthField.text = editing && !openEnded ? String(h.length_days) : ""
        everyField.text = editing ? String(h.checkpoint_every || 100) : ""
        blockField.text = editing ? String(h.block_days || 100) : ""
        outcomeField.text = editing ? String(h.outcome || "") : ""
        errorText = ""
    }
    function fields() {
        return { name: nameField.text, start_day: startField.day, length_days: openEnded ? "" : lengthField.text,
                 open: openEnded, checkpoint_every: everyField.text, block_days: blockField.text,
                 outcome: outcomeField.text }
    }
    function submit() {
        if (!canSubmit) return
        errorText = ""
        saving = true
        if (editing) backend.editHorizon(String(horizon.id), fields())
        else backend.addHorizon(fields())
    }
    readonly property bool canSubmit: !saving && nameField.text.trim() !== "" && startField.valid
        && (openEnded || lengthField.text.trim() !== "")
    Component.onCompleted: reset()
    onHorizonChanged: if (!saving && String((horizon || {}).id || "") !== loadedId) reset()
    Connections {
        target: backend
        function onHorizonWriteFinished(kind, ok, message) {
            if (kind !== "horizon" || !form.saving) return
            form.saving = false
            if (ok) form.done()
            else form.errorText = message
        }
    }

    RowLayout {
        Layout.fillWidth: true
        Label {
            Layout.fillWidth: true
            text: form.editing ? qsTr("Edit horizon") : qsTr("New horizon")
            color: form.win.text
            font.pixelSize: 15
            font.weight: Font.DemiBold
        }
        Row {
            id: headerActionsRow
            spacing: 8
        }
    }
    GridLayout {
        Layout.fillWidth: true
        columns: 4
        columnSpacing: 10
        rowSpacing: 8
        Label { text: qsTr("Name"); color: form.win.muted; font.pixelSize: 13 }
        TextField {
            id: nameField
            objectName: "horizonFormName"
            Layout.columnSpan: 3
            Layout.fillWidth: true
            maximumLength: 80
            placeholderText: qsTr("Quran 1000, Health, Career season…")
            onAccepted: form.submit()
        }
        Label { text: qsTr("Starts"); color: form.win.muted; font.pixelSize: 13 }
        DayField {
            id: startField
            objectName: "horizonFormStart"
            Layout.preferredWidth: 150
        }
        Label { text: qsTr("Length"); color: form.win.muted; font.pixelSize: 13; Layout.leftMargin: 12 }
        RowLayout {
            spacing: 8
            TextField {
                id: lengthField
                objectName: "horizonFormLength"
                Layout.preferredWidth: 110
                enabled: !form.openEnded
                placeholderText: qsTr("days")
                inputMethodHints: Qt.ImhDigitsOnly
                validator: IntValidator { bottom: 1; top: 36500 }
            }
            ChoiceChip {
                objectName: "horizonFormOpen"
                win: form.win
                implicitHeight: 34
                text: (form.openEnded ? "✓ " : "") + qsTr("Open-ended")
                selected: form.openEnded
                onClicked: form.openEnded = !form.openEnded
            }
        }
        Label { text: qsTr("Checkpoint every"); color: form.win.muted; font.pixelSize: 13 }
        TextField {
            id: everyField
            objectName: "horizonFormEvery"
            Layout.preferredWidth: 150
            placeholderText: qsTr("100 days")
            inputMethodHints: Qt.ImhDigitsOnly
            validator: IntValidator { bottom: 7; top: 36500 }
        }
        Label { text: qsTr("Block"); color: form.win.muted; font.pixelSize: 13; Layout.leftMargin: 12 }
        TextField {
            id: blockField
            objectName: "horizonFormBlock"
            Layout.preferredWidth: 110
            placeholderText: qsTr("100 days")
            inputMethodHints: Qt.ImhDigitsOnly
            validator: IntValidator { bottom: 7; top: 365 }
        }
        Label { text: qsTr("Outcome"); color: form.win.muted; font.pixelSize: 13 }
        TextField {
            id: outcomeField
            objectName: "horizonFormOutcome"
            Layout.columnSpan: 3
            Layout.fillWidth: true
            maximumLength: 200
            placeholderText: qsTr("What is true at the end, one line (optional)")
        }
    }
    Label {
        Layout.fillWidth: true
        text: form.openEnded || lengthField.text.trim() === "" || Number(lengthField.text) > Number(everyField.text || 100)
            ? qsTr("Checkpoints every %1 days%2.").arg(everyField.text || 100).arg(form.openEnded ? "" : qsTr(" and on the last day"))
            : qsTr("Checkpoints halfway and on the last day.")
        textFormat: Text.PlainText
        wrapMode: Text.WordWrap
        color: form.win.muted
        font.pixelSize: 12
    }
    ColumnLayout {
        id: sectionsColumn
        objectName: "horizonFormSections"
        Layout.fillWidth: true
        Layout.topMargin: children.length ? 6 : 0
        spacing: 12
    }
    // Rare and destructive actions on the left (the card puts End / Reopen
    // and Delete here while editing); Cancel and Save on the right.
    RowLayout {
        Layout.fillWidth: true
        Layout.topMargin: 4
        spacing: 8
        Row {
            id: leftActionsRow
            objectName: "horizonFormLeftActions"
            spacing: 8
        }
        Label {
            Layout.fillWidth: true
            text: form.errorText
            textFormat: Text.PlainText
            wrapMode: Text.WordWrap
            color: form.win.danger
            font.pixelSize: 13
        }
        AppButton {
            objectName: "horizonFormCancel"
            win: form.win
            text: qsTr("Cancel")
            onClicked: form.done()
        }
        AppButton {
            objectName: "horizonFormSave"
            win: form.win
            role: form.savePrimary ? "primary" : "neutral"
            enabled: form.canSubmit
            text: form.saving ? qsTr("Saving…") : form.editing ? qsTr("Save horizon") : qsTr("Add horizon")
            onClicked: form.submit()
        }
    }
}
