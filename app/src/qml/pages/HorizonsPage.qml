import QtQuick
import QtQuick.Controls
import QtQuick.Layouts
import "../controls"
import "../horizons"
import "../reports"
import "../reports/ReportText.js" as ReportText

// Horizons, master / detail (item 14). Left: the list of horizons ("+ New
// horizon" on top; each with its name, Day N / length and today's colour
// dot; ended ones folded at the bottom). Right: the selected horizon (the
// first by default; the choice is kept while the app runs): its header,
// projects, goals with their trends, last 14 days and "Open report →"
// (HorizonDetail). Its Edit replaces the right side with one form: the
// fields, the Projects editor, the goals, Save / Cancel and End / Delete
// (HorizonEditor). "+ New horizon" puts the add form there.
Item {
    id: page
    objectName: "horizonsPage"
    required property var win
    property var tip
    readonly property var all: backend.horizons || []
    readonly property var current: all.filter(h => !h.ended_on)
    readonly property var ended: all.filter(h => !!h.ended_on)
    // The shown order (running ones, then ended ones), as moveHorizon counts.
    readonly property var ordered: current.concat(ended)
    property string selectedId: ""
    readonly property var selected: {
        var found = all.find(h => String(h.id) === selectedId)
        return found || (current.length ? current[0] : ended.length ? ended[0] : null)
    }
    readonly property string shownId: selected ? String(selected.id) : ""
    readonly property int shownIndex: ordered.findIndex(h => String(h.id) === shownId)
    property bool editing: false
    property bool adding: false
    property bool showEnded: false
    readonly property var cards: {
        var out = {}
        for (var c of (backend.horizonCards || [])) out[String((c.horizon || {}).id || "")] = c
        return out
    }

    function open() {
        backend.loadHorizons()
        backend.loadHorizonCards()
        // The goal form picks projects, epics and routines and names metrics.
        backend.loadSettings()
        backend.loadTrackingItems()
        if (backend.offlineMode) backend.loadGoals()
        loadRecent()
    }
    function loadRecent() { if (visible && shownId) backend.loadHorizonRecent(shownId, 14) }
    function select(id) {
        adding = false
        if (String(id) === shownId) return
        editing = false
        selectedId = String(id)
    }
    function startAdd() {
        editing = false
        adding = true
    }
    // Esc (Main's closeTopOverlay): the open add or Edit form closes.
    function closeForm() {
        if (adding) { adding = false; return true }
        if (editing) { editing = false; return true }
        return false
    }
    onVisibleChanged: if (visible) open()
    onShownIdChanged: loadRecent()
    // An ended horizon selected while folded unfolds the list.
    onSelectedChanged: if (selected && selected.ended_on && String(selected.id) === selectedId) showEnded = true
    Connections {
        target: backend
        function onTodayDayChanged() {
            if (!page.visible) return
            page.open()
            // Goals roll over to the new day's periods.
            if (!backend.offlineMode) backend.loadGoals()
        }
    }

    component ListEntry: Rectangle {
        id: entry
        required property var modelData
        readonly property string entryId: String(modelData.id)
        readonly property bool chosen: entryId === page.shownId && !page.adding
        readonly property var card: page.cards[entryId] || null
        objectName: "horizonListItem_" + entryId
        Layout.fillWidth: true
        implicitHeight: 58
        radius: theme.radius
        color: chosen ? page.win.raised : entryHover.hovered ? page.win.hoverFill : "transparent"
        border.color: chosen ? page.win.raisedBorder : "transparent"
        function choose() { page.select(entryId) }
        HoverHandler { id: entryHover; cursorShape: Qt.PointingHandCursor }
        TapHandler {
            gesturePolicy: TapHandler.ReleaseWithinBounds
            onTapped: entry.choose()
        }
        RowLayout {
            anchors.fill: parent
            anchors.leftMargin: 12
            anchors.rightMargin: 12
            spacing: 10
            ColourDot {
                objectName: "horizonListDot_" + entry.entryId
                win: page.win
                size: 10
                colour: entry.card ? entry.card.colour || null : null
                over: !!(entry.card && entry.card.over)
            }
            ColumnLayout {
                Layout.fillWidth: true
                spacing: 2
                Label {
                    Layout.fillWidth: true
                    text: String(entry.modelData.name || "")
                    textFormat: Text.PlainText
                    elide: Text.ElideRight
                    color: entry.modelData.ended_on ? page.win.muted : page.win.text
                    font.pixelSize: 14
                    font.weight: entry.chosen ? Font.DemiBold : Font.Normal
                }
                Label {
                    objectName: "horizonListDay_" + entry.entryId
                    Layout.fillWidth: true
                    text: ReportText.horizonDayText(page.win, entry.modelData)
                    textFormat: Text.PlainText
                    elide: Text.ElideRight
                    color: page.win.muted
                    font.pixelSize: 12
                    font.features: { "tnum": 1 }
                }
            }
            Rectangle {
                visible: Number(entry.modelData.checkpoints_due || 0) > 0
                width: 8
                height: 8
                radius: 4
                color: page.win.attentionText
                ToolTip.visible: dueHover.hovered
                ToolTip.text: qsTr("A checkpoint is due")
                HoverHandler { id: dueHover }
            }
        }
    }

    RowLayout {
        anchors.fill: parent
        spacing: 18

        // Left: the list.
        ScrollView {
            id: listScroll
            objectName: "horizonList"
            Layout.preferredWidth: 280
            Layout.fillHeight: true
            clip: true
            contentWidth: availableWidth
            ColumnLayout {
                width: listScroll.availableWidth
                spacing: 4
                AppButton {
                    objectName: "horizonAddButton"
                    Layout.fillWidth: true
                    Layout.bottomMargin: 6
                    win: page.win
                    enabled: !backend.offlineMode
                    text: qsTr("+  New horizon")
                    onClicked: page.startAdd()
                }
                Label {
                    visible: page.all.length === 0
                    Layout.fillWidth: true
                    text: qsTr("A horizon is a stretch of days toward an outcome: Quran 1000, Health, a 40-day career season. It holds its projects and goals; each has its own Day N, checkpoints, reports and reviews.")
                    textFormat: Text.PlainText
                    wrapMode: Text.WordWrap
                    color: page.win.muted
                    font.pixelSize: 13
                }
                Repeater {
                    model: page.current
                    ListEntry {}
                }
                AppButton {
                    objectName: "horizonsShowEnded"
                    visible: page.ended.length > 0
                    Layout.fillWidth: true
                    Layout.topMargin: 6
                    win: page.win
                    compact: true
                    text: (page.showEnded ? "▾ " : "▸ ") + qsTr("Ended horizons (%1)").arg(page.ended.length)
                    onClicked: page.showEnded = !page.showEnded
                }
                Repeater {
                    model: page.showEnded ? page.ended : []
                    ListEntry {}
                }
                Label {
                    visible: backend.offlineMode
                    Layout.fillWidth: true
                    Layout.topMargin: 8
                    text: qsTr("Offline: connect to the daemon to change horizons.")
                    textFormat: Text.PlainText
                    wrapMode: Text.WordWrap
                    color: page.win.muted
                    font.pixelSize: 12
                }
            }
        }

        // Right: the selected horizon, its Edit form or the add form.
        ScrollView {
            id: detailScroll
            objectName: "horizonDetailPane"
            Layout.fillWidth: true
            Layout.fillHeight: true
            clip: true
            contentWidth: availableWidth
            ColumnLayout {
                width: detailScroll.availableWidth
                spacing: 14

                Pane {
                    visible: page.adding
                    Layout.fillWidth: true
                    padding: 18
                    background: Card { win: page.win }
                    contentItem: HorizonForm {
                        id: addForm
                        objectName: "horizonAddForm"
                        win: page.win
                        onDone: {
                            page.adding = false
                            addForm.reset()
                        }
                    }
                }
                Label {
                    visible: !page.adding && !page.selected
                    Layout.fillWidth: true
                    text: qsTr("No horizon yet: + New horizon starts one.")
                    textFormat: Text.PlainText
                    color: page.win.muted
                    font.pixelSize: 14
                }
                HorizonDetail {
                    visible: !page.adding && !!page.selected && !page.editing
                    Layout.fillWidth: true
                    win: page.win
                    tip: page.tip
                    horizon: page.selected || ({})
                    info: backend.horizonDetails[page.shownId] || ({})
                    onEditRequested: page.editing = true
                }
                Loader {
                    id: editorLoader
                    objectName: "horizonEditorLoader"
                    active: page.editing && !page.adding && !!page.selected
                    visible: active
                    Layout.fillWidth: true
                    sourceComponent: HorizonEditor {
                        win: page.win
                        horizon: page.selected || ({})
                        info: backend.horizonDetails[page.shownId] || ({})
                        first: page.shownIndex <= 0
                        last: page.shownIndex === page.ordered.length - 1
                        onDone: page.editing = false
                    }
                }
                Item { Layout.preferredHeight: 12 }
            }
        }
    }
}
