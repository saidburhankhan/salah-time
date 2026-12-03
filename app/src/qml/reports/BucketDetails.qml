import QtQuick
import QtQuick.Controls
import QtQuick.Layouts
import "../controls"
import "../statistics"

// The selected bucket: its goals against their tiers, its sessions (a day)
// and its hour of day.
Rectangle {
    id: details
    property var view
    component EmptyLine: ReportEmptyLine { win: details.view.win }
    objectName: "horizonBucketDetails"
    visible: !!view.selected
    Layout.fillWidth: true
    implicitHeight: detailsColumn.implicitHeight + 24
    radius: 6
    color: "transparent"
    border.color: view.win.border
    readonly property var sel: view.selected || { from: "", to: "" }
    readonly property var hours: (view.bucket || {}).by_hour || []
    readonly property var sessions: (view.bucket || {}).sessions || []
    ColumnLayout {
        id: detailsColumn
        x: 12
        y: 12
        width: parent.width - 24
        spacing: 8
        RowLayout {
            Layout.fillWidth: true
            Label {
                objectName: "horizonBucketTitle"
                Layout.fillWidth: true
                text: details.sel.from ? view.barText(details.sel) : ""
                textFormat: Text.PlainText
                color: view.win.text
                font.pixelSize: 14
                font.weight: Font.DemiBold
            }
            Label {
                text: details.sel.from === details.sel.to ? qsTr("double-click opens the day  ·  Esc clears") : qsTr("Esc clears")
                color: view.win.muted
                font.pixelSize: 11
            }
            AppButton {
                objectName: "horizonBucketClear"
                win: view.win
                text: "×"
                implicitWidth: 32
                Accessible.name: qsTr("Clear the selected bucket")
                onClicked: view.clearSelection()
            }
        }
        EmptyLine {
            visible: view.goals.length === 0
            text: qsTr("No goal of this horizon is live then.")
        }
        Repeater {
            model: details.sel.from ? view.goals : []
            GoalMeter {
                required property var modelData
                required property int index
                objectName: "horizonBucketGoal_" + modelData.id
                win: view.win
                goal: view.pointGoal(modelData, index, details.sel.from, details.sel.to)
            }
        }
        EmptyLine {
            objectName: "horizonBucketLoading"
            visible: !view.bucket
            text: qsTr("Loading…")
        }
        SessionList {
            win: details.view.win
            objectName: "horizonBucketSessions"
            visible: !!view.bucket && details.sel.from === details.sel.to && details.sessions.length > 0
            rows: details.sessions
        }
        EmptyLine {
            objectName: "horizonBucketNoSessions"
            visible: !!view.bucket && details.sel.from === details.sel.to && details.sessions.length === 0
            text: qsTr("No session counted that day.")
        }
        EmptyLine {
            objectName: "horizonBucketNoHours"
            visible: !!view.bucket && !details.hours.some(h => Number(h.minutes) > 0)
            text: qsTr("No timed session then.")
        }
        LineChart {
            objectName: "horizonBucketHours"
            visible: !!view.bucket && details.hours.some(h => Number(h.minutes) > 0)
            Layout.fillWidth: true
            Layout.preferredHeight: 170
            win: view.win
            tip: view.tip
            border.color: "transparent"
            color: "transparent"
            asLine: true
            lineColour: view.win.neutralMark
            dotRadius: 3.5
            series: ({ name: qsTr("Hour of day"), unit: "min", rollup: "sum",
                       points: details.hours.map(h => ({ day: String(h.hour), value: Number(h.minutes || 0) })) })
            pointColours: details.hours.map(h => view.win.neutralMark)
            showSummary: false
            axisFormat: v => view.minutesText(v)
            xLabelOf: (p, index) => index % 3 === 0 ? String(p.day).padStart(2, "0") : ""
            tooltipOf: index => String(details.hours[index].hour).padStart(2, "0") + ":00  ·  " + view.win.durationText(Number(details.hours[index].minutes || 0))
            tableHeads: [qsTr("HOUR"), qsTr("TIME")]
            tableOf: p => [String(p.day).padStart(2, "0") + ":00", view.win.formatMinutes(p.value)]
        }
    }
}
