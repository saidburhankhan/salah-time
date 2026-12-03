import QtQuick
import QtQuick.Controls
import QtQuick.Layouts
import "../controls"
import "../statistics"
import "../goals/GoalText.js" as GoalText

// A week total list (minutes by project or by epic): one bar per row.
Pane {
    id: totals
    required property var page
    property string title: ""
    property var rows: []
    property bool byEpic: false
    component SectionTitle: ReviewSectionTitle { win: totals.page.win }
    component Total: RowLayout {
        id: total
        property string name: ""
        property real minutes: 0
        property real maxMinutes: 1
        Layout.fillWidth: true
        spacing: 12
        Label {
            Layout.preferredWidth: 150
            text: total.name
            textFormat: Text.PlainText
            elide: Text.ElideRight
            color: totals.page.win.text
            font.pixelSize: 13
        }
        Rectangle {
            Layout.fillWidth: true
            implicitHeight: 6
            radius: 3
            color: totals.page.win.border
            Rectangle {
                width: parent.width * total.minutes / Math.max(1, total.maxMinutes)
                height: parent.height
                radius: 3
                color: totals.page.win.neutralMark
            }
        }
        Label {
            Layout.preferredWidth: 64
            horizontalAlignment: Text.AlignRight
            text: totals.page.win.durationText(total.minutes)
            textFormat: Text.PlainText
            color: totals.page.win.text
            font.pixelSize: 13
            font.features: { "tnum": 1 }
        }
    }
    readonly property real largest: rows.reduce((m, r) => Math.max(m, r.minutes), 1)
    Layout.fillWidth: true
    Layout.alignment: Qt.AlignTop
    padding: 18
    background: Card { win: page.win }
    contentItem: ColumnLayout {
        spacing: 9
        SectionTitle { text: totals.title }
        Repeater {
            model: totals.rows
            Total {
                required property var modelData
                name: {
                    var epic = totals.byEpic ? page.win.epicById(modelData.id) : null
                    var project = page.win.projectById(totals.byEpic ? epic?.project_id : modelData.id)
                    return page.win.reportLabel(modelData.name, epic?.paused || project?.archived)
                }
                minutes: modelData.minutes
                maxMinutes: totals.largest
            }
        }
        Label {
            visible: totals.rows.length === 0
            text: qsTr("No tracked minutes this week.")
            color: page.win.muted
            font.pixelSize: 13
        }
    }
}
