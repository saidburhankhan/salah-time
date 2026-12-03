import QtQuick
import QtQuick.Controls
import QtQuick.Layouts
import "../controls"

// The schedule preview beside the entry form.
Rectangle {
    required property var form
    required property string goalText
    visible: !form.backlog
    Layout.fillWidth: true
    height: 285
    radius: theme.radius
    color: form.win.panel
    border.color: form.win.border
    ColumnLayout {
        anchors.fill: parent
        anchors.margins: 22
        spacing: 14
        Label {
            text: qsTr("Preview")
            color: form.win.text
            font.pixelSize: 18
            font.weight: Font.DemiBold
        }
        Rectangle {
            Layout.fillWidth: true
            height: 1
            color: form.win.border
        }
        RowLayout {
            Layout.fillWidth: true
            Label {
                text: qsTr("Next occurrence")
                color: form.win.muted
                Layout.fillWidth: true
            }
            Label {
                text: form.preview.nextOccurrence
                    ? backend.gregorianHeader(form.preview.nextOccurrence)
                    : "—"
                color: form.win.text
                font.family: form.win.mono
            }
        }
        RowLayout {
            Layout.fillWidth: true
            Label {
                text: qsTr("Occurrences this month")
                color: form.win.muted
                Layout.fillWidth: true
            }
            Label {
                text: form.preview.valid
                    ? form.preview.occurrencesThisMonth
                    : "—"
                color: form.win.text
                font.family: form.win.mono
            }
        }
        RowLayout {
            Layout.fillWidth: true
            Label {
                text: qsTr("Schedule")
                color: form.win.muted
                Layout.fillWidth: true
            }
            Label {
                text: form.preview.scheduleText || "—"
                color: form.win.text
                font.family: form.win.mono
            }
        }
        RowLayout {
            Layout.fillWidth: true
            Label {
                text: qsTr("Planned")
                color: form.win.muted
                Layout.fillWidth: true
            }
            Label {
                text: goalText ? qsTr("%1 min").arg(goalText) : qsTr("None")
                color: form.win.text
                font.family: form.win.mono
            }
        }
        RowLayout {
            Layout.fillWidth: true
            Label {
                text: qsTr("Project")
                color: form.win.muted
                Layout.fillWidth: true
            }
            Rectangle {
                visible: !!form.win.projectById(form.projectId)
                width: 10
                height: 10
                radius: 5
                color: form.win.projectColor(form.projectId)
            }
            Label {
                text: form.win.projectName(form.projectId) || qsTr("None")
                textFormat: Text.PlainText
                color: form.win.text
                font.family: form.win.mono
                elide: Text.ElideRight
                Layout.maximumWidth: 180
            }
        }
    }
}
