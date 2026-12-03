import QtQuick
import QtQuick.Controls
import QtQuick.Layouts
import "../controls"

// The metrics a project's done panel asks for, and the ones that can be added.
ColumnLayout {
    required property var projects
    Layout.fillWidth: true
    spacing: 6
    RowLayout {
        Layout.fillWidth: true
        Label {
            Layout.fillWidth: true
            text: qsTr("The done panel asks for")
            color: projects.win.muted
            font.pixelSize: 13
        }
        AppButton {
            win: projects.win
            text: qsTr("New metric")
            onClicked: projects.win.openSettings("metrics")
        }
    }
    Label {
        visible: projects.askedMetrics.length === 0
        Layout.fillWidth: true
        text: qsTr("Nothing: marking an item done only takes a note.")
        color: projects.win.muted
    }
    Repeater {
        model: projects.askedMetrics
        Rectangle {
            id: metricRow
            required property var modelData
            Layout.fillWidth: true
            Layout.preferredHeight: 52
            radius: theme.radius
            color: projects.win.card
            border.color: projects.win.border
            RowLayout {
                anchors.fill: parent
                anchors.leftMargin: 14
                anchors.rightMargin: 10
                spacing: 8
                ColumnLayout {
                    Layout.fillWidth: true
                    spacing: 2
                    Label {
                        Layout.fillWidth: true
                        text: String(metricRow.modelData.name || "")
                        textFormat: Text.PlainText
                        color: projects.win.text
                        font.pixelSize: 14
                    }
                    Label {
                        Layout.fillWidth: true
                        text: projects.win.metricKindText(metricRow.modelData)
                        textFormat: Text.PlainText
                        color: projects.win.muted
                        font.family: projects.win.mono
                        font.pixelSize: 11
                    }
                }
                AppButton {
                    win: projects.win
                    text: qsTr("Remove")
                    onClicked: projects.toggleAsk(String(metricRow.modelData.id))
                }
            }
        }
    }
    Flow {
        visible: projects.otherMetrics.length > 0
        Layout.fillWidth: true
        Layout.topMargin: 4
        spacing: 8
        Repeater {
            model: projects.otherMetrics
            ChoiceChip {
                required property var modelData
                win: projects.win
                text: "+ " + String(modelData.name || "")
                onClicked: projects.toggleAsk(String(modelData.id))
            }
        }
    }
    Label {
        Layout.fillWidth: true
        text: qsTr("Every metric is optional when you mark an item done or add time.")
        color: projects.win.muted
        font.pixelSize: 12
        wrapMode: Text.WordWrap
    }
}
