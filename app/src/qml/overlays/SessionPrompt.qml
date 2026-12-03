import QtQuick
import QtQuick.Controls
import QtQuick.Layouts
import "../controls"
import "../controls/FormKeys.js" as FormKeys
import "../notes"

// One dialog for the session writes that carry metrics:
//   pause — stop a timer, optionally correcting time and marking its item done
//   done — the done panel: tick the item, with its metrics and a note
//          ("Done" saves what is filled, "Skip" ticks with no values)
//   log  — "+ time" on an item: minutes plus metrics
//   edit — an existing session: minutes (not for a tick), metrics, note
Popup {
    id: prompt
    objectName: "sessionPrompt"
    property var win
    property string mode: "log"
    property string sessionId: ""
    property string itemId: ""
    property string projectId: ""
    // Optional: a time log with no task can name one of the project's epics.
    property string epicId: ""
    readonly property var epicChoices: mode === "log" && itemId === "" ? win.projectEpics(projectId, false) : []
    property string title: ""
    property string color: ""
    // edit of a tick session: no minutes
    property bool tick: false
    property var metrics: []
    property var values: ({})
    property var initialValues: ({})
    property var notes: []
    property string savedMainNote: ""
    property bool notesPreview: false
    property string notesNext: ""
    property string notesError: ""
    property int notesRequest: 0
    property bool notesLoading: false
    readonly property bool editingEntry: win.noteIsIn(scroller)
    readonly property var noteSession: ({id: sessionId, version: editVersion >= 0 ? editVersion : null, note: savedMainNote})
    function applyNoteChange(session) {
        editVersion = session.version
        notes = session.notes || []
        notesPreview = false
        notesNext = ""
        var wasEditingMainNote = noteField.text !== savedMainNote
        savedMainNote = session.note || ""
        if (!wasEditingMainNote) noteField.text = savedMainNote
    }
    property int initialMinutes: 0
    // pause: the most minutes the server accepts (0 = unknown), and whether
    // the timer ran past its day's Sleep.
    property int maxMinutes: 0
    property bool stale: false
    readonly property int workedCap: maxMinutes > 0 ? maxMinutes : Math.max(1, initialMinutes)
    property string operation: ""
    property string logDay: ""
    property double editVersion: -1
    readonly property bool waiting: operation !== ""
    property string serverError: ""
    readonly property bool pauseMode: mode === "pause"
    readonly property bool needsMinutes: mode === "log" || (mode === "edit" && !tick)
    readonly property int minutes: Number(minutesBox.minutesField.text || 0)
    readonly property bool canSave: !waiting && !editingEntry && (!needsMinutes || minutes > 0)

    visible: win ? win.sessionPromptVisible : false
    modal: true
    focus: true
    anchors.centerIn: Overlay.overlay
    width: win ? Math.min(640, win.width - 80) : 0
    height: win ? Math.min(body.implicitHeight + 56, win.height - 60) : 0
    padding: 0
    closePolicy: Popup.NoAutoClose
    Overlay.modal: Rectangle { color: "#b3000000" }
    background: Rectangle {
        color: "#1c1b18"
        radius: Math.max(8, theme.radius)
        border.width: 1
        border.color: prompt.win.border
    }
    onClosed: win.sessionPromptVisible = false

    // options: { mode, sessionId, itemId, projectId, title, color, tick,
    //            minutes, metrics, values, note, notes }
    function show(options) {
        mode = options.mode || "log"
        sessionId = options.sessionId || ""
        itemId = options.itemId || ""
        projectId = options.projectId || ""
        epicId = options.epicId || ""
        title = options.title || ""
        color = options.color || ""
        tick = !!options.tick
        var initial = options.values || {}
        var copy = {}
        for (var key in initial)
            copy[key] = Number(initial[key])
        values = copy
        initialValues = copy
        metrics = win.promptMetrics(projectId, copy, options.metrics, mode === "edit")
        notes = options.notes || []
        notesPreview = !!options.notesMore
        notesNext = ""
        notesError = ""
        notesLoading = false
        ++notesRequest
        notesBox.addEditor.reset()
        operation = ""
        logDay = options.day || ""
        editVersion = options.version === undefined ? -1 : options.version
        serverError = ""
        maxMinutes = options.maxMinutes || 0
        stale = !!options.stale
        initialMinutes = options.minutes || 0
        if (mode === "pause" && maxMinutes > 0)
            initialMinutes = Math.max(1, Math.min(initialMinutes, maxMinutes))
        minutesBox.minutesField.text = initialMinutes ? String(initialMinutes) : ""
        savedMainNote = options.note || ""
        noteField.text = savedMainNote
        win.sessionPromptVisible = true
        scroller.contentY = 0
        if (needsMinutes)
            minutesBox.minutesField.forceActiveFocus()
        if (mode === "edit" && notesPreview) requestNotes()
    }

    function requestNotes() {
        notesLoading = true
        notesError = ""
        backend.loadSessionNoteEntries(++notesRequest, sessionId, notesNext)
    }

    function revealEditor(editor) {
        Qt.callLater(function() {
            if (!editor || !editor.visible) return
            var y = editor.mapToItem(scroller.contentItem, 0, 0).y
            if (y + editor.height > scroller.contentY + scroller.height)
                scroller.contentY = Math.min(y, Math.max(0, scroller.contentHeight - scroller.height))
        })
    }

    function cancel() {
        if (waiting) return
        if (editingEntry) win.activeNoteEditor.cancel()
        else win.sessionPromptVisible = false
    }

    function setValue(id, value) {
        var copy = {}
        for (var key in values)
            copy[key] = values[key]
        if (value === undefined || value === null || (typeof value === "number" && isNaN(value)))
            delete copy[id]
        else
            copy[id] = value
        values = copy
    }

    function updateWorkedLimit() {
        var current = backend.running
        if (!pauseMode || !current || current.id !== sessionId || current.max_minutes == null)
            return
        maxMinutes = Number(current.max_minutes)
        stale = !!current.stale
        // Keep an untouched default valid. A typed correction stays visible
        // for the user to adjust if the new limit is lower.
        if (initialMinutes > maxMinutes && minutesBox.minutesField.text === String(initialMinutes)) {
            initialMinutes = maxMinutes
            minutesBox.minutesField.text = String(initialMinutes)
        }
    }

    function save(skip, markDone) {
        if (editingEntry) { win.activeNoteEditor.submit(); return }
        if (!canSave)
            return
        updateWorkedLimit()
        if (pauseMode && minutesBox.minutesField.text !== "" && !minutesBox.minutesField.acceptableInput) {
            serverError = qsTr("Enter 1 to %1 minutes, or leave Worked empty.").arg(workedCap)
            minutesBox.minutesField.forceActiveFocus()
            return
        }
        operation = backend.newOperationId()
        serverError = ""
        var note = skip || (pauseMode && savedMainNote) ? "" : noteField.text.trim()
        var chosen = skip ? {} : values
        if (pauseMode) {
            // Preserve any counts added from another surface while this panel is open.
            var edits = {}
            for (var key in chosen) {
                if (chosen[key] !== initialValues[key])
                    edits[key] = chosen[key]
            }
            var adjustedMinutes = minutes > 0 && minutes !== initialMinutes ? minutes : -1
            backend.stopSession(sessionId, edits, note, markDone === true && itemId !== "", adjustedMinutes, operation)
        } else if (mode === "done")
            backend.tickItem(itemId, chosen, note, operation)
        else if (mode === "edit")
            backend.editSession(sessionId, tick ? 0 : minutes, chosen, note, editVersion, operation)
        else
            backend.logSession(itemId, itemId === "" ? projectId : "", minutes, chosen, note,
                               itemId === "" ? epicId : "", logDay, operation)
    }

    Connections {
        target: backend
        function onSessionNoteEntriesLoaded(request, page, error) {
            if (!prompt.visible || request !== prompt.notesRequest) return
            prompt.notesLoading = false
            prompt.notesError = error
            if (error) return
            prompt.notes = (prompt.notesNext ? prompt.notes : []).concat(page.notes || [])
            prompt.notesNext = page.next || ""
            prompt.notesPreview = !!prompt.notesNext
        }
        function onRunningChanged() {
            if (prompt.visible) prompt.updateWorkedLimit()
        }
        function onSessionWriteFinished(ok, message, opId) {
            if (!prompt.waiting || opId !== prompt.operation)
                return
            prompt.operation = ""
            if (ok)
                prompt.win.sessionPromptVisible = false
            else
                prompt.serverError = message
        }
    }

    Flickable {
        id: scroller
        function submitForm() { prompt.save(false) }
        function cancelForm() { prompt.cancel() }
        anchors.fill: parent
        anchors.margins: 28
        clip: true
        contentWidth: width
        contentHeight: body.implicitHeight
        boundsBehavior: Flickable.StopAtBounds
        ScrollBar.vertical: ScrollBar {}

        ColumnLayout {
            id: body
            width: parent.width
            spacing: 18

            RowLayout {
                Layout.fillWidth: true
                spacing: 12
                Rectangle {
                    visible: prompt.color !== ""
                    width: 12
                    height: 12
                    radius: 6
                    color: prompt.color || "transparent"
                }
                ColumnLayout {
                    Layout.fillWidth: true
                    spacing: 2
                    Label {
                        text: prompt.pauseMode ? qsTr("PAUSE SESSION")
                            : prompt.mode === "done" ? qsTr("MARK DONE")
                            : prompt.mode === "edit" ? (prompt.tick ? qsTr("EDIT DONE") : qsTr("EDIT SESSION"))
                            : qsTr("ADD TIME")
                        color: prompt.win.muted
                        font.family: prompt.win.mono
                        font.pixelSize: 12
                        font.letterSpacing: 1.5
                    }
                    Label {
                        Layout.fillWidth: true
                        text: prompt.title
                        textFormat: Text.PlainText
                        color: prompt.win.text
                        font.pixelSize: 20
                        font.weight: Font.DemiBold
                        elide: Text.ElideRight
                    }
                }
            }

            ColumnLayout {
                objectName: "promptEpicChoices"
                visible: prompt.epicChoices.length > 0
                Layout.fillWidth: true
                spacing: 8
                Label {
                    text: qsTr("Epic")
                    color: prompt.win.muted
                    font.pixelSize: 13
                }
                Flow {
                    Layout.fillWidth: true
                    spacing: 8
                    ChoiceChip {
                        objectName: "promptNoEpicChip"
                        win: prompt.win
                        text: qsTr("No epic")
                        selected: prompt.epicId === ""
                        onClicked: prompt.epicId = ""
                    }
                    Repeater {
                        model: prompt.epicChoices
                        ChoiceChip {
                            required property var modelData
                            win: prompt.win
                            text: String(modelData.name || "")
                            selected: prompt.epicId === String(modelData.id)
                            onClicked: prompt.epicId = String(modelData.id)
                        }
                    }
                }
            }

            PromptMinutes {
                id: minutesBox
                prompt: prompt
                visible: prompt.pauseMode || prompt.needsMinutes
                Layout.fillWidth: true
            }

            Label {
                visible: !prompt.pauseMode || prompt.metrics.length > 0
                text: prompt.metrics.length > 0 ? qsTr("HOW DID IT GO?  ·  all optional") : qsTr("No metrics asked.")
                color: prompt.win.muted
                font.family: prompt.metrics.length > 0 ? prompt.win.mono : ""
                font.pixelSize: prompt.metrics.length > 0 ? 11 : 13
                font.letterSpacing: prompt.metrics.length > 0 ? 1.5 : 0
            }

            Repeater {
                model: prompt.metrics
                PromptMetricRow {
                    owner: prompt
                }
            }

            TextArea {
                id: noteField
                Layout.preferredHeight: 64
                wrapMode: TextEdit.Wrap
                textFormat: TextEdit.PlainText
                Keys.onPressed: event => FormKeys.multiline(event, noteField, scroller.submitForm, prompt.cancel)
                visible: !(prompt.sessionId && (prompt.mode === "edit" || prompt.pauseMode) && !!prompt.savedMainNote)
                objectName: "sessionNoteField"
                Layout.fillWidth: true
                placeholderText: qsTr("Note (optional)")
            }

            InlineNote {
                win: prompt.win
                session: prompt.noteSession
                visible: !!prompt.savedMainNote && !!prompt.sessionId && (prompt.mode === "edit" || prompt.pauseMode)
                buttonName: "editMainSessionNote"
                onSaved: session => Qt.callLater(prompt.applyNoteChange, session)
                onEditingChanged: if (editing) prompt.revealEditor(this)
            }

            PromptTimedNotes {
                id: notesBox
                prompt: prompt
                visible: (prompt.mode === "edit" || prompt.pauseMode) && !!prompt.sessionId
                Layout.fillWidth: true
            }

            Label {
                visible: prompt.serverError !== ""
                Layout.fillWidth: true
                text: prompt.serverError
                textFormat: Text.PlainText
                color: "#ef8068"
                wrapMode: Text.WordWrap
            }

            PromptActions {
                prompt: prompt
                visible: !prompt.editingEntry
                Layout.fillWidth: true
            }
        }
    }
}
