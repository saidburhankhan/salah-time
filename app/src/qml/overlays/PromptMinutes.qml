import QtQuick
import QtQuick.Controls
import QtQuick.Layouts
import "../controls"

// The minutes (or worked) field of the session prompt.
ColumnLayout {
    required property var prompt
    property alias minutesField: minutesField
    visible: prompt.pauseMode || prompt.needsMinutes
    Layout.fillWidth: true
    spacing: 8
    Label {
        text: prompt.pauseMode ? qsTr("Worked") : qsTr("Minutes")
        color: prompt.win.muted
        font.pixelSize: 13
    }
    RowLayout {
        spacing: 8
        TextField {
            id: minutesField
            objectName: "sessionMinutesField"
            Layout.preferredWidth: 110
            placeholderText: prompt.pauseMode ? qsTr("min") : ""
            font.family: prompt.win.mono
            inputMethodHints: Qt.ImhDigitsOnly
            validator: IntValidator {
                bottom: 1
                top: prompt.pauseMode ? prompt.workedCap : 1440
            }
            onAccepted: prompt.save(false)
        }
        Repeater {
            model: prompt.pauseMode ? [5, 15, 30] : [15, 30, 45, 60, 90]
            ChoiceChip {
                required property int modelData
                objectName: prompt.pauseMode ? "subtractWorked" + modelData : ""
                win: prompt.win
                text: prompt.pauseMode ? qsTr("−%1").arg(modelData) : qsTr("%1 min").arg(modelData)
                selected: !prompt.pauseMode && prompt.minutes === modelData
                onClicked: {
                    var current = minutesField.acceptableInput ? prompt.minutes : prompt.initialMinutes
                    minutesField.text = String(prompt.pauseMode
                        ? Math.max(1, Math.min(prompt.workedCap, current - modelData)) : modelData)
                }
            }
        }
    }
    Label {
        objectName: "sessionStaleNote"
        visible: prompt.pauseMode && prompt.stale
        Layout.fillWidth: true
        text: qsTr("This timer ran past Sleep, so it stops there: at most %1 min.").arg(prompt.workedCap)
        textFormat: Text.PlainText
        color: prompt.win.muted
        font.pixelSize: 13
        wrapMode: Text.WordWrap
    }
}
