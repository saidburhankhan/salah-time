import QtQuick
import QtQuick.Controls
import QtQuick.Layouts
import "../controls"

// A goal's scope: "Counts" (include) and "Except" (exclude) pick lists.
// No Counts entries means all work; the Except list then starts with the
// projects that do not count as work (`in_all_work: false`), which the user
// may clear. `excludeTouched` tells whether that list is still the prefill.
ColumnLayout {
    id: editor
    property var win
    property var include: []
    property var exclude: []
    property bool excludeTouched: false
    // The Except list is the automatic not-work prefill (untouched).
    property bool prefilled: false
    // Shown under the lists, e.g. "Changes apply from this period."
    property string note: ""
    readonly property bool allWork: include.length === 0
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
    // A new goal (`fresh`) on all work starts with the prefill; an existing
    // goal shows its own lists.
    function load(includeList, excludeList, fresh) {
        include = copy(includeList)
        excludeTouched = false
        prefilled = !!fresh && include.length === 0
        exclude = prefilled ? notWork() : copy(excludeList)
    }
    function setInclude(list) {
        var wasAll = include.length === 0
        include = copy(list)
        if (excludeTouched)
            return
        if (include.length === 0 && !wasAll && exclude.length === 0) {
            exclude = notWork()
            prefilled = true
        } else if (include.length > 0 && wasAll && prefilled) {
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

    ScopePicker {
        objectName: "goalScopeCounts"
        Layout.fillWidth: true
        win: editor.win
        name: "include"
        title: qsTr("Counts")
        emptyText: qsTr("All work")
        entries: editor.include
        blocked: editor.exclude
        onEdited: entries => editor.setInclude(entries)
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
