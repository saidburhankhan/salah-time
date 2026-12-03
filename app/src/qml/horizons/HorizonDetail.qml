import QtQuick
import QtQuick.Controls
import QtQuick.Layouts
import "../controls"
import "../reports"
import "../statistics"
import "../reports/ReportText.js" as ReportText
import "../goals/GoalText.js" as GoalText

// The right side of the Horizons page: the selected horizon (item 14).
// 1. Header: name and Day N, outcome, a thin Day N / length progress bar,
//    the next checkpoint; Edit (small, neutral) top right and "Review
//    checkpoint" (the one primary) only while one is due.
// 2. Projects: the horizon's stored projects as chips.
// 3. Goals: a row each ("Counts: …", meter, state colour; "Needs Counts"
//    when its Counts are empty); a click on a row opens its trend inline
//    (goals.history as a line chart), a second click closes it.
// 4. The last 14 days' hours as a line chart (dots in the day's state
//    colour, floor and standard dashed), then "Open report →".
ColumnLayout {
    id: detail
    property var win
    property var tip
    property var horizon: ({})
    // horizon.get (its goals, ended ones too).
    property var info: ({})
    readonly property string horizonId: String(horizon.id || "")
    readonly property bool ended: !!horizon.ended_on
    readonly property bool started: horizon.day !== null && horizon.day !== undefined
    readonly property int due: Number(horizon.checkpoints_due || 0)
    readonly property var goals: info.goals ? Array.prototype.slice.call(info.goals) : []
    readonly property var activeGoals: goals.filter(g => !GoalText.ended(g, backend.todayDay))
    readonly property var projects: horizon.projects ? Array.prototype.slice.call(horizon.projects) : []
    readonly property var recent: {
        var r = backend.horizonRecent || {}
        return (r._request || {}).horizon_id === horizonId ? r : null
    }
    readonly property var recentRows: recent ? Array.prototype.slice.call(recent.periods || []) : []
    property string trendGoal: ""
    signal editRequested()
    objectName: "horizonDetail_" + horizonId
    spacing: 14

    function openReport() { win.openHorizonReport(horizonId, "horizon") }
    function toggleTrend(goal) {
        var id = String(goal.id)
        trendGoal = trendGoal === id ? "" : id
        backend.loadGoalHistory(trendGoal)
    }
    onHorizonIdChanged: if (trendGoal !== "") { trendGoal = ""; backend.loadGoalHistory("") }
    function minutesText(value) {
        var m = Math.round(Number(value || 0))
        if (m <= 0) return "0"
        if (m < 60) return m + "m"
        return Math.floor(m / 60) + "h" + (m % 60 ? " " + (m % 60) + "m" : "")
    }
    function settingsText() {
        var h = horizon
        if (!h.start_day) return ""
        var parts = [qsTr("From %1").arg(win.dateLabel(h.start_day))]
        if (h.ends_on) parts.push(qsTr("to %1").arg(win.dateLabel(h.ends_on)))
        parts.push(h.length_days && h.length_days <= h.checkpoint_every
            ? qsTr("checkpoints halfway and at the end")
            : qsTr("checkpoint every %1 d").arg(h.checkpoint_every))
        var size = Number(h.effective_block_days || h.block_days)
        parts.push(h.length_days && size >= h.length_days ? qsTr("1 block of %1 d").arg(size) : qsTr("blocks of %1 d").arg(size))
        return parts.join("  ·  ")
    }

    // 1. Header.
    Pane {
        objectName: "horizonHeader_" + detail.horizonId
        Layout.fillWidth: true
        padding: 18
        background: Card { win: detail.win }
        contentItem: ColumnLayout {
            spacing: 8
            RowLayout {
                Layout.fillWidth: true
                spacing: 12
                Label {
                    objectName: "horizonName_" + detail.horizonId
                    text: String(detail.horizon.name || "")
                    textFormat: Text.PlainText
                    elide: Text.ElideRight
                    Layout.maximumWidth: 420
                    color: detail.ended ? detail.win.muted : detail.win.text
                    font.pixelSize: 20
                    font.weight: Font.DemiBold
                }
                Label {
                    objectName: "horizonDay_" + detail.horizonId
                    text: ReportText.horizonDayText(detail.win, detail.horizon)
                        + (detail.horizon.block && !detail.ended ? "  ·  " + qsTr("Block %1").arg(detail.horizon.block) : "")
                    textFormat: Text.PlainText
                    color: detail.started && !detail.ended ? detail.win.text : detail.win.muted
                    font.pixelSize: 15
                    font.features: { "tnum": 1 }
                }
                Item { Layout.fillWidth: true }
                AppButton {
                    objectName: "horizonEdit_" + detail.horizonId
                    win: detail.win
                    compact: true
                    text: qsTr("Edit")
                    onClicked: detail.editRequested()
                }
            }
            Label {
                visible: !!detail.horizon.outcome
                Layout.fillWidth: true
                text: String(detail.horizon.outcome || "")
                textFormat: Text.PlainText
                wrapMode: Text.WordWrap
                color: "#c4c0b8"
                font.pixelSize: 14
                font.italic: true
            }
            // Day N of its length (an open-ended horizon has none).
            Rectangle {
                objectName: "horizonProgress_" + detail.horizonId
                readonly property real ratio: detail.horizon.length_days && detail.started
                    ? Math.max(0, Math.min(1, Number(detail.horizon.day) / Number(detail.horizon.length_days))) : 0
                visible: !!detail.horizon.length_days
                Layout.fillWidth: true
                Layout.topMargin: 2
                implicitHeight: 6
                radius: 3
                color: "#2a2823"
                Rectangle {
                    width: parent.width * parent.ratio
                    height: parent.height
                    radius: 3
                    color: detail.win.neutralMark
                }
            }
            Label {
                Layout.fillWidth: true
                text: detail.settingsText()
                textFormat: Text.PlainText
                wrapMode: Text.WordWrap
                color: detail.win.muted
                font.pixelSize: 12
            }
            RowLayout {
                Layout.fillWidth: true
                spacing: 10
                Label {
                    objectName: "horizonNext_" + detail.horizonId
                    Layout.fillWidth: true
                    text: detail.horizon.next_checkpoint
                        ? ReportText.checkpointText(detail.horizon.next_checkpoint) + "  ·  " + detail.win.dateLabel(detail.horizon.next_checkpoint.date)
                        : detail.ended ? qsTr("Ended: no more checkpoints") : qsTr("No checkpoint ahead")
                    textFormat: Text.PlainText
                    elide: Text.ElideRight
                    color: detail.win.text
                    font.pixelSize: 13
                }
                // The one primary, only while a checkpoint is due.
                AppButton {
                    objectName: "horizonReview_" + detail.horizonId
                    visible: detail.due > 0 || !!detail.horizon.final_review_due
                    win: detail.win
                    role: "primary"
                    compact: true
                    text: detail.due <= 1 ? qsTr("Review checkpoint") : qsTr("Review checkpoint (%1 due)").arg(detail.due)
                    onClicked: detail.win.openCheckpointFor(detail.horizonId)
                }
            }
        }
    }

    // 2. Projects.
    Pane {
        Layout.fillWidth: true
        padding: 18
        background: Card { win: detail.win }
        contentItem: ColumnLayout {
            spacing: 8
            Label {
                text: qsTr("Projects")
                color: detail.win.text
                font.pixelSize: 14
                font.weight: Font.Medium
            }
            Flow {
                objectName: "horizonProjects_" + detail.horizonId
                Layout.fillWidth: true
                spacing: 6
                Repeater {
                    model: detail.projects
                    Rectangle {
                        id: projectChip
                        required property var modelData
                        readonly property color tint: String(modelData.color || "") !== "" ? String(modelData.color) : detail.win.muted
                        objectName: "horizonProjectChip_" + detail.horizonId + "_" + String(modelData.id)
                        property string text: String(modelData.name || "")
                        implicitWidth: chipRow.implicitWidth + 18
                        implicitHeight: 26
                        radius: 13
                        color: detail.win.raised
                        border.color: detail.win.border
                        Row {
                            id: chipRow
                            anchors.centerIn: parent
                            spacing: 6
                            Rectangle {
                                width: 8
                                height: 8
                                radius: 4
                                anchors.verticalCenter: parent.verticalCenter
                                color: projectChip.tint
                            }
                            Label {
                                text: projectChip.text
                                textFormat: Text.PlainText
                                color: detail.win.text
                                font.pixelSize: 12
                            }
                        }
                    }
                }
                Label {
                    objectName: "horizonNoProjects_" + detail.horizonId
                    visible: detail.projects.length === 0
                    height: 26
                    verticalAlignment: Text.AlignVCenter
                    text: qsTr("No projects yet: add them with Edit.")
                    textFormat: Text.PlainText
                    color: detail.win.muted
                    font.pixelSize: 12
                }
            }
        }
    }

    // 3. Goals.
    Pane {
        Layout.fillWidth: true
        padding: 18
        background: Card { win: detail.win }
        contentItem: ColumnLayout {
            spacing: 10
            RowLayout {
                Layout.fillWidth: true
                Label {
                    text: qsTr("Goals")
                    color: detail.win.text
                    font.pixelSize: 14
                    font.weight: Font.Medium
                }
                Label {
                    objectName: "horizonGoalsTitle_" + detail.horizonId
                    Layout.fillWidth: true
                    text: detail.activeGoals.length === 0 ? qsTr("none yet")
                        : detail.activeGoals.length === 1 ? qsTr("1 goal  ·  click one for its trend")
                        : qsTr("%1 goals  ·  click one for its trend").arg(detail.activeGoals.length)
                    textFormat: Text.PlainText
                    color: detail.win.muted
                    font.pixelSize: 12
                }
            }
            Label {
                objectName: "horizonNoGoals_" + detail.horizonId
                visible: detail.activeGoals.length === 0
                Layout.fillWidth: true
                text: detail.ended ? qsTr("Its goals ended with it.")
                    : qsTr("Add a goal with Edit: what it counts, a day, week or month target, and an optional floor and ceiling.")
                textFormat: Text.PlainText
                wrapMode: Text.WordWrap
                color: detail.win.muted
                font.pixelSize: 12
            }
            Repeater {
                model: detail.activeGoals
                ColumnLayout {
                    id: goalEntry
                    required property var modelData
                    readonly property bool open: detail.trendGoal === String(modelData.id)
                    readonly property var history: open && backend.goalHistoryId === String(modelData.id)
                        ? Array.prototype.slice.call(backend.goalHistory || []).sort((a, b) => String(a.from).localeCompare(String(b.from))) : []
                    objectName: "horizonGoal_" + modelData.id
                    Layout.fillWidth: true
                    spacing: 6
                    function toggle() { detail.toggleTrend(modelData) }
                    Rectangle {
                        Layout.fillWidth: true
                        implicitHeight: goalLine.implicitHeight + 12
                        radius: 6
                        color: goalTap.hovered || goalEntry.open ? detail.win.hoverFill : "transparent"
                        HoverHandler { id: goalTap; cursorShape: Qt.PointingHandCursor }
                        TapHandler {
                            objectName: "horizonGoalTap_" + goalEntry.modelData.id
                            gesturePolicy: TapHandler.ReleaseWithinBounds
                            onTapped: goalEntry.toggle()
                        }
                        RowLayout {
                            id: goalLine
                            x: 6
                            y: 6
                            width: parent.width - 12
                            spacing: 8
                            GoalMeter {
                                Layout.fillWidth: true
                                win: detail.win
                                goal: goalEntry.modelData
                            }
                            Label {
                                objectName: "horizonGoalNeedsCounts_" + goalEntry.modelData.id
                                visible: GoalText.needsCounts(goalEntry.modelData)
                                text: qsTr("Needs Counts")
                                textFormat: Text.PlainText
                                color: detail.win.attentionText
                                font.pixelSize: 11
                                leftPadding: 6
                                rightPadding: 6
                                topPadding: 2
                                bottomPadding: 2
                                background: Rectangle {
                                    radius: 4
                                    color: detail.win.attentionFill
                                    border.color: detail.win.attentionBorder
                                }
                            }
                            Label {
                                text: goalEntry.open ? "▾" : "▸"
                                color: detail.win.muted
                                font.pixelSize: 12
                            }
                        }
                    }
                    Label {
                        visible: goalEntry.open && goalEntry.history.length === 0
                        Layout.leftMargin: 16
                        text: qsTr("Loading its periods…")
                        color: detail.win.muted
                        font.pixelSize: 12
                    }
                    LineChart {
                        objectName: "horizonGoalTrend_" + goalEntry.modelData.id
                        visible: goalEntry.open && goalEntry.history.length > 0
                        Layout.fillWidth: true
                        Layout.preferredHeight: 170
                        win: detail.win
                        tip: detail.tip
                        border.color: "transparent"
                        asLine: true
                        weekly: true
                        lineColour: detail.win.neutralMark
                        dotRadius: 3.5
                        targetColour: "#c4c0b8"
                        readonly property var rows: goalEntry.history
                        series: ({ name: GoalText.periodText(goalEntry.modelData, qsTr("Each day"), qsTr("Each week"), qsTr("Each month")),
                                   unit: goalEntry.modelData.metric_id ? "" : "min", rollup: "sum",
                                   points: rows.map(r => ({ day: r.from, value: r.value === null || r.value === undefined ? null : Number(r.value) })) })
                        targets: rows.map(r => r.target === null || r.target === undefined ? null : Number(r.target))
                        floors: rows.map(r => r.floor === null || r.floor === undefined ? null : Number(r.floor))
                        pointColours: rows.map(r => detail.win.stateTint(r.state, String(detail.win.muted)))
                        summaryText: qsTr("%1 of %2 reached").arg(rows.filter(r => GoalText.reached(r.state)).length).arg(rows.length)
                        labelOf: p => detail.win.shortDate(p.day)
                        axisFormat: goalEntry.modelData.metric_id ? null : (v => detail.minutesText(v))
                        valueFormat: v => GoalText.amount(detail.win, goalEntry.modelData, v)
                        tooltipOf: index => {
                            var r = rows[index]
                            var parts = [r.from === r.to ? detail.win.dateLabel(r.from) : detail.win.dateLabel(r.from) + " – " + detail.win.dateLabel(r.to),
                                         GoalText.amount(detail.win, goalEntry.modelData, r.value)]
                            if (r.target !== null && r.target !== undefined) parts.push(qsTr("standard %1").arg(GoalText.amount(detail.win, goalEntry.modelData, r.target)))
                            if (r.floor !== null && r.floor !== undefined) parts.push(qsTr("floor %1").arg(GoalText.amount(detail.win, goalEntry.modelData, r.floor)))
                            parts.push(GoalText.stateText(r.state))
                            return parts.join("  ·  ")
                        }
                    }
                }
            }
        }
    }

    // 4. The last 14 days, then the report.
    Pane {
        Layout.fillWidth: true
        padding: 18
        background: Card { win: detail.win }
        contentItem: ColumnLayout {
            spacing: 8
            RowLayout {
                Layout.fillWidth: true
                Label {
                    text: qsTr("Last 14 days")
                    color: detail.win.text
                    font.pixelSize: 14
                    font.weight: Font.Medium
                }
                Label {
                    Layout.fillWidth: true
                    text: detail.recent ? qsTr("%1 counted  ·  dashed: standard  ·  dotted: floor")
                                          .arg(detail.win.durationText(Number(detail.recent.minutes || 0))) : ""
                    textFormat: Text.PlainText
                    elide: Text.ElideRight
                    color: detail.win.muted
                    font.pixelSize: 12
                }
                AppButton {
                    objectName: "horizonOpenReport_" + detail.horizonId
                    win: detail.win
                    compact: true
                    flat: true
                    text: qsTr("Open report →")
                    onClicked: detail.openReport()
                }
            }
            Label {
                visible: !detail.recent
                text: backend.offlineMode ? qsTr("Connect to the daemon to see its hours.") : qsTr("Loading…")
                color: detail.win.muted
                font.pixelSize: 12
            }
            LineChart {
                objectName: "horizonRecentChart_" + detail.horizonId
                visible: !!detail.recent
                Layout.fillWidth: true
                Layout.preferredHeight: 190
                win: detail.win
                tip: detail.tip
                border.color: "transparent"
                color: "transparent"
                asLine: true
                lineColour: detail.win.neutralMark
                dotRadius: 4
                targetColour: "#c4c0b8"
                readonly property var rows: detail.recentRows
                series: ({ name: "", unit: "min", rollup: "sum",
                           points: rows.map(p => ({ day: p.from, value: p.from > backend.todayDay ? null : Number(p.minutes || 0) })) })
                pointColours: rows.map(p => p.colour ? detail.win.dayTint(p.colour, p.over, detail.win.muted) : "#4a4740")
                targets: rows.map(p => p.target === null || p.target === undefined ? null : Number(p.target))
                floors: rows.map(p => p.floor === null || p.floor === undefined ? null : Number(p.floor))
                showSummary: false
                showToggle: false
                axisFormat: v => detail.minutesText(v)
                valueFormat: v => detail.win.durationText(Math.round(v))
                // Every other day, counted back from the last one.
                xLabelOf: (p, index) => (rows.length - 1 - index) % 2 === 0 ? detail.win.shortDate(p.day) : ""
                tooltipOf: index => {
                    var p = rows[index]
                    var parts = [detail.win.dateLabel(p.from), detail.win.durationText(Number(p.minutes || 0))]
                    if (p.target !== null && p.target !== undefined) parts.push(qsTr("standard %1").arg(detail.win.durationText(Math.round(p.target))))
                    if (p.floor !== null && p.floor !== undefined) parts.push(qsTr("floor %1").arg(detail.win.durationText(Math.round(p.floor))))
                    if (p.colour) parts.push(GoalText.stateText(p.over ? "over" : p.colour))
                    return parts.join("  ·  ")
                }
            }
        }
    }
}
