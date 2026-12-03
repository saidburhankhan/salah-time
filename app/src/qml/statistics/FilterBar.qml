import QtQuick
import QtQuick.Controls
import QtQuick.Controls.Basic as Basic
import QtQuick.Layouts
import "../controls"

// The one filter bar of the Statistics page, shared by its Charts, Table and
// Notes tabs: Range, Projects, Epics, Tasks, Tags and Metrics. Duration and
// metric ranges are shown as removable chips. Every field is
// optional. `edited()` fires after any change; `query()` is the request filter.
ColumnLayout {
    id: bar
    property var win
    // 7, 28 or 90 days, or 0 for the custom from/to range.
    property bool showMetrics: true
    // Derived choices are filter-only. Trends uses the measure catalogue below.
    readonly property var filterMetrics: metricChoices.concat([
        { id: "distractions_per_hour", name: qsTr("Distractions per hour") }
    ])
    property bool showRange: true
    property bool showTags: true
    property int range: 28
    property string customFrom: ""
    property string customTo: ""
    // The last day of the current range as the server reported it; the
    // default end of a new Custom range.
    property string rangeTo: ""
    property string tagId: ""
    property string projectId: ""
    // An epic id, "none" (work outside any epic), or "" for all.
    property string epicId: ""
    property string itemId: ""
    // Duration bounds in minutes, -1 when unset.
    property int minutesMin: -1
    property int minutesMax: -1
    // {metric_id: {min, max}}; a missing bound is undefined.
    property var valueRanges: ({})
    // The metric range editor: "" closed, "minutes" or a metric id.
    property string editing: ""
    property string taskSearch: ""
    property string rangeError: ""
    readonly property var matchingTasks: taskChoices.filter(function(task) {
        return String(task.title || "").toLowerCase().includes(taskSearch.trim().toLowerCase())
    })
    readonly property var projectChoices: backend.projects || []
    // The epics of the shown projects, narrowed by the chosen project.
    readonly property var epicChoices: {
        var allowed = {}
        for (var i = 0; i < projectChoices.length; i++)
            allowed[String(projectChoices[i].id)] = true
        return (backend.epics || []).filter(function(epic) {
            var project = String(epic.project_id)
            return allowed[project] === true && (projectId === "" || project === projectId)
        })
    }
    readonly property var scopedTasks: (backend.reportItems || []).filter(function(item) {
        var project = String(item.project_id || "none")
        var epic = String(item.epic_id || "none")
        return (projectId === "" || project === projectId) && (epicId === "" || epic === epicId)
    })
    readonly property var taskChoices: scopedTasks.filter(function(item) {
        var ids = item.tag_ids || []
        return tagId === "" || (tagId === "none" ? ids.length === 0 : ids.indexOf(tagId) >= 0)
    })
    readonly property var tagChoices: {
        var tags = backend.tags || []
        if (projectId === "")
            return tags
        var ids = new Set()
        for (var task of scopedTasks)
            for (var id of task.tag_ids || [])
                ids.add(id)
        return tags.filter(function(tag) { return ids.has(tag.id) })
    }
    // Focus, quality, distractions and, with a project chosen, its own
    // metrics; otherwise every active metric.
    readonly property var metricChoices: {
        var list = []
        var seen = {}
        function add(metric) {
            if (!metric || metric.archived || seen[metric.id])
                return
            seen[metric.id] = true
            list.push(metric)
        }
        var builtins = ["focus", "quality", "distractions"]
        for (var i = 0; i < builtins.length; i++)
            add(win.metricById(builtins[i]) || (builtins[i] === "distractions" ? win.distractionMetric() : null))
        var project = win.projectById(projectId)
        if (project) {
            var links = project.metrics || []
            for (var j = 0; j < links.length; j++)
                add(links[j].metric || win.metricById(links[j].metric_id))
        } else {
            var all = backend.metrics || []
            for (var k = 0; k < all.length; k++)
                add(all[k])
        }
        return list
    }
    readonly property var activeChips: {
        var chips = []
        if (minutesMin >= 0 || minutesMax >= 0)
            chips.push({ key: "minutes", text: minutesMin === 0 && minutesMax < 0 ? qsTr("Duration recorded")
                : rangeText(qsTr("Duration"), minutesMin >= 0 ? minutesMin : undefined,
                            minutesMax >= 0 ? minutesMax : undefined, qsTr("m")) })
        for (var id in valueRanges) {
            var metric = win.metricById(id)
            var name = id === "distractions_per_hour" ? qsTr("Distractions/h")
                : metric ? String(metric.name) : id === "distractions" ? qsTr("Distractions") : id
            chips.push({ key: id, text: rangeText(name, valueRanges[id].min, valueRanges[id].max, "") })
        }
        return chips
    }
    signal edited()
    spacing: 14

    Connections {
        target: backend
        function onTagsLoaded() {
            if (bar.tagId && bar.tagId !== "none" && !backend.tags.some(tag => tag.id === bar.tagId))
                bar.setFilter("tag", "")
        }
    }
    function validDate(text) {
        return /^\d{4}-\d{2}-\d{2}$/.test(text) && !isNaN(Date.parse(text))
            && new Date(Date.parse(text)).toISOString().slice(0, 10) === text
    }
    function has(value) {
        return value !== undefined && value !== null && !isNaN(Number(value))
    }
    function rangeText(name, min, max, unit) {
        var suffix = unit || ""
        if (!has(min) && !has(max))
            return qsTr("%1 recorded").arg(name)
        if (has(min) && has(max))
            return Number(min) === Number(max) ? name + " = " + win.numberText(min) + suffix
                                               : name + " " + win.numberText(min) + "–" + win.numberText(max) + suffix
        if (has(min))
            return name + " ≥ " + win.numberText(min) + suffix
        return name + " ≤ " + win.numberText(max) + suffix
    }
    function query() {
        var q = {}
        if (range === 0 && validDate(customFrom) && validDate(customTo) && customFrom <= customTo) {
            q.from = customFrom
            q.to = customTo
        } else {
            q.days = range > 0 ? range : 28
        }
        if (tagId !== "")
            q.tag_id = tagId
        if (projectId !== "")
            q.project_id = projectId
        if (epicId !== "")
            q.epic_id = epicId
        if (itemId !== "")
            q.item_id = itemId
        if (minutesMin >= 0)
            q.minutes_min = minutesMin
        if (minutesMax >= 0)
            q.minutes_max = minutesMax
        var values = {}
        var any = false
        for (var id in valueRanges) {
            var bounds = {}
            if (has(valueRanges[id].min))
                bounds.min = Number(valueRanges[id].min)
            if (has(valueRanges[id].max))
                bounds.max = Number(valueRanges[id].max)
            values[id] = bounds
            any = true
        }
        if (any)
            q.values = values
        return q
    }
    function cancelDateRange() {
        rangeRow.fromField.text = customFrom
        rangeRow.toField.text = customTo
        rangeError = ""
    }
    function restore(query) {
        range = query.days || (query.from && query.to ? 0 : 28)
        customFrom = query.from || ""
        customTo = query.to || ""
        projectId = query.project_id || ""
        epicId = query.epic_id || ""
        itemId = query.item_id || ""
        tagId = query.tag_id || ""
        minutesMin = query.minutes_min ?? -1
        minutesMax = query.minutes_max ?? -1
        valueRanges = query.values || {}
    }
    function epicLabel(epic) {
        var project = win.projectById(epic.project_id)
        var name = win.reportLabel(String(epic.name || ""), epic.paused || project?.archived)
        return projectId === "" && project ? project.name + " · " + name : name
    }
    function taskLabel(task) {
        return win.reportLabel(String(task.title || ""), task.paused || win.projectById(task.project_id)?.archived)
    }
    // kind: "" (clear everything), "tag", "project", "epic" or "item".
    // A project, epic or tag change can make a selected task unavailable.
    function setFilter(kind, id) {
        if (kind === "tag") {
            tagId = id
            clearUnavailableTask()
        } else if (kind === "project") {
            projectId = id
            epicId = ""
            itemId = ""
        } else if (kind === "epic") {
            epicId = id
            clearUnavailableTask()
        } else if (kind === "item") {
            itemId = id
        } else {
            tagId = ""
            projectId = ""
            epicId = ""
            itemId = ""
        }
        edited()
    }
    function clearUnavailableTask() {
        if (itemId !== "" && !taskChoices.some(function(task) { return String(task.id) === itemId }))
            itemId = ""
    }
    function setRange(days) {
        rangeError = ""
        range = days
        edited()
    }
    function setCustom(from, to) {
        if (!validDate(from) || !validDate(to) || from > to || Date.parse(to) - Date.parse(from) >= 730 * 86400000) {
            rangeError = qsTr("Choose valid dates in order. The range can include up to 730 days.")
            return
        }
        rangeError = ""
        customFrom = from
        customTo = to
        range = 0
        edited()
    }
    function stepRange(direction) {
        var last = Date.parse(range === 0 ? customTo : backend.todayDay)
        if (isNaN(last)) return
        var day = 86400000
        var first = range === 0 ? Date.parse(customFrom) : last - (range - 1) * day
        var offset = direction * (last - first + day)
        setCustom(new Date(first + offset).toISOString().slice(0, 10),
                  new Date(last + offset).toISOString().slice(0, 10))
    }
    function startCustom() {
        if (!validDate(customFrom) || !validDate(customTo)) {
            var end = validDate(rangeTo) ? rangeTo : (backend.todayDay || Qt.formatDate(new Date(), "yyyy-MM-dd"))
            var last = new Date(end + "T12:00:00")
            var first = new Date(last)
            first.setDate(first.getDate() - 29)
            customTo = Qt.formatDate(last, "yyyy-MM-dd")
            customFrom = Qt.formatDate(first, "yyyy-MM-dd")
        }
        setCustom(customFrom, customTo)
    }
    // id: "minutes" or a metric id; min/max: numbers, or undefined/"" to
    // leave that side open. Both open removes the filter.
    function setMetricRange(id, min, max) {
        var low = min === "" ? undefined : min
        var high = max === "" ? undefined : max
        if (has(low) && has(high) && Number(low) > Number(high)) {
            var swap = low
            low = high
            high = swap
        }
        if (id === "minutes") {
            minutesMin = has(low) ? Math.max(0, Math.round(Number(low))) : -1
            minutesMax = has(high) ? Math.max(0, Math.round(Number(high))) : -1
        } else {
            var copy = {}
            for (var key in valueRanges)
                copy[key] = valueRanges[key]
            if (has(low) || has(high))
                copy[id] = { min: has(low) ? Number(low) : undefined, max: has(high) ? Number(high) : undefined }
            else
                delete copy[id]
            valueRanges = copy
        }
        editing = ""
        edited()
    }
    function requireMetric(id) {
        if (id === "minutes") {
            setMetricRange(id, 0, undefined)
            return
        }
        var ranges = Object.assign({}, valueRanges)
        ranges[id] = {}
        valueRanges = ranges
        editing = ""
        edited()
    }
    function removeChip(key) {
        setMetricRange(key, undefined, undefined)
    }
    function clearMetrics() {
        minutesMin = -1
        minutesMax = -1
        valueRanges = {}
        editing = ""
        edited()
    }
    function openEditor(id) {
        editing = id
        var low = id === "minutes" ? (minutesMin >= 0 ? minutesMin : undefined) : (valueRanges[id] || {}).min
        var high = id === "minutes" ? (minutesMax >= 0 ? minutesMax : undefined) : (valueRanges[id] || {}).max
        metricsRow.minField.text = has(low) ? String(low) : ""
        metricsRow.maxField.text = has(high) ? String(high) : ""
        metricsRow.minField.forceActiveFocus()
    }
    function editorHint() {
        if (editing === "minutes")
            return qsTr("minutes")
        if (editing === "distractions_per_hour")
            return qsTr("per hour")
        var metric = win.metricById(editing) || (editing === "distractions" ? win.distractionMetric() : null)
        if (!metric)
            return ""
        if (metric.kind === "scale")
            return qsTr("scale 1–%1").arg(metric.scale_max || 5)
        if (metric.kind === "check")
            return qsTr("0 = no, 1 = yes")
        return String(metric.unit || "")
    }
    function filterName() {
        var parts = []
        if (tagId === "none") {
            parts.push(qsTr("No tag"))
        } else if (tagId !== "") {
            var tag = win.tagById(tagId)
            if (tag)
                parts.push("# " + String(tag.name))
        }
        if (projectId !== "")
            parts.push(projectId === "none" ? qsTr("No project")
                : win.reportLabel(win.projectName(projectId), win.projectById(projectId)?.archived))
        if (epicId === "none")
            parts.push(qsTr("No epic"))
        else if (epicId !== "") {
            var epic = win.epicById(epicId)
            if (epic) parts.push(win.reportLabel(epic.name, epic.paused || win.projectById(epic.project_id)?.archived))
        }
        if (itemId !== "") {
            var task = (backend.reportItems || []).filter(function(t) { return String(t.id) === itemId })[0]
            if (task)
                parts.push(taskLabel(task))
        }
        return parts.join(" / ")
    }

    FilterRangeRow {
        id: rangeRow
        bar: bar
        Layout.fillWidth: true
    }

    FilterScopeRows {
        bar: bar
        Layout.fillWidth: true
    }

    FilterTasksRow {
        bar: bar
        Layout.fillWidth: true
    }

    FilterTagsRow {
        bar: bar
        Layout.fillWidth: true
    }

    FilterMetricsRow {
        id: metricsRow
        bar: bar
        Layout.fillWidth: true
    }
}
