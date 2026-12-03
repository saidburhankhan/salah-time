import QtQuick
import QtQuick.Controls
import QtQuick.Layouts
import "../controls"

// One pick list of a goal's scope ("Counts" or "Except"): the chosen
// projects, epics and routines as removable chips, and a "Choose" list of
// every live one grouped by project, with a search field once it is long.
// `alwaysOpen` (Counts) shows that list from the start as toggle chips,
// with no header or Choose button.
// `onlyProjects` (project ids, or null for every project) limits the list
// to a horizon's projects; an "Other project…" chip then reveals the rest
// (it stays open while an entry from there is chosen).
// Entries are GoalView ScopeEntry maps {kind, id, label, project_id}; the
// picker never writes them itself, it asks with `edited(entries)`.
ColumnLayout {
    id: picker
    property var win
    property string name: "include"
    property string title: ""
    property string emptyText: ""
    property var entries: []
    // Entries chosen in the other list: a target may not be in both.
    property var blocked: []
    property bool alwaysOpen: false
    property var onlyProjects: null
    property bool showOthers: false
    property bool choosing: false
    readonly property bool open: alwaysOpen || choosing
    property string query: ""
    signal edited(var entries)
    spacing: 6

    function key(entry) { return String(entry.kind) + ":" + String(entry.id) }
    function has(list, entry) {
        var k = key(entry)
        return (list || []).some(function(other) { return key(other) === k })
    }
    function toggle(entry) {
        var list = (entries || []).slice()
        if (has(list, entry))
            list = list.filter(function(other) { return key(other) !== key(entry) })
        else
            list.push(entry)
        edited(list)
    }
    function remove(entry) {
        edited((entries || []).filter(function(other) { return key(other) !== key(entry) }))
    }
    function prefix(entry) {
        return entry.kind === "epic" ? qsTr("Epic") + " · " : entry.kind === "routine" ? qsTr("Routine") + " · " : ""
    }

    // Live projects (not archived), each with its active epics and its
    // routines; routines without a project form a last group.
    readonly property var groups: {
        var routines = (backend.trackingItems || []).filter(function(item) { return item.repeat && item.repeat !== "none" })
        var routineEntry = function(item) {
            return { kind: "routine", id: String(item.id), label: String(item.title || ""), project_id: item.project_id ? String(item.project_id) : null }
        }
        var projects = (backend.projects || []).filter(function(p) { return !p.archived })
            .slice().sort(function(a, b) { return String(a.name || "").localeCompare(String(b.name || "")) })
        var list = projects.map(function(project) {
            var id = String(project.id)
            var options = [{ kind: "project", id: id, label: String(project.name || ""), project_id: id }]
            win.projectEpics(id, false).forEach(function(epic) {
                options.push({ kind: "epic", id: String(epic.id), label: String(epic.name || ""), project_id: id })
            })
            routines.filter(function(item) { return String(item.project_id || "") === id }).forEach(function(item) {
                options.push(routineEntry(item))
            })
            return { name: String(project.name || ""), color: String(project.color || ""), options: options,
                     inside: picker.onlyProjects === null || picker.onlyProjects.indexOf(id) >= 0 }
        })
        var loose = routines.filter(function(item) { return !item.project_id }).map(routineEntry)
        if (loose.length)
            list.push({ name: qsTr("No project"), color: "", options: loose, inside: picker.onlyProjects === null })
        // The horizon's projects first, in their own order.
        if (picker.onlyProjects !== null) {
            var rank = function(group) {
                var at = group.options.length ? picker.onlyProjects.indexOf(String(group.options[0].project_id || "")) : -1
                return group.inside && at >= 0 ? at : 100000
            }
            list = list.map(function(group, i) { return { group: group, i: i } })
                .sort(function(a, b) { return rank(a.group) - rank(b.group) || a.i - b.i })
                .map(function(pair) { return pair.group })
        }
        return list
    }
    // Groups outside `onlyProjects`, and whether one of their entries is chosen.
    readonly property var otherGroups: groups.filter(function(group) { return !group.inside })
    readonly property bool otherChosen: otherGroups.some(function(group) {
        return group.options.some(function(option) { return has(entries, option) })
    })
    readonly property bool othersOpen: onlyProjects === null || showOthers || otherChosen
    // Chosen entries no option offers (a removed epic, an archived
    // project): the open list shows them as removable chips above it.
    readonly property var orphans: {
        var keys = {}
        groups.forEach(function(group) { group.options.forEach(function(option) { keys[key(option)] = true }) })
        return (entries || []).filter(function(entry) { return !keys[key(entry)] })
    }
    readonly property var chipEntries: alwaysOpen ? orphans : (entries || [])
    readonly property int optionCount: groups.reduce(function(sum, group) { return sum + group.options.length }, 0)
    readonly property bool searchable: optionCount > 12
    // A group whose name matches keeps all its options.
    readonly property var shownGroups: {
        var q = searchable ? query.trim().toLowerCase() : ""
        var visibleGroups = groups.filter(function(group) { return group.inside || picker.othersOpen })
        if (q === "")
            return visibleGroups
        return visibleGroups.map(function(group) {
            if (group.name.toLowerCase().indexOf(q) >= 0)
                return group
            return { name: group.name, color: group.color, inside: group.inside, options: group.options.filter(function(option) {
                return option.label.toLowerCase().indexOf(q) >= 0
            }) }
        }).filter(function(group) { return group.options.length > 0 })
    }

    RowLayout {
        visible: !picker.alwaysOpen
        Layout.fillWidth: true
        spacing: 8
        Label {
            text: picker.title
            textFormat: Text.PlainText
            color: picker.win.text
            font.pixelSize: 13
            font.weight: Font.Medium
        }
        Label {
            objectName: "goalScopeEmpty_" + picker.name
            visible: (picker.entries || []).length === 0
            Layout.fillWidth: true
            text: picker.emptyText
            textFormat: Text.PlainText
            color: picker.win.muted
            font.pixelSize: 12
            elide: Text.ElideRight
        }
        Item {
            visible: (picker.entries || []).length > 0
            Layout.fillWidth: true
        }
        AppButton {
            objectName: "goalScopeChoose_" + picker.name
            win: picker.win
            implicitHeight: 30
            text: picker.choosing ? qsTr("Done") : qsTr("Choose")
            onClicked: {
                picker.choosing = !picker.choosing
                picker.query = ""
            }
        }
    }
    Flow {
        visible: picker.chipEntries.length > 0
        Layout.fillWidth: true
        spacing: 6
        Repeater {
            model: picker.chipEntries
            ChoiceChip {
                required property var modelData
                objectName: "goalScopeChip_" + picker.name + "_" + String(modelData.id)
                win: picker.win
                implicitHeight: 30
                selected: true
                dotColor: modelData.kind === "project" ? picker.win.projectColor(modelData.id) : "transparent"
                text: picker.prefix(modelData) + String(modelData.label || "") + "  ×"
                onClicked: picker.remove(modelData)
            }
        }
    }
    Rectangle {
        objectName: "goalScopeChooser_" + picker.name
        visible: picker.open
        Layout.fillWidth: true
        Layout.preferredHeight: chooser.implicitHeight + 20
        radius: theme.radius
        color: picker.win.panel
        border.color: picker.win.border
        ColumnLayout {
            id: chooser
            anchors.left: parent.left
            anchors.right: parent.right
            anchors.top: parent.top
            anchors.margins: 10
            spacing: 8
            TextField {
                objectName: "goalScopeSearch_" + picker.name
                visible: picker.searchable
                Layout.fillWidth: true
                placeholderText: qsTr("Search projects, epics and routines")
                text: picker.query
                onTextChanged: picker.query = text
            }
            Label {
                visible: picker.shownGroups.length === 0
                Layout.fillWidth: true
                text: picker.optionCount === 0 ? qsTr("No projects or routines yet.")
                    : picker.onlyProjects !== null && picker.query.trim() === "" ? qsTr("This horizon has no projects yet: pick one with Other project…, or turn on All work.")
                    : qsTr("Nothing matches.")
                textFormat: Text.PlainText
                color: picker.win.muted
                font.pixelSize: 12
            }
            Repeater {
                model: picker.shownGroups
                ColumnLayout {
                    id: group
                    required property var modelData
                    Layout.fillWidth: true
                    spacing: 4
                    Label {
                        text: group.modelData.inside || picker.onlyProjects === null ? group.modelData.name
                            : qsTr("%1  ·  not on this horizon").arg(group.modelData.name)
                        textFormat: Text.PlainText
                        color: picker.win.muted
                        font.pixelSize: 11
                    }
                    Flow {
                        Layout.fillWidth: true
                        spacing: 6
                        Repeater {
                            model: group.modelData.options
                            ChoiceChip {
                                required property var modelData
                                objectName: "goalScopeOption_" + picker.name + "_" + String(modelData.id)
                                win: picker.win
                                implicitHeight: 30
                                enabled: !picker.has(picker.blocked, modelData)
                                selected: picker.has(picker.entries, modelData)
                                dotColor: modelData.kind === "project" ? picker.win.projectColor(modelData.id) : "transparent"
                                text: modelData.kind === "project" ? qsTr("All of %1").arg(modelData.label)
                                    : picker.prefix(modelData) + modelData.label
                                onClicked: picker.toggle(modelData)
                            }
                        }
                    }
                }
            }
            ChoiceChip {
                objectName: "goalScopeOther_" + picker.name
                visible: picker.onlyProjects !== null && picker.otherGroups.length > 0 && !picker.otherChosen
                win: picker.win
                implicitHeight: 30
                selected: picker.showOthers
                text: picker.showOthers ? qsTr("Hide other projects") : qsTr("Other project…")
                onClicked: picker.showOthers = !picker.showOthers
            }
        }
    }
}
