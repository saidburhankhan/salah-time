import QtQuick
import QtQuick.Controls
import QtQuick.Layouts
import "../controls"

// A goal's scope: "Counts" (include) and "Except" (exclude) pick lists.
// Counts is open: every project with its epics and routines is a toggle
// chip, no "Choose" first. All work is never silent: it is an explicit
// toggle, and until Counts has an entry or All work is on the scope is not
// `chosen` (the forms keep their save button disabled and a hint says
// why). Turning All work on clears Counts and starts Except with the
// projects that do not count as work (`in_all_work: false`), which the
// user may clear; Except stays a compact list with its entries visible.
// `excludeTouched` tells whether that list is still the prefill.
// `horizonProjects` (project ids, or null) limits Counts to the horizon's
// projects, with "Other project…" for the rest; an entry from another
// project is named in a note: the server adds its project to the horizon.
// A goal with empty Counts (`none`) loads with nothing chosen, never as
// all work.
ColumnLayout {
    id: editor
    property var win
    property var include: []
    property var exclude: []
    property bool excludeTouched: false
    // The Except list is the automatic not-work prefill (untouched).
    property bool prefilled: false
    // The explicit All work toggle (no Counts entries).
    property bool allWork: false
    // The user changed Counts or All work since the last load.
    property bool touched: false
    // Shown under the lists, e.g. "Changes apply from this period."
    property string note: ""
    property var horizonProjects: null
    // Projects of the Counts entries that are not on the horizon yet.
    readonly property var outsideProjects: {
        if (horizonProjects === null) return []
        var seen = {}, out = []
        include.forEach(function(entry) {
            var id = String((entry.kind === "project" ? entry.id : entry.project_id) || "")
            if (id === "" || seen[id] || horizonProjects.indexOf(id) >= 0) return
            seen[id] = true
            out.push(win.projectName(id) || entry.label)
        })
        return out
    }
    readonly property bool chosen: include.length > 0 || allWork
    spacing: 8

    function notWork() {
        return (backend.projects || []).filter(function(p) { return !p.archived && p.in_all_work === false })
            .map(function(p) { return { kind: "project", id: String(p.id), label: String(p.name || ""), project_id: String(p.id) } })
            .sort(function(a, b) { return a.label.localeCompare(b.label) })
    }
    function copy(list) {
        return Array.prototype.slice.call(list || []).map(function(entry) {
            return { kind: String(entry.kind), id: String(entry.id), label: String(entry.label || ""),
                     project_id: entry.project_id === null || entry.project_id === undefined ? null : String(entry.project_id) }
        })
    }
    // A new goal (`fresh`) starts with the given Counts (possibly none:
    // nothing chosen yet); an existing goal shows its own lists, All work
    // on when it counts no entries.
    function load(includeList, excludeList, fresh, none) {
        include = copy(includeList)
        excludeTouched = false
        touched = false
        prefilled = false
        allWork = !fresh && !none && include.length === 0
        exclude = fresh ? [] : copy(excludeList)
    }
    function setInclude(list) {
        include = copy(list)
        touched = true
        if (include.length > 0 && allWork)
            setAllWork(false)
    }
    function setAllWork(on) {
        touched = true
        if (on === allWork)
            return
        allWork = on
        if (on) {
            include = []
            if (!excludeTouched || exclude.length === 0) {
                exclude = notWork()
                prefilled = true
                excludeTouched = false
            }
        } else if (prefilled && !excludeTouched) {
            exclude = []
            prefilled = false
        }
    }
    function setExclude(list) {
        exclude = copy(list)
        excludeTouched = true
        prefilled = false
    }
    // Projects may load after the form opened: refresh an untouched prefill.
    Connections {
        target: backend
        function onSettingsChanged() { if (editor.prefilled && !editor.excludeTouched) editor.exclude = editor.notWork() }
    }

    RowLayout {
        Layout.fillWidth: true
        spacing: 8
        Label {
            text: qsTr("Counts")
            textFormat: Text.PlainText
            color: editor.win.text
            font.pixelSize: 13
            font.weight: Font.Medium
        }
        Label {
            objectName: "goalScopeCountsSummary"
            Layout.fillWidth: true
            text: editor.allWork ? qsTr("every project, minus the Except list")
                : editor.include.length === 1 ? qsTr("1 chosen") : qsTr("%1 chosen").arg(editor.include.length)
            textFormat: Text.PlainText
            color: editor.win.muted
            font.pixelSize: 12
            elide: Text.ElideRight
        }
        ChoiceChip {
            objectName: "goalScopeAllWork"
            win: editor.win
            implicitHeight: 30
            selected: editor.allWork
            text: (editor.allWork ? "✓  " : "") + qsTr("All work")
            onClicked: editor.setAllWork(!editor.allWork)
        }
    }
    ScopePicker {
        objectName: "goalScopeCounts"
        visible: !editor.allWork
        Layout.fillWidth: true
        win: editor.win
        name: "include"
        title: qsTr("Counts")
        alwaysOpen: true
        entries: editor.include
        blocked: editor.exclude
        onlyProjects: editor.horizonProjects
        onEdited: entries => editor.setInclude(entries)
    }
    Label {
        objectName: "goalScopeOutsideNote"
        visible: !editor.allWork && editor.outsideProjects.length > 0
        Layout.fillWidth: true
        text: editor.outsideProjects.length === 1
            ? qsTr("%1 is not on this horizon yet: saving adds it to the horizon's projects.").arg(editor.outsideProjects[0])
            : qsTr("%1 are not on this horizon yet: saving adds them to the horizon's projects.").arg(editor.outsideProjects.join(", "))
        textFormat: Text.PlainText
        wrapMode: Text.WordWrap
        color: editor.win.attentionText
        font.pixelSize: 12
    }
    Label {
        objectName: "goalScopeHint"
        visible: !editor.chosen
        Layout.fillWidth: true
        text: qsTr("Choose what this goal counts, or turn on All work.")
        textFormat: Text.PlainText
        wrapMode: Text.WordWrap
        color: editor.win.stateYellow
        font.pixelSize: 12
    }
    ScopePicker {
        objectName: "goalScopeExcept"
        Layout.fillWidth: true
        win: editor.win
        name: "exclude"
        title: qsTr("Except")
        emptyText: editor.allWork ? qsTr("Nothing — truly all work") : qsTr("Nothing")
        entries: editor.exclude
        blocked: editor.include
        onEdited: entries => editor.setExclude(entries)
    }
    RowLayout {
        visible: editor.prefilled && editor.exclude.length > 0
        Layout.fillWidth: true
        spacing: 8
        Label {
            objectName: "goalScopePrefillNote"
            Layout.fillWidth: true
            text: qsTr("Prefilled with the projects that don't count as work.")
            textFormat: Text.PlainText
            wrapMode: Text.WordWrap
            color: editor.win.muted
            font.pixelSize: 12
        }
        AppButton {
            objectName: "goalScopeClearExcept"
            win: editor.win
            implicitHeight: 30
            text: qsTr("Clear")
            onClicked: editor.setExclude([])
        }
    }
    Label {
        visible: editor.note !== ""
        Layout.fillWidth: true
        text: editor.note
        textFormat: Text.PlainText
        wrapMode: Text.WordWrap
        color: editor.win.muted
        font.pixelSize: 12
    }
}
