import QtQuick
import QtQuick.Controls
import QtQuick.Layouts
import "../controls"
import "../statistics"
import "../goals/GoalText.js" as GoalText

// Open backlog and distractions per hour, this and the previous week.
Pane {
    id: figures
    required property var page
    Layout.fillWidth: true
    padding: 18
    background: Card { win: page.win }
    contentItem: ColumnLayout {
        spacing: 10
        RowLayout {
            Layout.fillWidth: true
            spacing: 24
            ColumnLayout {
                spacing: 2
                Label { text: qsTr("Open backlog"); color: page.win.muted; font.pixelSize: 12 }
                Label {
                    objectName: "reviewBacklogCount"
                    text: page.summary ? String(page.summary.open_backlog_count) : "—"
                    textFormat: Text.PlainText
                    color: page.win.text
                    font.pixelSize: 20
                }
            }
            ColumnLayout {
                spacing: 2
                Label { text: qsTr("Distractions per hour"); color: page.win.muted; font.pixelSize: 12 }
                Label {
                    objectName: "reviewDistractions"
                    text: page.summary ? page.perHour(page.summary.distractions_per_hour) : "—"
                    textFormat: Text.PlainText
                    color: page.win.text
                    font.pixelSize: 20
                }
            }
            ColumnLayout {
                spacing: 2
                Label { text: qsTr("Previous week"); color: page.win.muted; font.pixelSize: 12 }
                Label {
                    objectName: "reviewPreviousDistractions"
                    text: page.summary ? page.perHour(page.summary.previous_distractions_per_hour) : "—"
                    textFormat: Text.PlainText
                    color: page.win.muted
                    font.pixelSize: 20
                }
            }
            Item { Layout.fillWidth: true }
        }
    }
}
