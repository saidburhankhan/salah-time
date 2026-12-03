import QtQuick
import QtQuick.Layouts
import "../controls"
import "../overlays"

// The pages beside the sidebar, one visible at a time by the window's page.
Item {
    id: stack
    property var win
    property var tip
    property real drawerWidth: 0
    property alias todayPage: todayPage
    property alias backlogPage: backlogPage
    property alias statisticsPage: statisticsPage
    property alias epicPage: epicPage
    property alias reviewPage: reviewPage
    property alias reportsPage: reportsPage
    property alias checkpointPage: checkpointPage
    property alias horizonsPage: horizonsPage
    property alias settingsPage: settingsPage
    property alias insightsLoader: insightsLoader
    property alias timelineModel: todayPage.timelineModel
    property alias dragging: todayPage.dragging
    property alias dragId: todayPage.dragId
    property alias dragPointerY: todayPage.dragPointerY
    property alias dragTitle: todayPage.dragTitle
    property alias dragDetail: todayPage.dragDetail
    property alias dragDone: todayPage.dragDone
    property alias dragPayload: todayPage.dragPayload
    Layout.fillWidth: true
    Layout.fillHeight: true
    ColumnLayout {
        anchors.fill: parent
        // The resource drawer sits beside the page, not over it.
        anchors.rightMargin: stack.drawerWidth
        spacing: 0
        AppHeader {
            win: stack.win
        }
        ErrorBanner {
            win: stack.win
        }

        Item {
            visible: stack.win.page === 0 || stack.win.page === 5
            Layout.fillWidth: true
            Layout.fillHeight: true
            Layout.margins: 28
            TodayPage {
                id: todayPage
                anchors.fill: parent
                visible: stack.win.page === 0
                win: stack.win
            }
            BacklogPage {
                id: backlogPage
                anchors.fill: parent
                visible: stack.win.page === 5 || stack.win.backlogDrag.active
                // A drag handle keeps its mouse grab across navigation.
                opacity: stack.win.page === 5 ? 1 : 0
                enabled: stack.win.page === 5 || stack.win.backlogDrag.active
                win: stack.win
            }
        }
        RoutinesPage {
            visible: stack.win.page === 1
            Layout.fillWidth: true
            Layout.fillHeight: true
            Layout.margins: 30
            win: stack.win
        }
        StatisticsPage {
            id: statisticsPage
            visible: stack.win.page === 2
            Layout.fillWidth: true
            Layout.fillHeight: true
            Layout.margins: 26
            win: stack.win
            tip: stack.tip
        }
        EpicPage {
            id: epicPage
            visible: stack.win.page === 4
            Layout.fillWidth: true
            Layout.fillHeight: true
            Layout.margins: 26
            win: stack.win
        }
        Loader {
            id: insightsLoader
            readonly property var appWindow: stack.win
            active: false
            visible: stack.win.page === 7
            onVisibleChanged: {
                if (visible && item) item.open()
                else if (visible) active = true
            }
            onLoaded: item.open()
            Layout.fillWidth: true
            Layout.fillHeight: true
            Layout.margins: 26
            sourceComponent: InsightsPage { win: insightsLoader.appWindow }
        }
        NotesPage {
            visible: stack.win.page === 9
            Layout.fillWidth: true
            Layout.fillHeight: true
            Layout.margins: 26
            win: stack.win
        }
        ReviewPage {
            id: reviewPage
            visible: stack.win.page === 8
            Layout.fillWidth: true
            Layout.fillHeight: true
            Layout.margins: 26
            win: stack.win
        }
        ReportsPage {
            id: reportsPage
            visible: stack.win.page === 10
            Layout.fillWidth: true
            Layout.fillHeight: true
            Layout.margins: 26
            win: stack.win
            tip: stack.tip
        }
        CheckpointPage {
            id: checkpointPage
            visible: stack.win.page === 11
            Layout.fillWidth: true
            Layout.fillHeight: true
            Layout.margins: 26
            win: stack.win
        }
        HorizonsPage {
            id: horizonsPage
            visible: stack.win.page === 12
            Layout.fillWidth: true
            Layout.fillHeight: true
            Layout.margins: 26
            win: stack.win
            tip: stack.tip
        }
        SettingsPage {
            id: settingsPage
            visible: stack.win.page === 3
            Layout.fillWidth: true
            Layout.fillHeight: true
            win: stack.win
        }
    }
}
