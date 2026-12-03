import QtQuick
import QtQuick.Controls
import QtQuick.Layouts
import "../controls"

// The project list pane of Projects settings.
ColumnLayout {
    required property var projects
    Layout.preferredWidth: 400
    Layout.maximumWidth: 400
    Layout.minimumWidth: 320
    Layout.fillWidth: false
    Layout.fillHeight: true
    spacing: 12

    RowLayout {
        Layout.fillWidth: true
        spacing: 8
        AppButton {
            win: projects.win
            text: qsTr("+  New project")
            primary: true
            onClicked: projects.startNew()
        }
        Item {
            Layout.fillWidth: true
        }
        ChoiceChip {
            objectName: "showArchivedProjects"
            win: projects.win
            text: qsTr("Show archived")
            selected: projects.showArchived
            onClicked: projects.showArchived = !projects.showArchived
        }
    }

    Label {
        visible: projects.visibleProjects.length === 0
        Layout.fillWidth: true
        Layout.topMargin: 12
        text: (backend.projects || []).length > 0
            ? qsTr("No active projects. Select Show archived to resume a project.")
            : qsTr("No projects yet. A project groups items and sessions, gives them a colour, and decides what you rate after a session.")
        color: projects.win.muted
        wrapMode: Text.WordWrap
    }

    ListView {
        id: projectList
        Layout.fillWidth: true
        Layout.fillHeight: true
        clip: true
        spacing: 8
        model: projects.visibleProjects
        delegate: Card {
            id: projectRow
            required property var modelData
            objectName: "settingsProject_" + modelData.id
            readonly property bool current: projects.editId === String(modelData.id)
            win: projects.win
            width: ListView.view.width
            height: 74
            border.color: current ? theme.accent : projects.win.border
            RowLayout {
                anchors.fill: parent
                anchors.leftMargin: 16
                anchors.rightMargin: 16
                spacing: 12
                Rectangle {
                    width: 14
                    height: 14
                    radius: 7
                    color: String(projectRow.modelData.color || "#78909c")
                }
                ColumnLayout {
                    Layout.fillWidth: true
                    spacing: 3
                    Label {
                        Layout.fillWidth: true
                        text: String(projectRow.modelData.name || "")
                        textFormat: Text.PlainText
                        color: projectRow.modelData.archived ? projects.win.muted : projects.win.text
                        font.pixelSize: 15
                        font.weight: Font.Medium
                        elide: Text.ElideRight
                    }
                    Label {
                        Layout.fillWidth: true
                        text: projects.win.projectSummary(projectRow.modelData)
                        textFormat: Text.PlainText
                        color: projects.win.muted
                        font.pixelSize: 12
                        elide: Text.ElideRight
                    }
                }
                Label {
                    visible: !!projectRow.modelData.archived
                    text: qsTr("archived")
                    color: projects.win.muted
                    font.family: projects.win.mono
                    font.pixelSize: 11
                }
            }
            MouseArea {
                anchors.fill: parent
                cursorShape: Qt.PointingHandCursor
                onClicked: projects.startEdit(projectRow.modelData)
            }
        }
    }
}
