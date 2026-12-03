import QtQuick
import QtQuick.Controls
import QtQuick.Layouts
import "../controls"

// One metric rating row of the session owner.
RowLayout {
    required property var owner
    id: metricRow
    required property var modelData
    readonly property string metricId: String(modelData.metric_id)
    readonly property var current: owner.values[metricId]
    Layout.fillWidth: true
    spacing: 10
    Label {
        Layout.preferredWidth: 150
        text: String(metricRow.modelData.name || "")
        textFormat: Text.PlainText
        color: owner.win.text
        font.pixelSize: 15
        elide: Text.ElideRight
    }
    // scale: 1..max taps; tapping the chosen one clears it
    Flow {
        visible: metricRow.modelData.kind === "scale"
        Layout.fillWidth: true
        spacing: 6
        Repeater {
            model: metricRow.modelData.kind === "scale"
                ? Number(metricRow.modelData.scale_max || 5) : 0
            ChoiceChip {
                required property int index
                win: owner.win
                implicitWidth: 46
                leftPadding: 0
                rightPadding: 0
                text: String(index + 1)
                selected: metricRow.current === index + 1
                onClicked: owner.setValue(metricRow.metricId,
                    metricRow.current === index + 1 ? undefined : index + 1)
            }
        }
    }
    // count: a number with its unit
    TextField {
        objectName: metricRow.metricId === "distractions" ? "promptDistractions" : ""
        visible: metricRow.modelData.kind === "count"
        Layout.preferredWidth: 120
        text: metricRow.current === undefined ? "" : String(metricRow.current)
        placeholderText: metricRow.metricId === "distractions" ? "0" : ""
        font.family: owner.win.mono
        inputMethodHints: Qt.ImhFormattedNumbersOnly
        validator: DoubleValidator { bottom: 0; decimals: 2 }
        onAccepted: owner.save(false)
        onTextEdited: owner.setValue(metricRow.metricId,
            text.trim() === "" ? undefined : Number(text))
    }
    Label {
        visible: metricRow.modelData.kind === "count" && !!metricRow.modelData.unit
        text: String(metricRow.modelData.unit || "")
        textFormat: Text.PlainText
        color: owner.win.muted
    }
    // check: yes / no
    Row {
        visible: metricRow.modelData.kind === "check"
        spacing: 6
        ChoiceChip {
            win: owner.win
            text: qsTr("Yes")
            selected: metricRow.current === 1
            onClicked: owner.setValue(metricRow.metricId, metricRow.current === 1 ? undefined : 1)
        }
        ChoiceChip {
            win: owner.win
            text: qsTr("No")
            selected: metricRow.current === 0
            onClicked: owner.setValue(metricRow.metricId, metricRow.current === 0 ? undefined : 0)
        }
    }
    Item {
        visible: metricRow.modelData.kind !== "scale"
        Layout.fillWidth: true
    }
}
