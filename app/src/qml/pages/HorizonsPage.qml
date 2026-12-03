import QtQuick
import QtQuick.Controls
import QtQuick.Layouts
import "../controls"
import "../horizons"

// Horizons: the home of everything long-term, and of goals. Each horizon
// (several run at once) shows its Day N, length, block, next checkpoint, its
// goals with today's state and the projects they count, with links to its
// reports and a due checkpoint review. Add, edit, reorder, end, reopen and
// delete horizons; a horizon's Edit adds, edits, ends and deletes its goals.
// Ended horizons are collapsed at the end.
ScrollView {
    id: page
    objectName: "horizonsPage"
    required property var win
    readonly property var all: backend.horizons || []
    readonly property var current: all.filter(h => !h.ended_on)
    readonly property var ended: all.filter(h => !!h.ended_on)
    property bool adding: false
    property bool showEnded: false
    clip: true
    contentWidth: availableWidth

    function open() {
        backend.loadHorizons()
        // The goal form picks projects, epics and routines and names metrics.
        backend.loadSettings()
        backend.loadTrackingItems()
        if (backend.offlineMode) backend.loadGoals()
    }
    onVisibleChanged: if (visible) open()
    Connections {
        target: backend
        function onTodayDayChanged() {
            if (!page.visible) return
            page.open()
            // Goals roll over to the new day's periods.
            if (!backend.offlineMode) backend.loadGoals()
        }
    }

    ColumnLayout {
        width: page.availableWidth
        spacing: 14

        RowLayout {
            Layout.fillWidth: true
            spacing: 12
            Label {
                Layout.fillWidth: true
                text: page.all.length === 0
                    ? qsTr("A horizon is a stretch of days toward an outcome: Quran 1000, Health, a 40-day career season. It holds its goals; each horizon has its own Day N, checkpoints, reports and reviews.")
                    : qsTr("%1 running  ·  %2 ended").arg(page.current.length).arg(page.ended.length)
                textFormat: Text.PlainText
                wrapMode: Text.WordWrap
                color: page.win.muted
                font.pixelSize: 14
            }
            AppButton {
                objectName: "horizonAddButton"
                visible: !page.adding
                win: page.win
                primary: true
                enabled: !backend.offlineMode
                text: qsTr("+  New horizon")
                onClicked: page.adding = true
            }
        }

        Label {
            visible: backend.offlineMode
            Layout.fillWidth: true
            text: qsTr("Offline: connect to the daemon to change horizons.")
            textFormat: Text.PlainText
            color: page.win.muted
        }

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

        Repeater {
            model: page.current
            HorizonCard {
                required property var modelData
                required property int index
                win: page.win
                horizon: modelData
                detail: backend.horizonDetails[modelData.id] || ({})
                first: index === 0
                last: index === page.current.length - 1 && page.ended.length === 0
            }
        }

        AppButton {
            objectName: "horizonsShowEnded"
            visible: page.ended.length > 0
            win: page.win
            text: (page.showEnded ? "▾ " : "▸ ") + qsTr("Ended horizons (%1)").arg(page.ended.length)
            onClicked: page.showEnded = !page.showEnded
        }
        Repeater {
            model: page.showEnded ? page.ended : []
            HorizonCard {
                required property var modelData
                required property int index
                win: page.win
                horizon: modelData
                detail: backend.horizonDetails[modelData.id] || ({})
                first: false
                last: index === page.ended.length - 1
            }
        }
        Item { Layout.preferredHeight: 12 }
    }
}
