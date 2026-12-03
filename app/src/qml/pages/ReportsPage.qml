import QtQuick
import QtQuick.Controls
import QtQuick.Layouts
import "../controls"
import "../reports"

// Reports: one card per horizon (report.horizons) with Day N / length, this
// week's red / yellow / green days, streak and next checkpoint; ended
// horizons are folded below. A card opens that horizon's report page
// (report.series) with its Day / Week / Month / Block / All / Custom range,
// remembered per horizon while the app runs. The day report lives on Today,
// under the calendar.
ScrollView {
    id: page
    objectName: "reportsPage"
    required property var win
    property var tip
    // The open horizon ("" shows the list) and the range it opens on.
    property string openId: ""
    property bool showEnded: false
    // Per horizon id: the range and position it was last shown on
    // ({range, anchor, customFrom, customTo, groupBy}); in memory only.
    property var memory: ({})
    readonly property var cards: backend.horizonCards || []
    readonly property var live: cards.filter(c => !(c.horizon || {}).ended_on)
    readonly property var ended: cards.filter(c => !!(c.horizon || {}).ended_on)
    readonly property var openCard: cards.find(c => String((c.horizon || {}).id) === openId) || null
    clip: true
    contentWidth: availableWidth

    function open() {
        backend.loadHorizonCards()
        backend.loadCheckpointPending()
    }
    // From the Horizons page: a horizon's report on its current Block for
    // "block", else where it was last left (Week the first time).
    function openForHorizon(id, kind) {
        openHorizon(String(id), kind === "block" ? "block" : "")
    }
    // `range` forces a range at its current position; "" restores the
    // remembered one, else `fallback` (Week).
    function openHorizon(id, range, fallback) {
        var saved = memory[id]
        var state = range ? Object.assign({}, saved || {}, { range: range, anchor: "" })
            : saved || { range: fallback || "week", anchor: "" }
        openId = id
        if (horizonLoader.item) horizonLoader.item.restore(state)
        else horizonLoader.pendingState = state
    }
    function rememberRange(id, state) {
        if (!id) return
        var next = Object.assign({}, memory)
        next[id] = state
        memory = next
    }
    function closeHorizon() { openId = "" }
    // Esc: clears the open report's selected point; true when there was one.
    function clearSelection() { return !!horizonLoader.item && horizonLoader.item.clearSelection() }

    onVisibleChanged: if (visible) open()
    Connections {
        target: backend
        function onTodayDayChanged() { if (page.visible) page.open() }
        function onOfflineChanged() { if (page.visible) page.open() }
    }

    ColumnLayout {
        width: page.availableWidth
        spacing: 14

        // Needs attention, on a horizon's report (the list's cards carry
        // their own "Review checkpoint").
        Pane {
            objectName: "reportsCheckpointBanner"
            visible: page.openId !== "" && Number((backend.statusHorizon || {}).checkpoints_due || 0) > 0
            Layout.fillWidth: true
            padding: 12
            background: Rectangle { radius: theme.radius; color: page.win.attentionFill; border.color: page.win.attentionBorder }
            contentItem: RowLayout {
                spacing: 12
                Label {
                    Layout.fillWidth: true
                    text: Number((backend.statusHorizon || {}).checkpoints_due) === 1 ? qsTr("A checkpoint is due for review.")
                        : qsTr("%1 checkpoints are due for review.").arg((backend.statusHorizon || {}).checkpoints_due)
                    textFormat: Text.PlainText
                    color: page.win.text
                    font.pixelSize: 14
                }
                AppButton {
                    objectName: "reportsBannerReview"
                    win: page.win
                    role: "primary"
                    text: qsTr("Review checkpoint")
                    onClicked: page.win.showPage("checkpoint")
                }
            }
        }

        // The list of horizons.
        ColumnLayout {
            objectName: "reportsList"
            visible: page.openId === ""
            Layout.fillWidth: true
            spacing: 12
            Label {
                objectName: "reportsEmpty"
                visible: page.cards.length === 0
                Layout.fillWidth: true
                text: backend.offlineMode ? qsTr("Connect to the daemon to view the reports.")
                    : qsTr("Reports start with a horizon. Create one on the Horizons page and give it goals.")
                textFormat: Text.PlainText
                wrapMode: Text.WordWrap
                color: page.win.muted
            }
            AppButton {
                objectName: "reportsOpenHorizons"
                visible: page.cards.length === 0 && !backend.offlineMode
                win: page.win
                text: qsTr("Open Horizons")
                onClicked: page.win.showPage("horizons")
            }
            Repeater {
                model: page.live
                HorizonReportCard {
                    required property var modelData
                    win: page.win
                    entry: modelData
                    onOpened: id => page.openHorizon(id, "", "week")
                }
            }
            ChoiceChip {
                objectName: "reportsEndedToggle"
                visible: page.ended.length > 0
                win: page.win
                text: (page.showEnded ? "▾ " : "▸ ") + qsTr("Ended (%1)").arg(page.ended.length)
                selected: page.showEnded
                onClicked: page.showEnded = !page.showEnded
            }
            Repeater {
                model: page.showEnded ? page.ended : []
                HorizonReportCard {
                    required property var modelData
                    win: page.win
                    entry: modelData
                    onOpened: id => page.openHorizon(id, "", "all")
                }
            }
        }

        // One horizon's report.
        Loader {
            id: horizonLoader
            property var pendingState: ({ range: "week", anchor: "" })
            Layout.fillWidth: true
            active: page.visible && page.openId !== ""
            sourceComponent: HorizonReportView {
                win: page.win
                tip: page.tip
                horizonId: page.openId
                listed: (page.openCard || {}).horizon || ({})
                range: horizonLoader.pendingState.range || "week"
                anchor: horizonLoader.pendingState.anchor || ""
                customFrom: horizonLoader.pendingState.customFrom || ""
                customTo: horizonLoader.pendingState.customTo || ""
                groupBy: horizonLoader.pendingState.groupBy || ""
                onBack: page.closeHorizon()
                onRemember: (id, state) => page.rememberRange(id, state)
            }
        }
        Item { Layout.preferredHeight: 12 }
    }
}
