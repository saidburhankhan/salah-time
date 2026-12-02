import QtQuick
import QtQuick.Controls
import QtQuick.Layouts
import "../controls"
import "../reports"

// Horizon reports: Day · Week · Month · Block · Horizon. A tab appears only
// once its report is available (the week after Day 7, the month after the
// first month, the block after block 1); each opens on the current period
// with previous / next steps that stay inside the horizon and before today.
ScrollView {
    id: page
    objectName: "reportsPage"
    required property var win
    property string tab: "day"
    // The period each tab shows; "" is the current one.
    property var periods: ({ day: "", week: "", month: "", block: "", horizon: "" })
    readonly property var reports: backend.horizonReports
    readonly property var report: reports[tab] || null
    readonly property var allTabs: [
        { id: "day", name: qsTr("Day") }, { id: "week", name: qsTr("Week") },
        { id: "month", name: qsTr("Month") }, { id: "block", name: qsTr("Block") },
        { id: "horizon", name: qsTr("Horizon") }
    ]
    readonly property var tabs: allTabs.filter(t => isAvailable(t.id))
    readonly property string startDay: String((backend.statusHorizon || {}).start_day || "")
    readonly property int currentBlock: Number((backend.statusHorizon || {}).block || 1)
    clip: true
    contentWidth: availableWidth

    // A report's own flag; the day report's flag depends on the asked day,
    // so the day tab follows today's horizon instead.
    function isAvailable(kind) {
        if (kind === "day") return (backend.statusHorizon || {}).day > 0 || !!(reports.day && reports.day.available)
        var r = reports[kind]
        return !!(r && r.available)
    }
    function open() {
        backend.loadHorizonReports()
        backend.loadCheckpointPending()
    }
    function setTab(id) {
        tab = id
        backend.setUiSetting("reports/tab", id)
    }
    function setPeriod(value) {
        var next = Object.assign({}, periods)
        next[tab] = value
        periods = next
        backend.loadHorizonReport(tab, value)
    }
    function parse(iso) { return Date.fromLocaleString(Qt.locale(), String(iso), "yyyy-MM-dd") }
    function addDays(iso, n) { var d = parse(iso); return win.iso(new Date(d.getFullYear(), d.getMonth(), d.getDate() + n)) }
    function addMonths(month, n) {
        var y = Number(month.slice(0, 4)), m = Number(month.slice(5, 7)) - 1 + n
        var d = new Date(y, m, 1)
        return d.getFullYear() + "-" + String(d.getMonth() + 1).padStart(2, "0")
    }
    // The shown period's key from the report (its day, Monday, month or block).
    function shownKey() {
        if (!report) return ""
        return tab === "day" ? String(report.day || "") : tab === "week" ? String(report.week || "")
            : tab === "month" ? String(report.month || "") : tab === "block" ? String(report.block || "") : ""
    }
    function canStep(amount) {
        var key = shownKey()
        if (!key || tab === "horizon") return false
        if (amount > 0) {
            var today = backend.todayDay
            if (tab === "day") return key < today
            if (tab === "week") return addDays(key, 7) <= today
            if (tab === "month") return addMonths(key, 1) <= today.slice(0, 7)
            return Number(key) < currentBlock
        }
        if (tab === "block") return Number(key) > 1
        if (!startDay) return false
        if (tab === "day") return key > startDay
        if (tab === "week") return key > startDay
        return key > startDay.slice(0, 7)
    }
    function step(amount) {
        if (!canStep(amount)) return
        var key = shownKey()
        setPeriod(tab === "day" ? addDays(key, amount) : tab === "week" ? addDays(key, 7 * amount)
            : tab === "month" ? addMonths(key, amount) : String(Number(key) + amount))
    }
    function periodText() {
        if (!report) return ""
        var l = Qt.locale("en_US")
        if (tab === "day") return win.shortDate(report.day)
        if (tab === "week") return win.shortDate(report.week) + " – " + win.shortDate(report.to)
        if (tab === "month") return l.toString(parse(report.from), "MMMM yyyy")
        if (tab === "block") return qsTr("Block %1").arg(report.block) + (report.from
            ? "  ·  " + win.shortDate(report.from) + " – " + win.shortDate(report.to) : "")
        return ""
    }
    function ensureTab() {
        if (isAvailable(tab) || tabs.length === 0) return
        tab = tabs[0].id
    }

    Component.onCompleted: {
        var saved = String(backend.uiSetting("reports/tab", "day"))
        if (allTabs.some(t => t.id === saved)) tab = saved
    }
    onVisibleChanged: if (visible) open()
    onTabsChanged: ensureTab()
    Connections {
        target: backend
        function onTodayDayChanged() { if (page.visible) page.open() }
        function onOfflineChanged() { if (page.visible) page.open() }
    }

    ColumnLayout {
        width: page.availableWidth
        spacing: 14

        RowLayout {
            Layout.fillWidth: true
            spacing: 8
            Repeater {
                model: page.tabs
                ChoiceChip {
                    required property var modelData
                    objectName: "reportsTab_" + modelData.id
                    win: page.win
                    text: modelData.name
                    selected: page.tab === modelData.id
                    onClicked: page.setTab(modelData.id)
                }
            }
            Item { Layout.fillWidth: true }
            RowLayout {
                visible: page.tab !== "horizon" && !!page.report
                spacing: 8
                AppButton {
                    objectName: "reportsPrev"
                    win: page.win
                    text: "‹"
                    Accessible.name: qsTr("Previous")
                    implicitWidth: 42
                    enabled: page.canStep(-1)
                    onClicked: page.step(-1)
                }
                Label {
                    objectName: "reportsPeriod"
                    Layout.preferredWidth: 330
                    horizontalAlignment: Text.AlignHCenter
                    text: page.periodText()
                    textFormat: Text.PlainText
                    color: page.win.text
                    font.pixelSize: 15
                    font.weight: Font.DemiBold
                }
                AppButton {
                    objectName: "reportsNext"
                    win: page.win
                    text: "›"
                    Accessible.name: qsTr("Next")
                    implicitWidth: 42
                    enabled: page.canStep(1)
                    onClicked: page.step(1)
                }
                ChoiceChip {
                    objectName: "reportsCurrent"
                    win: page.win
                    text: qsTr("Current")
                    selected: page.periods[page.tab] === ""
                    onClicked: page.setPeriod("")
                }
            }
        }

        Label {
            objectName: "reportsEmpty"
            visible: page.tabs.length === 0 || !page.report
            Layout.fillWidth: true
            text: backend.offlineMode ? qsTr("Connect to the daemon to view the reports.")
                : page.tabs.length === 0 ? qsTr("Reports appear once the horizon has started.")
                : qsTr("Loading report…")
            textFormat: Text.PlainText
            color: page.win.muted
        }

        Pane {
            id: checkpointBanner
            objectName: "reportsCheckpointBanner"
            visible: Number((backend.statusHorizon || {}).checkpoints_due || 0) > 0
            Layout.fillWidth: true
            padding: 12
            background: Rectangle { radius: theme.radius; color: Qt.rgba(0.77, 0.6, 0.27, 0.12); border.color: "#c49a45" }
            contentItem: RowLayout {
                spacing: 12
                Label {
                    Layout.fillWidth: true
                    text: qsTr("A goal checkpoint is due for review.")
                    color: page.win.text
                    font.pixelSize: 14
                }
                AppButton {
                    win: page.win
                    primary: true
                    text: qsTr("Review checkpoint")
                    onClicked: page.win.showPage("checkpoint")
                }
            }
        }

        Loader {
            Layout.fillWidth: true
            active: page.visible && !!page.report && page.isAvailable(page.tab)
            sourceComponent: page.tab === "day" ? dayView : page.tab === "week" ? weekView
                : page.tab === "month" ? monthView : page.tab === "block" ? blockView : horizonView
        }
        Item { Layout.preferredHeight: 12 }
    }

    Component { id: dayView; DayReport { win: page.win; report: page.reports.day || ({}) } }
    Component { id: weekView; WeekReport { win: page.win; report: page.reports.week || ({}) } }
    Component { id: monthView; MonthReport { win: page.win; report: page.reports.month || ({}) } }
    Component { id: blockView; BlockReport { win: page.win; report: page.reports.block || ({}) } }
    Component { id: horizonView; HorizonReport { win: page.win; report: page.reports.horizon || ({}); reviews: backend.checkpointReviews } }
}
