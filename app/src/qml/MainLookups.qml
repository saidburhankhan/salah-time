import QtQuick

// Settings lists (projects, epics, tags, metrics) as plain lookups, the
// session prompt's metric list, and date and text formats. Reading backend.* inside these keeps the
// bindings that call them (through the window) live.
QtObject {
    id: lookups

    // Settings lists (projects, tags, metrics) as plain lookups. Reading
    // backend.* inside these keeps bindings that call them live.
    function projectById(id) {
        if (!id)
            return null
        var list = backend.projects || []
        for (var i = 0; i < list.length; i++) {
            if (String(list[i].id) === String(id))
                return list[i]
        }
        return null
    }
    function projectName(id) {
        var project = projectById(id)
        return project ? String(project.name || "") : ""
    }
    function projectColor(id) {
        var project = projectById(id)
        return project ? String(project.color || "#78909c") : "transparent"
    }
    function epicById(id) {
        if (!id)
            return null
        var list = backend.epics || []
        for (var i = 0; i < list.length; i++) {
            if (String(list[i].id) === String(id))
                return list[i]
        }
        return null
    }
    function reportLabel(name, archived) {
        return archived ? qsTr("%1 (archived)").arg(name) : name
    }
    function epicName(id) {
        var epic = epicById(id)
        return epic ? String(epic.name || "") : ""
    }
    // A project's epics, active first; finished ones only when asked for.
    function projectEpics(projectId, includeFinished) {
        if (!projectId)
            return []
        var list = (backend.epics || []).filter(function(e) {
            return String(e.project_id) === String(projectId) && (includeFinished || (!e.paused && e.status !== "finished"))
        })
        return list.sort(function(a, b) {
            return (a.status === "finished" ? 1 : 0) - (b.status === "finished" ? 1 : 0)
        })
    }
    function activeProjects() {
        return (backend.projects || []).filter(function(p) { return !p.archived })
    }
    function tagById(id) {
        var list = backend.tags || []
        for (var i = 0; i < list.length; i++) {
            if (String(list[i].id) === String(id))
                return list[i]
        }
        return null
    }
    function metricById(id) {
        var list = backend.metrics || []
        for (var i = 0; i < list.length; i++) {
            if (String(list[i].id) === String(id))
                return list[i]
        }
        return null
    }
    function metricKindText(metric) {
        if (!metric)
            return ""
        if (metric.kind === "scale")
            return qsTr("Scale 1–%1").arg(metric.scale_max || 5)
        if (metric.kind === "check")
            return qsTr("Yes / no")
        return metric.unit ? qsTr("Count · %1").arg(metric.unit) : qsTr("Count")
    }
    function projectSummary(project) {
        var parts = []
        var tagNames = (project.tag_ids || []).map(function(id) {
            var tag = tagById(id)
            return tag ? String(tag.name) : ""
        }).filter(function(name) { return name !== "" })
        if (tagNames.length > 0)
            parts.push(tagNames.join(", "))
        var metricNames = (project.metrics || []).map(function(link) {
            var metric = link.metric || metricById(link.metric_id)
            var name = metric ? String(metric.name) : String(link.metric_id)
            return name
        })
        parts.push(metricNames.length > 0 ? metricNames.join(", ") : qsTr("no metrics"))
        return parts.join("  ·  ")
    }
    function distractionMetric() {
        return metricById("distractions") || {
            id: "distractions", name: qsTr("Distractions"), unit: qsTr("times"), kind: "count"
        }
    }
    function promptMetrics(projectId, values, asked, editing) {
        var list = []
        var project = projectById(projectId)
        var seen = new Set()
        function add(metric) {
            if (!metric)
                return
            var id = String(metric.metric_id || metric.id)
            if (seen.has(id))
                return
            seen.add(id)
            list.push({ metric_id: id, name: String(metric.name || id),
                        unit: String(metric.unit || ""), kind: String(metric.kind || "scale"),
                        scale_max: metric.scale_max || 5 })
        }
        if (asked !== null && asked !== undefined) {
            for (var i = 0; i < asked.length; i++)
                add(asked[i])
        } else if (project) {
            var links = project.metrics || []
            for (var j = 0; j < links.length; j++) {
                var metric = links[j].metric || metricById(links[j].metric_id)
                if (metric && !metric.archived)
                    add(metric)
            }
        } else if (!projectId) {
            add(metricById("focus") || { id: "focus", name: qsTr("Focus"), kind: "scale", scale_max: 5 })
            add(metricById("quality") || { id: "quality", name: qsTr("Quality"), kind: "scale", scale_max: 5 })
            add(distractionMetric())
        }
        // Retain fields for recorded values even if the task's asks have changed.
        for (var key in (values || {}))
            add(key === "distractions" ? distractionMetric() : metricById(key))
        if (editing)
            add(distractionMetric())
        return list
    }
    function valuesText(values) {
        var parts = []
        for (var key in (values || {})) {
            var metric = metricById(key)
            var value = Number(values[key])
            if (metric && metric.kind === "check")
                parts.push(String(metric.name) + (value ? " ✓" : " ✗"))
            else
                parts.push((metric ? String(metric.name) : key) + " " + (Math.round(value * 10) / 10)
                    + (metric && metric.unit ? " " + metric.unit : ""))
        }
        return parts.join("  ·  ")
    }

    // Dates and text formats.
    function capitalized(s) { s = String(s || ""); return s.charAt(0).toUpperCase() + s.slice(1) }
    function weekdayId(d) { return ["sun", "mon", "tue", "wed", "thu", "fri", "sat"][d.getDay()] }
    function shortDate(value) {
        var d = value instanceof Date ? value : Date.fromLocaleString(Qt.locale(), String(value || ""), "yyyy-MM-dd")
        return Qt.locale("en_US").toString(d, "ddd d MMM")
    }
    // shortDate, with the year added when the date is not in `today`'s year
    // (default now): "Sat 5 May" this year, "Sat 5 May 2029" otherwise.
    function dateLabel(value, today) {
        var d = value instanceof Date ? value : Date.fromLocaleString(Qt.locale(), String(value || ""), "yyyy-MM-dd")
        var now = today instanceof Date ? today : new Date()
        if (isNaN(d.getTime()) || d.getFullYear() === now.getFullYear())
            return shortDate(d)
        return Qt.locale("en_US").toString(d, "ddd d MMM yyyy")
    }
    function joinedDetail(block, schedule) {
        var parts = []
        if (block) parts.push(block === "night" ? qsTr("Before Fajr") : capitalized(block))
        if (schedule) parts.push(schedule)
        return parts.join("  ·  ")
    }
    function calendarDate(offset) {
        var base = Date.fromLocaleString(Qt.locale(), backend.selectedDay || backend.todayDay, "yyyy-MM-dd")
        var first = new Date(base.getFullYear(), base.getMonth(), 1)
        var monday = (first.getDay() + 6) % 7
        return new Date(first.getFullYear(), first.getMonth(), 1 - monday + offset)
    }
    function monthStep(day, amount) {
        var d = day instanceof Date ? day : Date.fromLocaleString(Qt.locale(), String(day), "yyyy-MM-dd")
        var targetFirst = new Date(d.getFullYear(), d.getMonth() + amount, 1)
        var lastDay = new Date(targetFirst.getFullYear(), targetFirst.getMonth() + 1, 0).getDate()
        return new Date(targetFirst.getFullYear(), targetFirst.getMonth(), Math.min(d.getDate(), lastDay))
    }
    function iso(d) { return d.getFullYear() + "-" + String(d.getMonth() + 1).padStart(2, "0") + "-" + String(d.getDate()).padStart(2, "0") }
    function statsBounds(mode, anchor, from, to) {
        var a = new Date(anchor.getFullYear(), anchor.getMonth(), anchor.getDate()), first, last
        if (mode === "month") { first = new Date(a.getFullYear(), a.getMonth(), 1); last = new Date(a.getFullYear(), a.getMonth() + 1, 0) }
        else if (mode === "custom") { first = new Date(from.getFullYear(), from.getMonth(), from.getDate()); last = new Date(to.getFullYear(), to.getMonth(), to.getDate()); if (first > last) { var swap = first; first = last; last = swap } }
        else { var monday = (a.getDay() + 6) % 7; first = new Date(a.getFullYear(), a.getMonth(), a.getDate() - monday); last = new Date(first.getFullYear(), first.getMonth(), first.getDate() + 6) }
        return { from: iso(first), to: iso(last), first: first, last: last }
    }
    function formatElapsed(total) {
        return String(Math.floor(total / 60)).padStart(2, "0") + ":" + String(total % 60).padStart(2, "0")
    }
    function durationText(minutes) {
        minutes = Math.max(0, Math.round(Number(minutes || 0)))
        if (minutes < 60)
            return minutes + "m"
        return Math.floor(minutes / 60) + "h " + String(minutes % 60).padStart(2, "0") + "m"
    }
    function clockTime(iso) {
        var ms = Date.parse(String(iso || ""))
        return isNaN(ms) ? "" : Qt.formatTime(new Date(ms), "HH:mm")
    }
    function noteEntryText(entry) {
        return [clockTime(entry.at), String(entry.text || "")].filter(Boolean).join("  ")
    }
    // One decimal at most, no trailing ".0"; "—" without a value.
    function numberText(value) {
        if (value === null || value === undefined || isNaN(Number(value)))
            return "—"
        return String(Math.round(Number(value) * 10) / 10)
    }
    function formatMinutes(n) { n = Number(n || 0); return n >= 60 ? Math.floor(n / 60) + " h " + (n % 60) + " m" : n + " m" }
}
