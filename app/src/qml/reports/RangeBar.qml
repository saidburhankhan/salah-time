import QtQuick
import QtQuick.Controls
import QtQuick.Layouts
import "../controls"
import "ReportText.js" as ReportText

// The header and range controls of one horizon's report: back, name, Day N,
// the range switch, previous / next, Show by and the custom from / to.
ColumnLayout {
    id: bar
    property var view
    Layout.fillWidth: true
    spacing: 14
    RowLayout {
        Layout.fillWidth: true
        spacing: 10
        AppButton {
            objectName: "horizonReportBack"
            win: view.win
            text: "‹ " + qsTr("Reports")
            onClicked: view.back()
        }
        Label {
            objectName: "horizonReportName"
            text: String(view.horizon.name || "")
            textFormat: Text.PlainText
            elide: Text.ElideRight
            Layout.maximumWidth: 360
            color: view.win.text
            font.pixelSize: 20
            font.weight: Font.DemiBold
        }
        Label {
            text: ReportText.horizonDayText(view.win, view.horizon)
            textFormat: Text.PlainText
            color: view.win.muted
            font.pixelSize: 14
        }
        Item { Layout.fillWidth: true }
        // Range: a neutral segmented control (docs/design.md).
        Segmented {
            objectName: "horizonRangeControl"
            win: view.win
            namePrefix: "horizonRange_"
            model: [{ id: "day", name: qsTr("Day") }, { id: "week", name: qsTr("Week") }, { id: "month", name: qsTr("Month") },
                    { id: "block", name: qsTr("Block") }, { id: "all", name: qsTr("All") }, { id: "custom", name: qsTr("Custom") }]
            current: view.range
            onPicked: id => view.setRange(id)
        }
    }
    RowLayout {
        Layout.fillWidth: true
        spacing: 8
        AppButton {
            objectName: "horizonReportPrev"
            visible: view.range !== "all"
            win: view.win
            text: "‹"
            Accessible.name: qsTr("Previous")
            implicitWidth: 42
            enabled: !!view.series && !!view.shownRange.prev
            onClicked: view.step(view.shownRange.prev)
        }
        Label {
            objectName: "horizonReportPeriod"
            Layout.preferredWidth: 340
            horizontalAlignment: Text.AlignHCenter
            text: String(view.shownRange.label || "")
            textFormat: Text.PlainText
            color: view.win.text
            font.pixelSize: 15
            font.weight: Font.DemiBold
        }
        AppButton {
            objectName: "horizonReportNext"
            visible: view.range !== "all"
            win: view.win
            text: "›"
            Accessible.name: qsTr("Next")
            implicitWidth: 42
            enabled: !!view.series && !!view.shownRange.next
            onClicked: view.step(view.shownRange.next)
        }
        AppButton {
            objectName: "horizonReportCurrent"
            visible: view.range !== "all" && view.range !== "custom"
            win: view.win
            enabled: view.anchor !== ""
            text: qsTr("Current")
            onClicked: view.anchor = ""
        }
        Item { Layout.fillWidth: true }
        // Show by: the bucket size, only the sizes this range allows.
        Label {
            text: qsTr("Show by")
            color: view.win.muted
            font.pixelSize: 13
        }
        Segmented {
            objectName: "horizonShowByControl"
            win: view.win
            namePrefix: "horizonShowBy_"
            segmentHeight: 32
            model: ["hour", "day", "week", "month"].map(by => ({ id: by, name: view.showByName(by), enabled: view.showByChoices.indexOf(by) >= 0 }))
            current: view.showBy
            onPicked: id => view.setShowBy(id)
        }
        Label {
            visible: !!view.series
            text: qsTr("%1 counted").arg(view.win.durationText(Number((view.series || {}).minutes || 0)))
            textFormat: Text.PlainText
            color: view.win.muted
            font.pixelSize: 13
        }
    }
    // Custom: from and to, clipped to the horizon's start and its last day.
    RowLayout {
        objectName: "horizonCustomRange"
        visible: view.range === "custom"
        Layout.fillWidth: true
        spacing: 8
        Label {
            text: qsTr("From")
            color: view.win.muted
            font.pixelSize: 13
        }
        TrackingDateField {
            id: customFromField
            objectName: "horizonCustomFrom"
            Layout.preferredWidth: 130
            text: String(view.shownRange.from || "")
            Accessible.name: qsTr("Custom range first day, YYYY-MM-DD")
            onAccepted: customApply.clicked()
        }
        Label {
            text: qsTr("to")
            color: view.win.muted
            font.pixelSize: 13
        }
        TrackingDateField {
            id: customToField
            objectName: "horizonCustomTo"
            Layout.preferredWidth: 130
            text: String(view.shownRange.to || "")
            Accessible.name: qsTr("Custom range last day, YYYY-MM-DD")
            onAccepted: customApply.clicked()
        }
        AppButton {
            id: customApply
            objectName: "horizonCustomApply"
            win: view.win
            text: qsTr("Show")
            enabled: customFromField.valid && customToField.valid
            onClicked: view.applyCustom(customFromField.day, customToField.day)
        }
        Label {
            Layout.fillWidth: true
            text: qsTr("Kept within the horizon's days")
            textFormat: Text.PlainText
            elide: Text.ElideRight
            color: view.win.muted
            font.pixelSize: 12
        }
    }
}
