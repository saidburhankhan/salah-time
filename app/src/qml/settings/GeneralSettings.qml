import QtQuick
import QtQuick.Controls
import QtQuick.Layouts
import "../controls"

Item {
    id: general
    property var win

    ColumnLayout {
        width: Math.min(620, parent.width)
        anchors.top: parent.top
        anchors.left: parent.left
        spacing: 18

        Card {
            win: general.win
            Layout.fillWidth: true
            Layout.preferredHeight: sleepColumn.implicitHeight + 44
            ColumnLayout {
                id: sleepColumn
                function submitForm() { backend.setSleepTime(sleepField.text) }
                function cancelForm() { sleepField.text = backend.config.sleepTime || "23:00" }
                anchors.left: parent.left
                anchors.right: parent.right
                anchors.top: parent.top
                anchors.margins: 22
                spacing: 6
                Label {
                    text: qsTr("Sleep time")
                    color: general.win.text
                    font.pixelSize: 17
                    font.weight: Font.Medium
                }
                Label {
                    text: qsTr("The end of your Isha planning block.")
                    color: general.win.muted
                }
                RowLayout {
                    Layout.topMargin: 10
                    spacing: 10
                    TextField {
                        id: sleepField
                        text: backend.config.sleepTime || "23:00"
                        placeholderText: "HH:MM"
                        font.family: general.win.mono
                        Layout.preferredWidth: 160
                    }
                    AppButton {
                        win: general.win
                        text: qsTr("Save")
                        primary: true
                        onClicked: backend.setSleepTime(sleepField.text)
                    }
                }
            }
        }

        Card {
            win: general.win
            Layout.fillWidth: true
            Layout.preferredHeight: settleColumn.implicitHeight + 44
            ColumnLayout {
                id: settleColumn
                readonly property int value: parseInt(settleField.text, 10)
                readonly property bool valid: /^\d{1,2}$/.test(settleField.text) && value >= 0 && value <= 60
                function submitForm() { if (valid) backend.setSettleDays(value) }
                function cancelForm() { settleField.text = String(backend.config.settleDays) }
                anchors.left: parent.left
                anchors.right: parent.right
                anchors.top: parent.top
                anchors.margins: 22
                spacing: 6
                Label {
                    text: qsTr("Settle days")
                    color: general.win.text
                    font.pixelSize: 17
                    font.weight: Font.Medium
                }
                Label {
                    Layout.fillWidth: true
                    text: qsTr("Moving a task to another project or epic moves its sessions from this many past days; older sessions stay where they were.")
                    color: general.win.muted
                    wrapMode: Text.WordWrap
                }
                RowLayout {
                    Layout.topMargin: 10
                    spacing: 10
                    TextField {
                        id: settleField
                        objectName: "settleDaysField"
                        text: String(backend.config.settleDays)
                        placeholderText: "0–60"
                        inputMethodHints: Qt.ImhDigitsOnly
                        validator: IntValidator { bottom: 0; top: 60 }
                        font.family: general.win.mono
                        Layout.preferredWidth: 160
                    }
                    AppButton {
                        objectName: "settleDaysSave"
                        win: general.win
                        text: qsTr("Save")
                        primary: true
                        enabled: settleColumn.valid && settleColumn.value !== backend.config.settleDays
                        onClicked: settleColumn.submitForm()
                    }
                }
            }
        }

        // The horizon: the shared clock long-term goals join. Its start day and
        // block length change only before Day 1 (the server refuses later).
        Card {
            objectName: "horizonSettingsCard"
            win: general.win
            Layout.fillWidth: true
            Layout.preferredHeight: horizonColumn.implicitHeight + 44
            ColumnLayout {
                id: horizonColumn
                readonly property var clock: backend.horizon.horizon || null
                readonly property bool started: !!clock && clock.day !== null && clock.day !== undefined
                property bool saving: false
                property string errorText: ""
                function reset() {
                    startField.text = clock ? String(clock.start_day) : ""
                    blockField.text = clock ? String(clock.block_days) : "100"
                    errorText = ""
                }
                function submitForm() {
                    if (started || saving) return
                    errorText = ""
                    saving = true
                    backend.setHorizon(startField.text, parseInt(blockField.text, 10) || 0)
                }
                function cancelForm() { reset() }
                onClockChanged: if (!saving) reset()
                Component.onCompleted: {
                    backend.loadHorizon()
                    reset()
                }
                Connections {
                    target: backend
                    function onHorizonWriteFinished(kind, ok, message) {
                        if (kind !== "horizon" || !horizonColumn.saving) return
                        horizonColumn.saving = false
                        if (ok) horizonColumn.reset()
                        else horizonColumn.errorText = message
                    }
                }
                anchors.left: parent.left
                anchors.right: parent.right
                anchors.top: parent.top
                anchors.margins: 22
                spacing: 6
                Label {
                    text: qsTr("Horizon")
                    color: general.win.text
                    font.pixelSize: 17
                    font.weight: Font.Medium
                }
                Label {
                    Layout.fillWidth: true
                    text: !horizonColumn.clock
                        ? qsTr("A shared clock for long-term goals: Day 1 is its start, counted in blocks. Projects join it from their editor.")
                        : horizonColumn.started
                            ? qsTr("Day %1 · block %2 of %3 days. The start and block length are fixed from Day 1.")
                                .arg(horizonColumn.clock.day).arg(horizonColumn.clock.block).arg(horizonColumn.clock.block_days)
                            : qsTr("Day 1 is %1, in %2 days. The start and block length can change until then.")
                                .arg(horizonColumn.clock.start_day).arg(horizonColumn.clock.starts_in)
                    textFormat: Text.PlainText
                    color: general.win.muted
                    wrapMode: Text.WordWrap
                }
                RowLayout {
                    Layout.topMargin: 10
                    spacing: 10
                    TextField {
                        id: startField
                        objectName: "horizonStartField"
                        enabled: !horizonColumn.started
                        placeholderText: qsTr("Start day")
                        font.family: general.win.mono
                        Layout.preferredWidth: 180
                    }
                    TextField {
                        id: blockField
                        objectName: "horizonBlockField"
                        enabled: !horizonColumn.started
                        placeholderText: qsTr("Block days")
                        inputMethodHints: Qt.ImhDigitsOnly
                        validator: IntValidator { bottom: 7; top: 365 }
                        font.family: general.win.mono
                        Layout.preferredWidth: 140
                    }
                    AppButton {
                        objectName: "horizonSave"
                        win: general.win
                        text: horizonColumn.clock ? qsTr("Save") : qsTr("Start horizon")
                        primary: true
                        enabled: !horizonColumn.started && !horizonColumn.saving && startField.text.trim() !== ""
                        onClicked: horizonColumn.submitForm()
                    }
                }
                Label {
                    visible: horizonColumn.errorText !== ""
                    Layout.fillWidth: true
                    text: horizonColumn.errorText
                    textFormat: Text.PlainText
                    color: "#b5574a"
                    wrapMode: Text.WordWrap
                }
            }
        }

        Card {
            win: general.win
            Layout.fillWidth: true
            Layout.preferredHeight: prayerColumn.implicitHeight + 44
            ColumnLayout {
                id: prayerColumn
                anchors.left: parent.left
                anchors.right: parent.right
                anchors.top: parent.top
                anchors.margins: 22
                spacing: 12
                Label {
                    text: qsTr("Prayer calculation")
                    color: general.win.text
                    font.pixelSize: 17
                    font.weight: Font.Medium
                }
                RowLayout {
                    Layout.fillWidth: true
                    Label {
                        text: qsTr("Location")
                        color: general.win.muted
                        Layout.fillWidth: true
                    }
                    Label {
                        text: general.win.locationName()
                        textFormat: Text.PlainText
                        color: general.win.text
                        font.family: general.win.mono
                    }
                }
                RowLayout {
                    Layout.fillWidth: true
                    Label {
                        text: qsTr("Method")
                        color: general.win.muted
                        Layout.fillWidth: true
                    }
                    Label {
                        text: general.win.methodName()
                        textFormat: Text.PlainText
                        color: general.win.text
                        font.family: general.win.mono
                    }
                }
                Repeater {
                    model: [
                        { name: qsTr("Asr"), value: general.win.capitalized(backend.config.asr) || "—" },
                        { name: qsTr("Coordinates"),
                          value: backend.config.latitude || backend.config.longitude
                              ? Number(backend.config.latitude).toFixed(3) + ", " + Number(backend.config.longitude).toFixed(3)
                              : "—" },
                        { name: qsTr("Location source"),
                          value: backend.config.autoLocation
                              ? qsTr("Automatic") + (backend.config.lastLocationProvider ? " · " + backend.config.lastLocationProvider : "")
                              : qsTr("Manual") }
                    ]
                    RowLayout {
                        required property var modelData
                        Layout.fillWidth: true
                        Label {
                            text: modelData.name
                            color: general.win.muted
                            Layout.fillWidth: true
                        }
                        Label {
                            text: modelData.value
                            textFormat: Text.PlainText
                            color: general.win.text
                            font.family: general.win.mono
                        }
                    }
                }
                Label {
                    Layout.topMargin: 4
                    text: qsTr("Change location and calculation method with the salah CLI.")
                    color: general.win.muted
                    font.pixelSize: 12
                }
            }
        }
    }
}
