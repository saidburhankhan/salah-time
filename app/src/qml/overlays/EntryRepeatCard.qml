import QtQuick
import QtQuick.Controls
import QtQuick.Layouts
import "../controls"

// The Repeat card of the entry form: one time, daily, weekdays or weekly.
Rectangle {
    required property var form
    property alias conversionDay: conversionDate.text
    readonly property bool conversionDateValid: conversionDate.valid
    visible: !form.backlog
    width: parent.width
    height: Math.max(form.repeat === "weekly" ? 220 : 150, recurrence.implicitHeight + 44)
    radius: theme.radius
    color: form.win.panel
    border.color: form.win.border
    ColumnLayout {
        id: recurrence
        anchors.fill: parent
        anchors.margins: 22
        spacing: 12
        Label {
            text: qsTr("Repeat")
            color: form.win.text
            font.pixelSize: 17
            font.weight: Font.DemiBold
        }
        RowLayout {
            spacing: 8
            Repeater {
                model: [{ id: "none", name: qsTr("One time") },
                    { id: "daily", name: qsTr("Daily") },
                    { id: "weekdays", name: qsTr("Weekdays") },
                    { id: "weekly", name: qsTr("Weekly") }]
                ChoiceChip {
                    required property var modelData
                    win: form.win
                    text: modelData.name
                    objectName: "entryRepeat_" + modelData.id
                    selected: modelData.id !== "weekdays"
                        && form.repeat === modelData.id
                    onClicked: form.selectRepeat(modelData.id)
                }
            }
        }
        ColumnLayout {
            visible: form.convertingRoutine
            Layout.fillWidth: true
            spacing: 6
            Label {
                Layout.fillWidth: true
                text: qsTr("Ends the routine; past days keep it.")
                color: form.win.muted
                wrapMode: Text.WordWrap
            }
            Label {
                text: qsTr("One-time date")
                color: form.win.text
            }
            TrackingDateField {
                id: conversionDate
                objectName: "routineConversionDate"
                Layout.fillWidth: true
                minimumDay: backend.todayDay
                Accessible.name: qsTr("One-time date, YYYY-MM-DD")
            }
            Label {
                visible: !conversionDate.valid
                Layout.fillWidth: true
                text: qsTr("Choose a valid date from today on.")
                color: form.win.muted
                wrapMode: Text.WordWrap
            }
        }
        RowLayout {
            visible: form.repeat === "weekly"
            spacing: 6
            Repeater {
                model: ["mon", "tue", "wed", "thu", "fri", "sat", "sun"]
                ChoiceChip {
                    required property string modelData
                    win: form.win
                    text: form.win.capitalized(modelData)
                    selected: form.days.indexOf(modelData) >= 0
                    onClicked: form.toggleDay(modelData)
                }
            }
        }
        Label {
            visible: form.repeat === "weekly" && form.days.length === 0
            text: qsTr("Pick at least one day")
            color: form.win.muted
            font.pixelSize: 12
        }
    }
}
