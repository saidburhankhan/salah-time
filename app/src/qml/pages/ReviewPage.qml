import QtQuick
import QtQuick.Controls
import QtQuick.Layouts
import "../controls"
import "../controls/FormKeys.js" as FormKeys
import "../statistics"
import "../goals/GoalText.js" as GoalText

// Weekly review: a Monday-based week picker, the computed summary and one
// optional reflection. Everything is optional; nothing is required to save.
ScrollView {
    id: page
    objectName: "reviewPage"
    required property var win
    readonly property var review: backend.review
    readonly property var summary: review.summary || null
    readonly property bool hasReview: !backend.offlineMode && review.week === week && summary !== null
    readonly property string currentWeek: backend.reviewWeekStart(backend.todayDay, 0)
    readonly property string lastFullWeek: backend.reviewWeekStart(backend.todayDay, -1)
    property string pickedWeek: ""
    readonly property string week: pickedWeek || lastFullWeek
    property var reflections: ({})
    property bool settingText: false
    readonly property var reflection: stateFor(week)
    readonly property bool dirty: reflection.text !== reflection.saved
    readonly property var goalsMet: (summary && summary.goals_met) || []
    // Every goal live in the week with each scored period's state.
    readonly property var weekGoals: (summary && summary.goals) || []
    readonly property int weekGoalsCount: summary ? (summary.goals_count ?? weekGoals.length) : 0
    // The week's goals grouped by their horizon, in the Horizons page order
    // (by first appearance for a horizon not loaded there).
    readonly property var goalGroups: {
        var order = (backend.horizons || []).map(h => String(h.id))
        var groups = []
        var byId = {}
        weekGoals.forEach(function(goal) {
            var id = String(goal.horizon_id || "")
            if (!byId[id]) {
                byId[id] = { id: id, name: String(goal.horizon_name || qsTr("No horizon")), goals: [] }
                groups.push(byId[id])
            }
            byId[id].goals.push(goal)
        })
        var rank = g => { var i = order.indexOf(g.id); return i < 0 ? order.length + groups.indexOf(g) : i }
        return groups.slice().sort((a, b) => rank(a) - rank(b))
    }
    readonly property int goalsMetCount: summary ? (summary.goals_met_count ?? goalsMet.length) : 0
    readonly property var noted: (summary && summary.sessions_with_notes) || []
    readonly property int notedCount: summary ? (summary.sessions_with_notes_count ?? noted.length) : 0
    readonly property bool notesArePreview: notedCount > noted.length || noted.some(row => row.notes_more === true)
    readonly property string noteQuery: notesSearch.text.trim()
    property int notesRequest: 0
    property var searchRows: []
    property string notesNext: ""
    property bool searchingNotes: false
    property bool previewSearch: false
    property string notesError: ""
    readonly property alias noteFilters: noteFilters
    readonly property bool scopedNotes: !!(noteFilters.projectId || noteFilters.epicId || noteFilters.itemId)
    readonly property bool searchAcrossWeek: !!noteQuery || (scopedNotes && notesArePreview)
    readonly property var matchingNotes: {
        var rows = searchAcrossWeek && !previewSearch ? searchRows : noted
        var query = noteQuery.toLowerCase()
        return rows.filter(function(session) {
            if (noteFilters.projectId && (session.project_id || "none") !== noteFilters.projectId) return false
            if (noteFilters.epicId && (session.epic_id || "none") !== noteFilters.epicId) return false
            if (noteFilters.itemId && session.item_id !== noteFilters.itemId) return false
            return !previewSearch || !query || String(session.note || "").toLowerCase().includes(query)
                || (session.notes || []).some(entry => String(entry.text || "").toLowerCase().includes(query))
        })
    }
    property var displayedNotes: []
    Binding {
        page.displayedNotes: page.matchingNotes
        when: !page.win.noteIsIn(page.contentItem)
        restoreMode: Binding.RestoreNone
    }
    clip: true
    contentWidth: availableWidth

    function stateFor(key) {
        return reflections[key] || { saved: "", text: "", pending: null }
    }
    function updateState(key, saved, text, pending) {
        var states = Object.assign({}, reflections)
        states[key] = { saved: saved, text: text, pending: pending }
        reflections = states
        if (key === week) showDraft()
    }
    function showDraft() {
        if (!noteField) return
        settingText = true
        var text = stateFor(week).text
        if (noteField.text !== text) {
            if (savedFade) savedFade.stop()
            if (savedLabel) savedLabel.opacity = 0
            noteField.text = text
        }
        settingText = false
    }
    function acceptReview() {
        if (!review.week || !review.summary) return
        var state = stateFor(review.week)
        var saved = String(review.note || "")
        var keepDraft = state.text !== state.saved || state.pending !== null
        updateState(review.week, saved, keepDraft ? state.text : saved, state.pending)
    }
    function cancelDraft() {
        var state = stateFor(week)
        if (state.pending === null) updateState(week, state.saved, state.saved, null)
    }
    function saveDraft() {
        var state = stateFor(week)
        if (!dirty || state.pending !== null) return
        updateState(week, state.saved, state.text, state.text)
        backend.saveReview(week, state.text)
    }
    function resetSearch() {
        ++notesRequest
        searchRows = []
        notesNext = ""
        notesError = ""
        searchingNotes = searchAcrossWeek && hasReview
        if (searchingNotes) noteSearchDelay.restart()
        else noteSearchDelay.stop()
    }
    function requestNotes(after) {
        searchingNotes = true
        notesError = ""
        backend.searchReviewNotes(++notesRequest, week, noteQuery, after)
    }
    function appendNotes(rows) {
        var merged = searchRows.slice()
        for (var row of rows) {
            var index = merged.findIndex(session => session.id === row.id)
            if (index < 0) {
                merged.push(row)
                continue
            }
            // A session's matching entries can span multiple pages.
            var entries = (merged[index].notes || []).slice()
            for (var note of row.notes || []) {
                if (!entries.some(entry => entry.id === note.id))
                    entries.push(note)
            }
            entries.sort((left, right) => String(left.at).localeCompare(String(right.at)))
            merged[index] = Object.assign({}, row, {notes: entries})
        }
        searchRows = merged
    }
    function open() {
        backend.loadReportItems()
        loadWeek()
    }
    function loadWeek() { if (week) backend.loadReview(week) }
    function shift(weeks) { setWeek(backend.reviewWeekStart(week, weeks)) }
    function setWeek(value) {
        if (!value || value > currentWeek) return
        pickedWeek = value
        loadWeek()
    }
    function weekText(start) {
        if (!start) return ""
        var from = Date.fromLocaleString(Qt.locale(), start, "yyyy-MM-dd")
        var to = new Date(from.getFullYear(), from.getMonth(), from.getDate() + 6)
        return win.shortDate(from) + " – " + win.shortDate(to)
    }
    function count(n, one, many) { return n === 1 ? one : many.arg(n) }
    function perHour(value) { return value === null || value === undefined ? "—" : win.numberText(value) }

    Timer {
        id: noteSearchDelay
        interval: 220
        onTriggered: page.requestNotes("")
    }
    Connections {
        target: backend
        function onReviewNotesLoaded(request, result, error, methodUnavailable) {
            if (request !== page.notesRequest) return
            page.searchingNotes = false
            page.previewSearch = methodUnavailable
            if (methodUnavailable) return
            page.notesError = error
            if (error) return
            page.appendNotes(result.rows || [])
            page.notesNext = String(result.next || "")
        }
        function onSessionWriteFinished(ok, message, op) { if (ok && page.visible) page.loadWeek() }
        function onReviewsInvalidated() { if (page.visible) page.open() }
        function onOfflineChanged() { if (page.visible) page.open() }
        function onTodayDayChanged() { if (page.visible) Qt.callLater(page.loadWeek) }
        function onReviewSaveFinished(ok, message, key, submitted) {
            var state = page.stateFor(key)
            if (state.pending !== submitted) return
            var saved = ok ? (submitted.trim() ? submitted : "") : state.saved
            var matches = state.text === submitted
            page.updateState(key, saved, ok && matches ? saved : state.text, null)
            if (ok && key === page.week && matches) savedFade.restart()
        }
    }
    onVisibleChanged: if (visible) open()
    onReviewChanged: { acceptReview(); resetSearch() }
    onNoteQueryChanged: resetSearch()
    onSearchAcrossWeekChanged: resetSearch()
    onWeekChanged: {
        showDraft()
        if (notesSearch) notesSearch.clear()
        if (savedFade) savedFade.stop()
        if (savedLabel) savedLabel.opacity = 0
    }
    Component.onCompleted: { acceptReview(); showDraft() }

    component SectionTitle: Label {
        color: page.win.text
        font.pixelSize: 16
        font.weight: Font.DemiBold
        textFormat: Text.PlainText
    }
    ColumnLayout {
        width: page.availableWidth
        spacing: 14

        ReviewWeekBar { page: page }

        Label {
            visible: !page.hasReview
            text: backend.offlineMode ? qsTr("Connect to the daemon to view the review.")
                : backend.busy ? qsTr("Loading review…") : qsTr("Review unavailable.")
            color: page.win.muted
        }

        ColumnLayout {
            visible: page.hasReview
            Layout.fillWidth: true
            spacing: 14

            GridLayout {
                Layout.fillWidth: true
                columns: page.availableWidth > 900 ? 2 : 1
                columnSpacing: 14
                rowSpacing: 14
                ReviewTotals {
                    page: page
                    objectName: "reviewByProject"
                    title: qsTr("Minutes by project")
                    rows: (page.summary && page.summary.by_project) || []
                }
                ReviewTotals {
                    page: page
                    objectName: "reviewByEpic"
                    title: qsTr("Minutes by epic")
                    byEpic: true
                    rows: (page.summary && page.summary.by_epic) || []
                }
            }

            ReviewFigures { page: page }

            ReviewGoalStates { page: page }

            ReviewGoalsMet { page: page }

            RowLayout {
                Layout.fillWidth: true
                SectionTitle {
                    objectName: "reviewNotesTitle"
                    Layout.fillWidth: true
                    text: qsTr("Sessions with notes") + "  ·  " + (page.scopedNotes || page.noteQuery
                        ? (page.previewSearch ? qsTr("%1 of %2 shown").arg(page.matchingNotes.length).arg(page.noted.length)
                            : qsTr("%1 matching shown").arg(page.matchingNotes.length))
                        : page.notedCount > page.noted.length
                            ? qsTr("%1 of %2").arg(page.noted.length).arg(page.notedCount) : page.notedCount)
                }
                ChoiceChip {
                    objectName: "reviewNotesFilterToggle"
                    win: page.win
                    text: qsTr("Filter notes")
                    selected: noteFilters.visible || page.scopedNotes
                    onClicked: noteFilters.visible = !noteFilters.visible
                }
            }
            FilterBar {
                id: noteFilters
                objectName: "reviewNotesFilters"
                Layout.fillWidth: true
                win: page.win
                visible: false
                showRange: false
                showTags: false
                showMetrics: false
            }
            TextField {
                id: notesSearch
                objectName: "reviewNotesSearch"
                Layout.fillWidth: true
                visible: page.notedCount > 0
                placeholderText: page.previewSearch && page.notesArePreview ? qsTr("Search notes shown here") : qsTr("Search notes")
                Accessible.name: placeholderText
                onAccepted: if (page.searchAcrossWeek) { noteSearchDelay.stop(); page.requestNotes("") }
            }
            Repeater {
                model: page.displayedNotes
                NoteRow {
                    required property var modelData
                    objectName: "reviewSession_" + modelData.id
                    win: page.win
                    session: modelData
                    onOpen: function(row) { page.win.editReportSession(Object.assign({}, row, {notes_more: row.notes_more || (!!page.noteQuery && !page.previewSearch)})) }
                }
            }
            Label {
                visible: page.searchingNotes || !!page.notesError || page.matchingNotes.length === 0
                Layout.fillWidth: true
                text: page.searchingNotes ? qsTr("Searching notes…") : page.notesError || ((page.noteQuery || page.scopedNotes)
                    ? (page.notesNext ? qsTr("No matches on the pages loaded so far.") : qsTr("No matching notes.")) : page.notedCount > 0
                        ? qsTr("No session previews available.") : qsTr("No sessions with notes this week."))
                textFormat: Text.PlainText
                wrapMode: Text.WordWrap
                color: page.win.muted
                font.pixelSize: 13
            }
            AppButton {
                objectName: "reviewMoreNotes"
                win: page.win
                visible: !!page.notesNext || !!page.notesError
                enabled: !page.searchingNotes
                text: page.notesError ? qsTr("Retry search") : qsTr("Load more matches")
                onClicked: page.requestNotes(page.notesNext)
            }

            Pane {
                Layout.fillWidth: true
                padding: 18
                background: Card { win: page.win }
                contentItem: ColumnLayout {
                    spacing: 10
                    SectionTitle { text: qsTr("Reflection") }
                    Label {
                        text: qsTr("Optional: what worked and what to change next week. Clear the text and save to remove it.")
                        color: page.win.muted
                        font.pixelSize: 13
                    }
                    TextArea {
                        id: noteField
                        Keys.onPressed: event => FormKeys.multiline(event, noteField, page.saveDraft, page.cancelDraft)
                        function submitForm() { page.saveDraft() }
                        function cancelForm() { page.cancelDraft() }
                        objectName: "reviewNote"
                        Layout.fillWidth: true
                        Layout.preferredHeight: 120
                        wrapMode: TextEdit.Wrap
                        textFormat: TextEdit.PlainText
                        onTextChanged: {
                            if (page.settingText || !page.week) return
                            savedFade.stop()
                            savedLabel.opacity = 0
                            var state = page.stateFor(page.week)
                            page.updateState(page.week, state.saved, text, state.pending)
                        }
                    }
                    // The reflection's one primary action, bottom right.
                    RowLayout {
                        Layout.fillWidth: true
                        spacing: 12
                        Item { Layout.fillWidth: true }
                        Label {
                            id: savedLabel
                            objectName: "reviewSaved"
                            text: qsTr("Saved")
                            opacity: 0
                            color: page.win.muted
                            font.pixelSize: 13
                            NumberAnimation on opacity {
                                id: savedFade
                                running: false
                                from: 1
                                to: 0
                                duration: 2500
                            }
                        }
                        AppButton {
                            objectName: "reviewSave"
                            win: page.win
                            role: "primary"
                            text: qsTr("Save")
                            enabled: page.dirty && page.reflection.pending === null
                            onClicked: page.saveDraft()
                        }
                    }
                }
            }
            Item { Layout.preferredHeight: 12 }
        }
    }
}
