import QtQuick
import QtQuick.Controls
import QtQuick.Layouts
import "../controls"
import "GoalText.js" as GoalText

// Adds a goal to a horizon (`horizonId`, required: every goal lives in one
// horizon): what it counts ("Counts", open from the start with every
// project of the horizon chosen, narrowed to some projects, epics or
// routines, "Other project…" for one outside it; or an explicit All work
// sent as `all_work: true`, and "Except"; nothing chosen keeps Add disabled), period, minutes or a metric, direction, an optional kind
// (growth, maintenance, process, limit) and the tier (floor, target, ceiling
// in one row; no floor for an at-most goal). Nothing is required except a
// target above zero; floor and ceiling are optional, with floor <= target <=
// ceiling. The form clears only once the server accepted the goal; a
// refusal stays on the form.
ColumnLayout {
    id: form
    function submitForm() { submit() }
    function cancelForm() { reset(); cancelled() }
    objectName: "goalForm"
    property var win
    // The horizon the new goal belongs to.
    property string horizonId: ""
    // The editor this form sits in starts the Counts list with its own
    // project, epic or routine (at most one is set); none starts at all work.
    property string projectId: ""
    property string epicId: ""
    property string itemId: ""
    // Without a starting scope, Counts starts with these entries: every
    // project on the horizon (none on a horizon without projects, so the
    // user must choose one or turn on All work).
    property var prefillInclude: []
    // The horizon's project ids: Counts picks from them, "Other project…"
    // from the rest (the server adds that project to the horizon). null: any.
    property var horizonProjects: null
    // The metrics a goal on that starting scope may use (its asked metrics,
    // or the built-ins for all work). Another scope asks the server's rule:
    // the metrics every counted entry asks.
    property var metricChoices: []
    readonly property var initialInclude: startEntries(projectId, epicId, itemId)
    readonly property var effectiveMetrics: GoalText.sameEntries(scopeEditor.include, initialInclude)
        ? metricChoices : askedMetrics(scopeEditor.include)
    property string period: "day"
    property string metricId: ""
    property string direction: "at_least"
    // "" (none), growth, maintenance, process or limit.
    property string kind: ""
    property bool pending: false
    property string errorText: ""
    property string chosenName: ""
    readonly property bool metricAvailable: metricId === "" || effectiveMetrics.some(metric => String(metric.id) === metricId)
    readonly property bool atMost: direction === "at_most"
    readonly property var floorValue: atMost ? null : boundValue(floorField.text)
    readonly property var ceilingValue: boundValue(ceilingField.text)
    readonly property bool canSubmit: !pending && horizonId !== "" && scopeEditor.chosen && metricAvailable && Number.isFinite(targetValue()) && targetValue() > 0
        && (floorValue === null || (Number.isFinite(floorValue) && floorValue >= 0 && floorValue <= targetValue()))
        && (ceilingValue === null || (Number.isFinite(ceilingValue) && ceilingValue >= targetValue()))
    signal added()
    signal cancelled()
    spacing: 8

    function startEntries(project, epic, item) {
        if (item !== "") {
            var task = (backend.trackingItems || []).find(function(entry) { return String(entry.id) === item })
            return [{ kind: "routine", id: item, label: task ? String(task.title || "") : qsTr("Routine"),
                      project_id: task && task.project_id ? String(task.project_id) : null }]
        }
        if (epic !== "") {
            var e = win.epicById(epic)
            return [{ kind: "epic", id: epic, label: e ? String(e.name || "") : qsTr("Epic"),
                      project_id: e ? String(e.project_id || "") : null }]
        }
        if (project !== "")
            return [{ kind: "project", id: project, label: win.projectName(project) || qsTr("Project"), project_id: project }]
        return []
    }
    // The metric ids one counted entry asks: a routine's own, else its
    // project's asked metrics (an epic's project's).
    function askedIds(entry) {
        var projectId = ""
        if (entry.kind === "routine") {
            var task = (backend.trackingItems || []).find(function(item) { return String(item.id) === String(entry.id) })
            if (task && task.metrics != null)
                return task.metrics.map(function(link) { return String(link.metric_id) })
            if (task && task.metric_ids)
                return task.metric_ids.map(String)
            projectId = task ? String(task.project_id || "") : String(entry.project_id || "")
        } else if (entry.kind === "epic") {
            var epic = win.epicById(entry.id)
            projectId = epic ? String(epic.project_id || "") : String(entry.project_id || "")
        } else {
            projectId = String(entry.id)
        }
        var project = win.projectById(projectId)
        return ((project && project.metrics) || []).map(function(link) { return String(link.metric_id) })
    }
    function askedMetrics(entries) {
        var ids = null
        if (entries.length === 0) {
            ids = (backend.metrics || []).filter(function(m) { return m.builtin }).map(function(m) { return String(m.id) })
        } else {
            entries.forEach(function(entry) {
                var asked = askedIds(entry)
                ids = ids === null ? asked : ids.filter(function(id) { return asked.indexOf(id) >= 0 })
            })
        }
        return (ids || []).map(function(id) { return win.metricById(id) }).filter(function(m) { return !!m && !m.archived })
    }
    function resetScope() {
        var start = startEntries(projectId, epicId, itemId)
        scopeEditor.load(start.length ? start : prefillInclude, [], true)
    }
    // Sibling goals may load after the form: refresh an untouched prefill.
    onPrefillIncludeChanged: if (!scopeEditor.touched) resetScope()
    onProjectIdChanged: resetScope()
    onEpicIdChanged: resetScope()
    onItemIdChanged: resetScope()
    Component.onCompleted: resetScope()

    function reset() {
        resetScope()
        period = "day"
        metricId = ""
        direction = "at_least"
        kind = ""
        errorText = ""
        floorField.text = ""
        targetField.text = ""
        ceilingField.text = ""
    }
    function targetValue() { return Number(String(targetField.text).replace(",", ".")) }
    // An empty bound is none.
    function boundValue(text) {
        var t = String(text).trim()
        return t === "" ? null : Number(t.replace(",", "."))
    }
    function submit() {
        var value = targetValue()
        if (!canSubmit)
            return
        var fields = { horizon_id: horizonId, period: period, target: value }
        // All work is explicit; otherwise the chosen Counts entries.
        if (scopeEditor.allWork) fields.all_work = true
        else fields.include = scopeEditor.include
        if (kind !== "") fields.kind = kind
        // An untouched all-work prefill is left to the server (the same
        // not-work projects); a cleared list is sent as [], truly all work.
        if (!(scopeEditor.allWork && scopeEditor.prefilled))
            fields.exclude = scopeEditor.exclude
        if (metricId !== "") fields.metric_id = metricId
        if (metricId !== "" || atMost) fields.direction = direction
        if (floorValue !== null) fields.floor = floorValue
        if (ceilingValue !== null) fields.ceiling = ceilingValue
        errorText = ""
        pending = true
        backend.addGoal(fields)
    }
    Connections {
        target: backend
        function onGoalWriteFinished(ok, message) {
            if (!form.pending) return
            form.pending = false
            if (!ok) {
                form.errorText = message
                return
            }
            form.reset()
            form.added()
        }
    }
    GoalScopeEditor {
        id: scopeEditor
        objectName: "goalScopeEditor"
        Layout.fillWidth: true
        win: form.win
        horizonProjects: form.horizonProjects
    }
    Flow {
        Layout.fillWidth: true
        spacing: 8
        ChoiceChip {
            objectName: "goalPeriod_day"
            win: form.win
            implicitHeight: 34
            text: qsTr("Day")
            selected: form.period === "day"
            onClicked: form.period = "day"
        }
        ChoiceChip {
            objectName: "goalPeriod_week"
            win: form.win
            implicitHeight: 34
            text: qsTr("Week")
            selected: form.period === "week"
            onClicked: form.period = "week"
        }
        ChoiceChip {
            objectName: "goalPeriod_month"
            win: form.win
            implicitHeight: 34
            text: qsTr("Month")
            selected: form.period === "month"
            onClicked: form.period = "month"
        }
    }
    Flow {
        Layout.fillWidth: true
        spacing: 8
        ChoiceChip {
            objectName: "goalWhat_minutes"
            win: form.win
            implicitHeight: 34
            text: qsTr("Minutes")
            selected: form.metricId === ""
            onClicked: form.metricId = ""
        }
        Repeater {
            model: form.effectiveMetrics
            ChoiceChip {
                required property var modelData
                objectName: "goalWhat_" + String(modelData.id)
                win: form.win
                implicitHeight: 34
                text: String(modelData.name || "")
                selected: form.metricId === String(modelData.id)
                onClicked: {
                    form.chosenName = String(modelData.name || modelData.id)
                    form.metricId = String(modelData.id)
                }
            }
        }
    }
    Label {
        visible: !form.metricAvailable
        Layout.fillWidth: true
        text: qsTr("%1 is unavailable. Choose another metric or Minutes.").arg(form.chosenName || form.metricId)
        textFormat: Text.PlainText
        wrapMode: Text.WordWrap
        color: form.win.muted
    }
    Flow {
        Layout.fillWidth: true
        spacing: 8
        ChoiceChip {
            objectName: "goalDirection_at_least"
            win: form.win
            implicitHeight: 34
            text: qsTr("At least")
            selected: form.direction === "at_least"
            onClicked: form.direction = "at_least"
        }
        ChoiceChip {
            objectName: "goalDirection_at_most"
            win: form.win
            implicitHeight: 34
            text: qsTr("At most")
            selected: form.direction === "at_most"
            onClicked: form.direction = "at_most"
        }
    }
    Flow {
        objectName: "goalKindChips"
        Layout.fillWidth: true
        spacing: 8
        Label {
            height: 34
            verticalAlignment: Text.AlignVCenter
            text: qsTr("Kind")
            textFormat: Text.PlainText
            color: form.win.muted
            font.pixelSize: 13
        }
        Repeater {
            model: GoalText.kinds()
            ChoiceChip {
                required property var modelData
                objectName: "goalKind_" + (modelData.id || "none")
                win: form.win
                implicitHeight: 34
                text: modelData.name
                selected: form.kind === modelData.id
                onClicked: form.kind = modelData.id
            }
        }
    }
    RowLayout {
        Layout.fillWidth: true
        spacing: 8
        TextField {
            id: floorField
            objectName: "goalNewFloor"
            visible: !form.atMost
            Layout.fillWidth: true
            placeholderText: qsTr("Floor (optional)")
            inputMethodHints: Qt.ImhFormattedNumbersOnly
            onAccepted: form.submit()
        }
        TextField {
            id: targetField
            objectName: "goalNewTarget"
            Layout.fillWidth: true
            placeholderText: form.metricId === "" ? qsTr("Target in minutes") : qsTr("Target")
            inputMethodHints: Qt.ImhFormattedNumbersOnly
            onAccepted: form.submit()
        }
        TextField {
            id: ceilingField
            objectName: "goalNewCeiling"
            Layout.fillWidth: true
            placeholderText: qsTr("Ceiling (optional)")
            inputMethodHints: Qt.ImhFormattedNumbersOnly
            onAccepted: form.submit()
        }
        AppButton {
            objectName: "goalAddButton"
            win: form.win
            primary: true
            text: qsTr("Add goal")
            enabled: form.canSubmit
            onClicked: form.submit()
        }
    }
    Label {
        objectName: "goalFormError"
        visible: form.errorText !== ""
        Layout.fillWidth: true
        text: form.errorText
        textFormat: Text.PlainText
        wrapMode: Text.WordWrap
        color: "#b5574a"
        font.pixelSize: 13
    }
}
