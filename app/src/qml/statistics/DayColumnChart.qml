import QtQuick
import QtQuick.Controls

// Minutes per day as columns: the planned minutes as a ghost column behind
// the minutes actually tracked. Hover shows the day with its capacity.
// Other pages reuse it with their own rows: `barColour(row)` tints each
// column, `showLines` draws each row's `floor` and `target` as ticks across
// its column, `labelOf(row, index)`, `tooltipOf(row)` and `tableOf(row)` /
// `tableHeads` replace the day texts, and `legend` ([{color, text}]) the
// tracked / planned legend. A click on a column emits `barClicked(row,
// index)`, a double click `barDoubleClicked`; `selectedIndex` outlines one.
// The axis reads "0", "45m", "1h", "1h 30m".
Rectangle {
    id: chart
    objectName: "dayChart"
    property var win
    property var tip
    property string title: ""
    property string subtitle: ""
    // stats.days rows: {day, minutes, planned_minutes, capacity_minutes, fulfilment_ratio}
    property var days: []
    property var barColour: null
    property var labelOf: null
    property var tooltipOf: null
    property var tableOf: null
    property var tableHeads: null
    property var legend: null
    property bool showLines: false
    // The outlined column, -1 for none.
    property int selectedIndex: -1
    signal barClicked(var row, int index)
    signal barDoubleClicked(var row, int index)
    readonly property real maximum: {
        var top = 30
        for (var i = 0; i < days.length; i++)
            top = Math.max(top, Number(days[i].minutes || 0), Number(days[i].planned_minutes || 0),
                           showLines ? Number(days[i].target || 0) : 0, showLines ? Number(days[i].floor || 0) : 0)
        // Round so each of the four grid lines lands on whole 15 or 60 minutes.
        var unit = (top > 240 ? 60 : 15) * 4
        return Math.ceil(top / unit) * unit
    }
    readonly property int axisLines: 4
    property bool tableMode: false
    readonly property var tableRows: days.slice().reverse().map(function(row) {
        if (typeof tableOf === "function") return tableOf(row)
        var d = Date.fromLocaleString(Qt.locale(), String(row.day), "yyyy-MM-dd")
        return [Qt.locale("en_US").toString(d, "ddd d MMM"), win.formatMinutes(row.minutes),
                row.planned_minutes > 0 ? win.formatMinutes(row.planned_minutes) : "—",
                win.formatMinutes(row.capacity_minutes)]
    })
    width: parent ? parent.width : 0
    height: 250
    radius: theme.radius
    color: win ? win.panel : "#1b1a17"
    border.color: win ? win.border : "#34312a"

    function axisText(minutes) {
        if (minutes <= 0)
            return "0"
        if (minutes < 60)
            return minutes + "m"
        var rest = minutes % 60
        return Math.floor(minutes / 60) + "h" + (rest ? " " + rest + "m" : "")
    }
    function dayLabel(index) {
        if (typeof labelOf === "function") return labelOf(days[index], index)
        var d = Date.fromLocaleString(Qt.locale(), String(days[index].day), "yyyy-MM-dd")
        if (days.length <= 7)
            return Qt.locale("en_US").toString(d, "ddd")
        var every = days.length <= 31 ? 4 : 14
        // The last day is labelled too, unless a regular label sits right before it.
        var last = index === days.length - 1 && index % every >= every / 2
        return (index % every === 0 || last) ? Qt.locale("en_US").toString(d, "d MMM") : ""
    }
    function tooltip(row) {
        if (typeof tooltipOf === "function") return tooltipOf(row)
        var d = Date.fromLocaleString(Qt.locale(), String(row.day), "yyyy-MM-dd")
        var parts = [Qt.locale("en_US").toString(d, "ddd d MMM"), win.formatMinutes(row.minutes)]
        if (row.planned_minutes > 0)
            parts.push(qsTr("planned %1").arg(win.formatMinutes(row.planned_minutes)))
        parts.push(qsTr("capacity %1").arg(win.formatMinutes(row.capacity_minutes)))
        return parts.join("  ·  ")
    }

    Row {
        x: 18
        y: 12
        spacing: 14
        Label {
            anchors.verticalCenter: parent.verticalCenter
            text: chart.title
            color: chart.win.text
            font.pixelSize: 15
            font.weight: Font.Medium
        }
        ChartModeToggle {
            id: modeToggle
            anchors.verticalCenter: parent.verticalCenter
            win: chart.win
            table: chart.tableMode
            onChosen: function(table) { chart.tableMode = table }
        }
    }
    ChartTable {
        visible: chart.tableMode
        anchors.fill: parent
        anchors.leftMargin: 18
        anchors.rightMargin: 18
        anchors.topMargin: 50
        anchors.bottomMargin: 12
        win: chart.win
        columns: chart.tableHeads || [qsTr("DAY"), qsTr("TRACKED"), qsTr("PLANNED"), qsTr("CAPACITY")]
        rows: chart.tableRows
    }
    Row {
        visible: !chart.tableMode
        anchors.right: parent.right
        anchors.rightMargin: 18
        y: 17
        spacing: 14
        Label {
            text: chart.subtitle
            textFormat: Text.PlainText
            color: chart.win.muted
            font.pixelSize: 12
        }
        Repeater {
            model: chart.legend || [{ color: theme.accent, text: qsTr("tracked") }, { color: "#45423b", text: qsTr("planned") }]
            Row {
                required property var modelData
                spacing: 6
                Rectangle {
                    width: 10
                    height: modelData.line ? 2 : 10
                    radius: modelData.line ? 0 : 2
                    color: modelData.color
                    anchors.verticalCenter: parent.verticalCenter
                }
                Label { text: modelData.text; textFormat: Text.PlainText; color: chart.win.muted; font.pixelSize: 12 }
            }
        }
    }
    Item {
        id: plot
        visible: !chart.tableMode
        anchors.fill: parent
        anchors.leftMargin: 58
        anchors.rightMargin: 18
        anchors.topMargin: 50
        anchors.bottomMargin: 34
        Repeater {
            model: chart.axisLines + 1
            Item {
                required property int index
                width: plot.width
                height: 1
                y: index * (plot.height - 1) / chart.axisLines
                Rectangle {
                    width: parent.width
                    height: 1
                    color: "#302e29"
                }
                Label {
                    x: -56
                    y: -7
                    width: 50
                    horizontalAlignment: Text.AlignRight
                    color: chart.win.muted
                    font.family: chart.win.mono
                    font.pixelSize: 10
                    text: chart.axisText(Math.round((chart.axisLines - index) * chart.maximum / chart.axisLines))
                }
            }
        }
        Row {
            anchors.fill: parent
            spacing: 2
            Repeater {
                model: chart.days
                Item {
                    id: column
                    required property var modelData
                    required property int index
                    width: (plot.width - Math.max(0, chart.days.length - 1) * 2) / Math.max(1, chart.days.length)
                    height: plot.height
                    Rectangle {
                        objectName: "chartSelectedColumn"
                        visible: chart.selectedIndex === column.index
                        anchors.fill: parent
                        anchors.topMargin: -4
                        radius: 4
                        color: "#14ffffff"
                        border.width: 1
                        border.color: chart.win.muted
                    }
                    Rectangle {
                        anchors.bottom: parent.bottom
                        anchors.horizontalCenter: parent.horizontalCenter
                        width: Math.max(3, Math.min(42, parent.width - 3))
                        height: plot.height * Number(column.modelData.planned_minutes || 0) / chart.maximum
                        radius: 3
                        color: "#45423b"
                    }
                    Rectangle {
                        anchors.bottom: parent.bottom
                        anchors.horizontalCenter: parent.horizontalCenter
                        width: Math.max(2, Math.min(30, parent.width > 12 ? parent.width - 7 : parent.width - 1))
                        height: plot.height * Number(column.modelData.minutes || 0) / chart.maximum
                        radius: 3
                        color: typeof chart.barColour === "function" ? chart.barColour(column.modelData) : theme.accent
                    }
                    Repeater {
                        model: chart.showLines ? ["floor", "target"] : []
                        Rectangle {
                            required property string modelData
                            readonly property var level: column.modelData[modelData]
                            visible: level !== null && level !== undefined && Number(level) > 0
                            anchors.horizontalCenter: parent.horizontalCenter
                            width: Math.max(4, Math.min(42, parent.width - 1))
                            height: modelData === "target" ? 2 : 1
                            y: plot.height - plot.height * Number(level || 0) / chart.maximum - height / 2
                            color: modelData === "target" ? chart.win.text : chart.win.muted
                            opacity: 0.85
                        }
                    }
                    Label {
                        anchors.top: parent.bottom
                        anchors.topMargin: 8
                        anchors.horizontalCenter: parent.horizontalCenter
                        color: chart.win.muted
                        font.family: chart.win.mono
                        font.pixelSize: 10
                        text: chart.dayLabel(column.index)
                    }
                    MouseArea {
                        objectName: "chartColumn_" + column.index
                        anchors.fill: parent
                        hoverEnabled: true
                        onClicked: chart.barClicked(column.modelData, column.index)
                        onDoubleClicked: chart.barDoubleClicked(column.modelData, column.index)
                        onEntered: {
                            if (!chart.tip)
                                return
                            chart.tip.text = chart.tooltip(column.modelData)
                            chart.tip.visible = true
                            var p = mapToItem(chart.win.contentItem, width / 2, 0)
                            chart.tip.x = Math.max(230, Math.min(chart.win.width - chart.tip.width - 10,
                                p.x - chart.tip.width / 2))
                            chart.tip.y = Math.max(10, p.y - chart.tip.height - 8)
                        }
                        onExited: {
                            if (chart.tip)
                                chart.tip.visible = false
                        }
                    }
                }
            }
        }
    }
}
