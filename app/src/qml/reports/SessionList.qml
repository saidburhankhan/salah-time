import QtQuick
import QtQuick.Controls
import QtQuick.Layouts
import "../controls"

// One row per counted session: time, task / project, minutes, note.
ColumnLayout {
    id: sessionList
    property var win
    property var rows: []
    Layout.fillWidth: true
    spacing: 6
    Repeater {
        model: sessionList.rows
        RowLayout {
            id: sessionRow
            required property var modelData
            objectName: "horizonSession_" + modelData.id
            Layout.fillWidth: true
            spacing: 10
            Label {
                objectName: "horizonSessionTime"
                Layout.preferredWidth: 52
                text: sessionRow.modelData.start || "—"
                textFormat: Text.PlainText
                color: sessionList.win.muted
                font.pixelSize: 13
                font.features: { "tnum": 1 }
            }
            Rectangle {
                width: 8
                height: 8
                radius: 4
                color: String(((sessionRow.modelData.project || {}).color) || sessionList.win.muted)
            }
            Label {
                objectName: "horizonSessionTitle"
                Layout.preferredWidth: 300
                text: {
                    var r = sessionRow.modelData
                    var parts = []
                    if (r.item && r.item.title) parts.push(String(r.item.title))
                    var where = [r.project ? String(r.project.name) : "", r.epic_name ? String(r.epic_name) : ""].filter(Boolean).join(" / ")
                    if (where) parts.push(where)
                    return parts.length ? parts.join("  ·  ") : qsTr("No project")
                }
                textFormat: Text.PlainText
                elide: Text.ElideRight
                color: sessionList.win.text
                font.pixelSize: 13
            }
            Label {
                objectName: "horizonSessionMinutes"
                Layout.preferredWidth: 70
                horizontalAlignment: Text.AlignRight
                text: sessionList.win.durationText(Number(sessionRow.modelData.minutes || 0))
                textFormat: Text.PlainText
                color: sessionList.win.text
                font.pixelSize: 13
                font.features: { "tnum": 1 }
            }
            Label {
                objectName: "horizonSessionNote"
                Layout.fillWidth: true
                text: String(sessionRow.modelData.note || "")
                textFormat: Text.PlainText
                elide: Text.ElideRight
                color: sessionList.win.muted
                font.pixelSize: 12
            }
        }
    }
}
