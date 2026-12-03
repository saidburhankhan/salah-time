import QtQuick
import QtQuick.Controls

// One metric over the range. Averages (scales) are a line through the days
// that have a value, with gaps where a day has none; sums (counts, checks)
// are a column per day. `targets` (one per point, null for none) draws a
// muted stepped target line; `pointColours` (one per point) tints the dots;
// `summaryText` replaces the total / average on the right; `labelOf(point)`
// labels the first and last point under a weekly chart.
// Reports and Today add (all optional, off by default): `floors` (a second,
// dotted reference line, stepped like `targets`), `targetColour` /
// `lineColour` / `dotRadius`, `xLabelOf(point, index)` (a label under each
// point it names), `selectable` with `selectedIndex` and the signals
// `pointClicked(index)` / `pointDoubleClicked(index)` (a hit column per
// point, named `linePoint_<index>`), `tooltipOf(index)` with `tip`,
// `tableHeads` / `tableOf(point, index)` for the Table view, and
// `valueFormat(value)` naming a lone point's value and its reference lines,
// `showToggle` / `showSummary` to hide the Chart / Table switch or the total.
Rectangle {
    id: chart
    property var win
    // stats.series row: {metric_id, name, unit, rollup, points: [{day, value|null}]}
    property var series: ({})
    property var targets: []
    property var pointColours: []
    property string summaryText: ""
    property var labelOf: null
    // Optional `axisFormat(value)` for the y axis top (e.g. "1h 30m").
    property var axisFormat: null
    // The y axis top: a scale's maximum, otherwise the data's.
    property real ceiling: 0
    property var floors: []
    property color targetColour: win ? win.muted : "#8f8a80"
    property color lineColour: theme.accent
    property real dotRadius: 2.5
    property var xLabelOf: null
    property bool selectable: false
    property int selectedIndex: -1
    property var tip: null
    property var tooltipOf: null
    property var tableHeads: null
    property var tableOf: null
    property var valueFormat: null
    property bool showToggle: true
    // The total / average (or summaryText) on the right.
    property bool showSummary: true
    signal pointClicked(int index)
    signal pointDoubleClicked(int index)
    // The colour each drawn dot gets (tests and legends read it).
    readonly property var dotColours: points.map((p, i) => String(pointColours[i] || lineColour))
    readonly property var points: series.points || []
    readonly property var present: points.filter(function(p) { return p.value !== null && p.value !== undefined })
    readonly property real yTop: {
        if (ceiling > 0)
            return ceiling
        var top = 1
        for (var i = 0; i < present.length; i++)
            top = Math.max(top, Number(present[i].value))
        for (var t = 0; t < targets.length; t++)
            if (targets[t] !== null && targets[t] !== undefined) top = Math.max(top, Number(targets[t]))
        for (var f = 0; f < floors.length; f++)
            if (floors[f] !== null && floors[f] !== undefined) top = Math.max(top, Number(floors[f]))
        return top
    }
    property var weightedAverage: null
    readonly property var summary: {
        if (series.rollup === "avg") return weightedAverage
        if (present.length === 0)
            return 0
        var sum = 0
        for (var i = 0; i < present.length; i++)
            sum += Number(present[i].value)
        return sum
    }
    property bool weekly: false
    property bool tableMode: false
    // Draw a sum as a line over the days instead of a column per day.
    property bool asLine: false
    readonly property var tableRows: typeof tableOf === "function"
        ? points.map((p, i) => tableOf(p, i)).reverse()
        : points.slice().reverse().map(function(p) {
        var d = Date.fromLocaleString(Qt.locale(), String(p.day), "yyyy-MM-dd")
        return [Qt.locale("en_US").toString(d, "ddd d MMM"),
                p.value === null || p.value === undefined ? "—" : format(p.value)]
    })
    height: 190
    radius: theme.radius
    color: win.panel
    border.color: win.border

    // A value as the axis and the lone-point labels show it.
    function valueText(value) {
        if (typeof valueFormat === "function") return valueFormat(value)
        if (typeof axisFormat === "function") return axisFormat(value)
        return format(value)
    }
    function format(value) {
        var rounded = Math.round(Number(value) * 10) / 10
        return String(rounded) + (series.unit ? " " + series.unit : "")
    }

    onPointsChanged: canvas.requestPaint()
    onWidthChanged: canvas.requestPaint()
    onYTopChanged: canvas.requestPaint()
    onAsLineChanged: canvas.requestPaint()
    onTargetsChanged: canvas.requestPaint()
    onPointColoursChanged: canvas.requestPaint()
    onFloorsChanged: canvas.requestPaint()
    onSelectedIndexChanged: canvas.requestPaint()
    onHeightChanged: canvas.requestPaint()

    Row {
        x: 18
        y: 11
        spacing: 12
        Label {
            anchors.verticalCenter: parent.verticalCenter
            text: String(chart.series.name || "")
            textFormat: Text.PlainText
            color: chart.win.text
            font.pixelSize: 15
            font.weight: Font.Medium
        }
        ChartModeToggle {
            visible: chart.showToggle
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
        anchors.topMargin: 46
        anchors.bottomMargin: 10
        win: chart.win
        columns: chart.tableHeads || [chart.weekly ? qsTr("WEEK OF") : qsTr("DAY"), String(chart.series.name || "").toUpperCase()]
        rows: chart.tableRows
    }
    Label {
        visible: chart.showSummary
        anchors.right: parent.right
        anchors.rightMargin: 18
        y: 15
        text: chart.summaryText !== "" ? chart.summaryText
            : chart.weekly ? qsTr("%1 of %2 weeks with values").arg(chart.present.length).arg(chart.points.length)
            : chart.summary == null && chart.present.length > 0 ? "—"
            : chart.present.length === 0 ? qsTr("no values")
            : (chart.series.rollup === "avg" ? qsTr("avg %1") : qsTr("total %1")).arg(chart.format(chart.summary))
        textFormat: Text.PlainText
        color: chart.summaryText !== "" || chart.weekly || chart.present.length === 0 ? chart.win.muted : theme.accent
        font.family: chart.win.mono
        font.pixelSize: 13
    }
    Label {
        visible: !chart.tableMode
        x: typeof chart.axisFormat === "function" ? 2 : 12
        y: 44
        width: typeof chart.axisFormat === "function" ? 44 : 30
        horizontalAlignment: Text.AlignRight
        textFormat: Text.PlainText
        text: typeof chart.axisFormat === "function" ? chart.axisFormat(chart.yTop) : chart.format(chart.yTop).split(" ")[0]
        color: chart.win.muted
        font.family: chart.win.mono
        font.pixelSize: 10
    }
    Label {
        visible: !chart.tableMode
        x: typeof chart.axisFormat === "function" ? 2 : 12
        anchors.bottom: parent.bottom
        anchors.bottomMargin: 18
        width: typeof chart.axisFormat === "function" ? 44 : 30
        horizontalAlignment: Text.AlignRight
        text: "0"
        color: chart.win.muted
        font.family: chart.win.mono
        font.pixelSize: 10
    }
    // A label under each point `xLabelOf` names.
    Item {
        visible: typeof chart.xLabelOf === "function" && !chart.tableMode
        anchors.left: canvas.left
        anchors.right: canvas.right
        anchors.bottom: parent.bottom
        anchors.bottomMargin: 5
        height: 14
        Repeater {
            model: typeof chart.xLabelOf === "function" ? chart.points.length : 0
            Label {
                required property int index
                x: canvas.xAt(index) - width / 2
                width: 80
                horizontalAlignment: Text.AlignHCenter
                text: chart.xLabelOf(chart.points[index], index) || ""
                textFormat: Text.PlainText
                color: chart.win.muted
                font.family: chart.win.mono
                font.pixelSize: 10
            }
        }
    }
    Row {
        visible: chart.weekly && typeof chart.xLabelOf !== "function" && !chart.tableMode && chart.points.length > 0
        anchors.left: canvas.left
        anchors.right: canvas.right
        anchors.bottom: parent.bottom
        anchors.bottomMargin: 5
        Repeater {
            model: !chart.weekly ? [] : chart.points.length <= 1 ? chart.points : [chart.points[0], chart.points[chart.points.length - 1]]
            Label {
                required property var modelData
                required property int index
                width: parent.width / Math.min(2, chart.points.length)
                text: typeof chart.labelOf === "function" ? chart.labelOf(modelData) : chart.win.shortDate(modelData.day)
                textFormat: Text.PlainText
                color: chart.win.muted
                horizontalAlignment: chart.points.length === 1 ? Text.AlignHCenter : index ? Text.AlignRight : Text.AlignLeft
                font.family: chart.win.mono
                font.pixelSize: 11
            }
        }
    }
    Canvas {
        id: canvas
        visible: !chart.tableMode
        anchors.fill: parent
        anchors.leftMargin: 50
        anchors.rightMargin: 18
        anchors.topMargin: 50
        anchors.bottomMargin: 24
        function xAt(i) {
            var n = chart.points.length
            return n <= 1 ? width / 2 : 3 + i * (width - 6) / (n - 1)
        }
        function yAt(v) { return height - 3 - (height - 6) * Math.min(1, Number(v) / chart.yTop) }
        function stepLine(ctx, levels, colour, dash) {
            var n = chart.points.length
            if (!levels.length) return
            ctx.strokeStyle = String(colour)
            ctx.lineWidth = 1
            ctx.setLineDash(dash)
            ctx.beginPath()
            var on = false
            for (var k = 0; k < n; k++) {
                var level = levels[k]
                if (level === null || level === undefined) { on = false; continue }
                var half = n === 1 ? width / 2 : (width - 6) / (n - 1) / 2
                if (!on) ctx.moveTo(Math.max(0, xAt(k) - half), yAt(level))
                else ctx.lineTo(xAt(k) - half, yAt(level))
                ctx.lineTo(Math.min(width, xAt(k) + half), yAt(level))
                on = true
            }
            ctx.stroke()
            ctx.setLineDash([])
        }
        onPaint: {
            var ctx = getContext("2d")
            ctx.reset()
            var n = chart.points.length
            if (n === 0)
                return
            ctx.strokeStyle = "#302e29"
            ctx.lineWidth = 1
            for (var g = 0; g <= 2; g++) {
                var gy = Math.round(g * (height - 1) / 2) + 0.5
                ctx.beginPath()
                ctx.moveTo(0, gy)
                ctx.lineTo(width, gy)
                ctx.stroke()
            }
            stepLine(ctx, chart.targets, chart.targetColour, [4, 3])
            stepLine(ctx, chart.floors, chart.win.muted, [1, 3])
            if (chart.selectable && chart.selectedIndex >= 0 && chart.selectedIndex < n) {
                var band = n === 1 ? 24 : Math.max(8, (width - 6) / (n - 1))
                ctx.fillStyle = "rgba(255,255,255,0.06)"
                ctx.fillRect(xAt(chart.selectedIndex) - band / 2, 0, band, height)
            }
            if (chart.series.rollup !== "avg" && !chart.asLine) {
                var slot = width / n
                var barWidth = Math.max(2, Math.min(24, slot - 3))
                ctx.fillStyle = String(theme.accent)
                for (var b = 0; b < n; b++) {
                    var amount = chart.points[b].value
                    if (amount === null || amount === undefined || Number(amount) <= 0)
                        continue
                    var barTop = yAt(amount)
                    ctx.fillRect(b * slot + (slot - barWidth) / 2, barTop, barWidth, height - barTop)
                }
                return
            }
            ctx.strokeStyle = String(chart.lineColour)
            ctx.lineWidth = 2
            ctx.beginPath()
            var drawing = false
            for (var i = 0; i < n; i++) {
                var v = chart.points[i].value
                if (v === null || v === undefined) {
                    drawing = false
                    continue
                }
                if (!drawing)
                    ctx.moveTo(xAt(i), yAt(v))
                else
                    ctx.lineTo(xAt(i), yAt(v))
                drawing = true
            }
            ctx.stroke()
            for (var j = 0; j < n; j++) {
                var value = chart.points[j].value
                if (value === null || value === undefined)
                    continue
                ctx.fillStyle = String(chart.pointColours[j] || chart.lineColour)
                ctx.beginPath()
                ctx.arc(xAt(j), yAt(value), chart.dotRadius, 0, 2 * Math.PI)
                ctx.fill()
                if (chart.selectable && j === chart.selectedIndex) {
                    ctx.strokeStyle = String(chart.win.text)
                    ctx.lineWidth = 1.5
                    ctx.beginPath()
                    ctx.arc(xAt(j), yAt(value), chart.dotRadius + 3, 0, 2 * Math.PI)
                    ctx.stroke()
                }
            }
            // A lone point: its value beside the dot and each reference
            // line named, so one period still reads.
            if (n === 1) {
                ctx.font = "11px sans-serif"
                ctx.textBaseline = "middle"
                var lone = chart.points[0].value
                if (lone !== null && lone !== undefined) {
                    ctx.fillStyle = String(chart.pointColours[0] || chart.win.text)
                    ctx.fillText(chart.valueText(lone), xAt(0) + chart.dotRadius + 6, Math.max(9, yAt(lone)))
                }
                var named = [[chart.targets[0], qsTr("standard"), chart.targetColour], [chart.floors[0], qsTr("floor"), chart.win.muted]]
                for (var q = 0; q < named.length; q++) {
                    if (named[q][0] === null || named[q][0] === undefined) continue
                    ctx.fillStyle = String(named[q][2])
                    ctx.fillText(named[q][1] + " " + chart.valueText(named[q][0]), 4, yAt(named[q][0]) - 7)
                }
            }
        }
    }
    // One hit column per point: hover names it, a click selects it.
    Item {
        id: hits
        visible: !chart.tableMode && (chart.selectable || typeof chart.tooltipOf === "function")
        anchors.fill: canvas
        Repeater {
            model: hits.visible ? chart.points.length : 0
            MouseArea {
                required property int index
                readonly property real slot: chart.points.length <= 1 ? hits.width : (hits.width - 6) / (chart.points.length - 1)
                objectName: "linePoint_" + index
                x: canvas.xAt(index) - slot / 2
                width: slot
                height: hits.height
                hoverEnabled: true
                cursorShape: chart.selectable ? Qt.PointingHandCursor : Qt.ArrowCursor
                onClicked: if (chart.selectable) chart.pointClicked(index)
                onDoubleClicked: if (chart.selectable) chart.pointDoubleClicked(index)
                onEntered: {
                    if (!chart.tip || typeof chart.tooltipOf !== "function") return
                    chart.tip.text = chart.tooltipOf(index)
                    chart.tip.visible = true
                    var p = mapToItem(chart.win.contentItem, width / 2, 0)
                    chart.tip.x = Math.max(230, Math.min(chart.win.width - chart.tip.width - 10, p.x - chart.tip.width / 2))
                    chart.tip.y = Math.max(10, p.y - chart.tip.height - 8)
                }
                onExited: if (chart.tip) chart.tip.visible = false
            }
        }
    }
}
