import QtQuick
import QtQuick.Controls
import QtQuick.Layouts
import "."

Rectangle {
    id: sidebar
    property var win
    property alias todayLink: todayLink
    Layout.preferredWidth: 220
    Layout.fillHeight: true
    color: "#1c1b18"
    border.color: sidebar.win.border
    border.width: 0
    ColumnLayout {
        anchors.fill: parent
        anchors.margins: 18
        spacing: sidebar.height < 700 ? 5 : 8
        RowLayout {
            Layout.fillWidth: true
            Layout.preferredHeight: sidebar.height < 700 ? 56 : 64
            spacing: 12
            Image {
                objectName: "sidebarLogo"
                source: "qrc:/salah.svg"
                sourceSize.width: 68
                sourceSize.height: 68
                Layout.preferredWidth: 34
                Layout.preferredHeight: 34
                smooth: true
            }
            ColumnLayout {
                spacing: 0
                Label {
                    text: "Salah"
                    color: sidebar.win.text
                    font.pixelSize: 21
                    font.weight: Font.DemiBold
                }
                Label {
                    objectName: "sidebarMotto"
                    text: "فصبر جميل"
                    color: sidebar.win.text
                    opacity: 0.55
                    font.pixelSize: 13
                }
            }
        }
        SidebarItem {
            id: todayLink
            objectName: "todaySidebarItem"
            appWindow: sidebar.win
            pageIndex: 0
            label: qsTr("Today")
            iconKind: "today"
            dropTarget: sidebar.win.backlogDrag.active
        }
        SidebarItem {
            objectName: "backlogSidebarItem"
            appWindow: sidebar.win
            pageIndex: 5
            label: qsTr("Backlog")
            iconKind: "backlog"
        }
        Repeater {
            model: [qsTr("Routines"), qsTr("Statistics")]
            SidebarItem {
                required property string modelData
                required property int index
                appWindow: sidebar.win
                pageIndex: index + 1
                label: modelData
                iconKind: index === 0 ? "routines" : "statistics"
                loadStatsOnClick: index === 1
            }
        }
        SidebarItem {
            objectName: "insightsSidebarItem"
            appWindow: sidebar.win
            pageIndex: 7
            label: qsTr("Insights")
            iconKind: "insights"
        }
        SidebarItem {
            objectName: "notesSidebarItem"
            appWindow: sidebar.win
            pageIndex: 9
            label: qsTr("Notes")
            iconKind: "notes"
        }
        SidebarItem {
            objectName: "goalsSidebarItem"
            appWindow: sidebar.win
            pageIndex: 6
            label: qsTr("Goals")
            iconKind: "goals"
        }
        // Horizons and Reports always; the checkpoint review only while a
        // horizon checkpoint waits for it.
        SidebarItem {
            objectName: "horizonsSidebarItem"
            appWindow: sidebar.win
            pageIndex: 12
            label: qsTr("Horizons")
            iconKind: "horizons"
        }
        SidebarItem {
            objectName: "reportsSidebarItem"
            appWindow: sidebar.win
            pageIndex: 10
            label: qsTr("Reports")
            iconKind: "reports"
        }
        SidebarItem {
            objectName: "checkpointSidebarItem"
            visible: Number((backend.statusHorizon || {}).checkpoints_due || 0) > 0
            appWindow: sidebar.win
            pageIndex: 11
            label: qsTr("Checkpoint")
            iconKind: "checkpoint"
        }
        SidebarItem {
            objectName: "reviewSidebarItem"
            appWindow: sidebar.win
            pageIndex: 8
            label: qsTr("Review")
            iconKind: "review"
        }
        Rectangle {
            Layout.fillWidth: true
            height: 1
            color: sidebar.win.border
            Layout.topMargin: 8
            Layout.bottomMargin: 8
        }
        SidebarItem {
            appWindow: sidebar.win
            pageIndex: 3
            label: qsTr("Settings")
            iconKind: "settings"
        }
        Item { Layout.fillHeight: true }
        RowLayout {
            Layout.fillWidth: true
            Layout.preferredHeight: 48
            LineIcon {
                win: sidebar.win
                kind: "location"
                iconColor: sidebar.win.muted
                Layout.leftMargin: 12
            }
            Label {
                text: sidebar.win.locationName()
                color: "#c4c0b8"
                font.pixelSize: 15
                Layout.fillWidth: true
                elide: Text.ElideRight
            }
        }
        Label {
            text: qsTr("Offline mode")
            visible: backend.offlineMode
            color: sidebar.win.muted
            font.pixelSize: 12
            opacity: 0.75
            Layout.leftMargin: 12
            Layout.topMargin: -4
            textFormat: Text.PlainText
        }
    }
    Rectangle {
        anchors.right: parent.right
        width: 1
        height: parent.height
        color: sidebar.win.border
    }
}
