import QtQuick
import QtQuick.Controls
import QtQuick.Controls.Basic as Basic
import QtQuick.Layouts
import "../controls"

// The Metrics row of the FilterBar: filter chips and the range editor.
ColumnLayout {
    id: root
    required property var bar
    property alias minField: minField
    property alias maxField: maxField
    visible: bar.showMetrics
    spacing: 14

    RowLayout {
        visible: bar.showMetrics
        Layout.fillWidth: true
        spacing: 8
        FilterRowTitle {
            win: bar.win
            text: qsTr("METRICS")
        }
        Flow {
            objectName: "statsMetricList"
            Layout.fillWidth: true
            spacing: 8
            Repeater {
                model: bar.activeChips
                FilterChip {
                    required property var modelData
                    objectName: "metricChip_" + modelData.key
                    win: bar.win
                    text: String(modelData.text)
                    onEdit: bar.openEditor(String(modelData.key))
                    onRemove: bar.removeChip(String(modelData.key))
                }
            }
            ChoiceChip {
                objectName: "metricAddChip"
                win: bar.win
                text: qsTr("+ Filter")
                selected: bar.editing !== ""
                onClicked: {
                    if (bar.editing !== "")
                        bar.editing = ""
                    else
                        bar.openEditor("minutes")
                }
            }
            ChoiceChip {
                objectName: "metricClearChip"
                visible: bar.activeChips.length > 0
                win: bar.win
                text: qsTr("Clear")
                onClicked: bar.clearMetrics()
            }
        }
    }

    // The range editor: pick Duration or a metric, then its min and max.
    Rectangle {
        objectName: "metricEditor"
        function submitForm() { bar.setMetricRange(bar.editing, minField.text, maxField.text) }
        function cancelForm() { bar.editing = "" }
        visible: bar.showMetrics && bar.editing !== ""
        Layout.fillWidth: true
        Layout.leftMargin: 84
        implicitHeight: editor.implicitHeight + 28
        radius: Math.max(6, theme.radius)
        color: bar.win.card
        border.color: bar.win.border
        ColumnLayout {
            id: editor
            anchors.left: parent.left
            anchors.right: parent.right
            anchors.top: parent.top
            anchors.margins: 14
            spacing: 12
            Flow {
                Layout.fillWidth: true
                spacing: 8
                ChoiceChip {
                    win: bar.win
                    text: qsTr("Duration")
                    selected: bar.editing === "minutes"
                    onClicked: bar.openEditor("minutes")
                }
                Repeater {
                    model: bar.filterMetrics
                    ChoiceChip {
                        required property var modelData
                        objectName: "metricFilter_" + String(modelData.id)
                        win: bar.win
                        text: String(modelData.name || modelData.id)
                        selected: bar.editing === String(modelData.id)
                        onClicked: bar.openEditor(String(modelData.id))
                    }
                }
            }
            RowLayout {
                spacing: 8
                TextField {
                    id: minField
                    objectName: "metricMinField"
                    Layout.preferredWidth: 96
                    placeholderText: qsTr("min")
                    font.family: bar.win.mono
                    inputMethodHints: Qt.ImhFormattedNumbersOnly
                    validator: DoubleValidator { bottom: 0; decimals: 2 }
                    onAccepted: bar.setMetricRange(bar.editing, text, maxField.text)
                }
                Label {
                    text: "–"
                    color: bar.win.muted
                }
                TextField {
                    id: maxField
                    objectName: "metricMaxField"
                    Layout.preferredWidth: 96
                    placeholderText: qsTr("max")
                    font.family: bar.win.mono
                    inputMethodHints: Qt.ImhFormattedNumbersOnly
                    validator: DoubleValidator { bottom: 0; decimals: 2 }
                    onAccepted: bar.setMetricRange(bar.editing, minField.text, text)
                }
                Label {
                    text: bar.editorHint()
                    textFormat: Text.PlainText
                    color: bar.win.muted
                    font.pixelSize: 13
                    Layout.leftMargin: 4
                }
                Item {
                    Layout.fillWidth: true
                }
                AppButton {
                    win: bar.win
                    text: qsTr("Cancel")
                    onClicked: bar.editing = ""
                }
                AppButton {
                    objectName: "metricApplyButton"
                    win: bar.win
                    primary: true
                    text: qsTr("Apply")
                    onClicked: bar.setMetricRange(bar.editing, minField.text, maxField.text)
                }
            }
            AppButton {
                objectName: "metricPresenceButton"
                visible: !minField.text.trim() && !maxField.text.trim()
                win: bar.win
                text: qsTr("Only sessions with a value")
                onClicked: bar.requireMetric(bar.editing)
            }
        }
    }
}
