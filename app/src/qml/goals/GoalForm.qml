import QtQuick
import QtQuick.Controls
import QtQuick.Layouts
import "../controls"

// Adds a goal for one scope: period, minutes or a metric, direction, and the
// tier (floor, target, ceiling in one row; no floor for an at-most goal).
// Nothing is required except a target above zero; floor and ceiling are
// optional, with floor <= target <= ceiling.
ColumnLayout {
    id: form
    function submitForm() { submit() }
    function cancelForm() { reset(); cancelled() }
    objectName: "goalForm"
    property var win
    // At most one of these is set; none means all work.
    property string projectId: ""
    property string epicId: ""
    property string itemId: ""
    // The metrics a goal here may use (the scope's asked metrics, or the
    // built-ins for all work).
    property var metricChoices: []
    property string period: "day"
    property string metricId: ""
    property string direction: "at_least"
    property string chosenName: ""
    readonly property bool metricAvailable: metricId === "" || metricChoices.some(metric => String(metric.id) === metricId)
    readonly property bool atMost: direction === "at_most"
    readonly property var floorValue: atMost ? null : boundValue(floorField.text)
    readonly property var ceilingValue: boundValue(ceilingField.text)
    readonly property bool canSubmit: metricAvailable && Number.isFinite(targetValue()) && targetValue() > 0
        && (floorValue === null || (Number.isFinite(floorValue) && floorValue >= 0 && floorValue <= targetValue()))
        && (ceilingValue === null || (Number.isFinite(ceilingValue) && ceilingValue >= targetValue()))
    signal added()
    signal cancelled()
    spacing: 8

    function reset() {
        period = "day"
        metricId = ""
        direction = "at_least"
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
        var fields = { period: period, target: value }
        if (itemId !== "") fields.item_id = itemId
        else if (epicId !== "") fields.epic_id = epicId
        else if (projectId !== "") fields.project_id = projectId
        if (metricId !== "") fields.metric_id = metricId
        if (metricId !== "" || atMost) fields.direction = direction
        if (floorValue !== null) fields.floor = floorValue
        if (ceilingValue !== null) fields.ceiling = ceilingValue
        backend.addGoal(fields)
        reset()
        added()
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
            model: form.metricChoices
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
}
