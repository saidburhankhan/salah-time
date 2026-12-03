import QtQuick
import QtQuick.Controls
import QtQuick.Layouts
import "../controls"
import "../reports"
import "../reports/ReportText.js" as ReportText
import "../goals/GoalText.js" as GoalText

// The final checkpoint: renew the horizon (a new length or open-ended) or end it.
ReportSection {
    id: decision
    required property var page
    objectName: "checkpointHorizonDecision"
    visible: page.due && !!page.current.final
    win: page.win
    title: qsTr("The horizon")
    detail: qsTr("final checkpoint")
    Label {
        Layout.fillWidth: true
        text: qsTr("Renew starts a successor the day after Day %1 with the same name and outcome and a copy of each goal still active; End closes it and its goals on Day %1.")
            .arg(page.due ? page.current.checkpoint : 0)
        textFormat: Text.PlainText
        wrapMode: Text.WordWrap
        color: page.win.muted
        font.pixelSize: 12
    }
    RowLayout {
        spacing: 8
        Repeater {
            model: page.due ? (page.current.horizon_decisions || []) : []
            ChoiceChip {
                required property string modelData
                objectName: "checkpointHorizonDecision_" + modelData
                win: page.win
                implicitHeight: 34
                text: ReportText.decisionText(modelData)
                selected: page.draftNow.horizonDecision === modelData
                onClicked: page.setDraft("horizonDecision", modelData)
            }
        }
        Label {
            visible: page.draftNow.horizonDecision === "renew"
            Layout.leftMargin: 12
            text: page.due && page.current.horizon.length_days
                ? qsTr("New length (default %1)").arg(page.current.horizon.length_days) : qsTr("New length")
            textFormat: Text.PlainText
            color: page.win.muted
            font.pixelSize: 13
        }
        TextField {
            objectName: "checkpointRenewLength"
            visible: page.draftNow.horizonDecision === "renew"
            Layout.preferredWidth: 110
            enabled: !page.draftNow.open
            validator: IntValidator { bottom: 1; top: 36500 }
            text: page.draftNow.length
            onTextEdited: page.setDraft("length", text)
        }
        Label {
            visible: page.draftNow.horizonDecision === "renew"
            text: qsTr("days")
            color: page.win.muted
            font.pixelSize: 13
        }
        ChoiceChip {
            objectName: "checkpointRenewOpen"
            visible: page.draftNow.horizonDecision === "renew"
            win: page.win
            implicitHeight: 34
            text: (page.draftNow.open ? "✓ " : "") + qsTr("Open-ended")
            selected: page.draftNow.open
            onClicked: page.setDraft("open", !page.draftNow.open)
        }
    }
}
