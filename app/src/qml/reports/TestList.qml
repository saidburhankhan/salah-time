import QtQuick
import QtQuick.Controls
import QtQuick.Layouts
import "ReportText.js" as ReportText

// Outcome tests by day: date · title · values.
ColumnLayout {
    id: list
    property var win
    property var tests: []
    property string emptyText: ""
    spacing: 4
    Label {
        visible: list.tests.length > 0
        text: qsTr("Outcome tests")
        color: list.win.muted
        font.pixelSize: 12
    }
    Repeater {
        model: list.tests
        RowLayout {
            id: test
            required property var modelData
            Layout.fillWidth: true
            spacing: 10
            Label {
                Layout.preferredWidth: 90
                text: list.win.dateLabel(test.modelData.day)
                textFormat: Text.PlainText
                color: list.win.muted
                font.pixelSize: 12
                font.family: list.win.mono
            }
            Label {
                Layout.fillWidth: true
                text: test.modelData.title
                textFormat: Text.PlainText
                elide: Text.ElideRight
                color: list.win.text
                font.pixelSize: 12
            }
            Label {
                text: ReportText.testValues(list.win, test.modelData)
                textFormat: Text.PlainText
                color: list.win.text
                font.pixelSize: 12
                font.features: { "tnum": 1 }
            }
        }
    }
    Label {
        visible: list.tests.length === 0 && list.emptyText !== ""
        text: list.emptyText
        textFormat: Text.PlainText
        color: list.win.muted
        font.pixelSize: 12
    }
}
