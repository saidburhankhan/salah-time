import QtQuick
import QtQuick.Controls
import QtQuick.Layouts
import "../controls"
import "ReportText.js" as ReportText

// One horizon on the Reports page (a report.horizons card): its name and
// Day N / length, this week's red / yellow / green days, its streak and next
// checkpoint. Clicking it opens the horizon's report.
Pane {
    id: card
    property var win
    property var entry: ({})
    readonly property var horizon: entry.horizon || ({})
    readonly property var week: entry.week || ({})
    readonly property bool ended: !!horizon.ended_on
    signal opened(string horizonId)
    objectName: "reportsCard_" + String(horizon.id || "")
    Layout.fillWidth: true
    padding: 16
    hoverEnabled: true
    opacity: ended ? 0.8 : 1
    background: Card {
        win: card.win
        border.color: card.hovered ? card.win.selectedBorder : card.win.border
    }

    function open() { opened(String(horizon.id || "")) }

    component Count: RowLayout {
        id: count
        property string colour: ""
        property int value: 0
        spacing: 5
        ColourDot {
            win: card.win
            size: 9
            colour: count.colour
        }
        Label {
            text: String(count.value)
            textFormat: Text.PlainText
            color: count.value > 0 ? card.win.text : card.win.muted
            font.pixelSize: 13
            font.features: { "tnum": 1 }
        }
    }

    contentItem: ColumnLayout {
        spacing: 8
        RowLayout {
            Layout.fillWidth: true
            spacing: 10
            ColourDot {
                win: card.win
                size: 12
                colour: card.entry.colour || null
                over: !!card.entry.over
            }
            Label {
                Layout.fillWidth: true
                text: String(card.horizon.name || "")
                textFormat: Text.PlainText
                elide: Text.ElideRight
                color: card.win.text
                font.pixelSize: 16
                font.weight: Font.DemiBold
            }
            Label {
                objectName: "reportsCardDay"
                text: card.ended ? ReportText.horizonDayText(card.win, card.horizon)
                    : card.horizon.day ? qsTr("Day %1 / %2").arg(card.horizon.day)
                        .arg(card.horizon.length_days === null || card.horizon.length_days === undefined ? "∞" : card.horizon.length_days)
                    : ReportText.horizonDayText(card.win, card.horizon)
                textFormat: Text.PlainText
                color: card.win.muted
                font.pixelSize: 14
                font.features: { "tnum": 1 }
            }
        }
        Label {
            visible: !!card.horizon.outcome
            Layout.fillWidth: true
            text: String(card.horizon.outcome || "")
            textFormat: Text.PlainText
            elide: Text.ElideRight
            color: "#c4c0b8"
            font.pixelSize: 12
        }
        RowLayout {
            Layout.fillWidth: true
            spacing: 14
            Label {
                text: qsTr("This week")
                color: card.win.muted
                font.pixelSize: 12
            }
            Count { objectName: "reportsCardRed"; colour: "red"; value: Number(card.week.red || 0) }
            Count { objectName: "reportsCardYellow"; colour: "yellow"; value: Number(card.week.yellow || 0) }
            Count { objectName: "reportsCardGreen"; colour: "green"; value: Number(card.week.green || 0) }
            Label {
                objectName: "reportsCardStreak"
                Layout.leftMargin: 8
                text: Number(card.entry.streak || 0) === 1 ? qsTr("Streak 1 day") : qsTr("Streak %1 days").arg(Number(card.entry.streak || 0))
                textFormat: Text.PlainText
                color: card.win.muted
                font.pixelSize: 12
            }
            Item { Layout.fillWidth: true }
            Label {
                objectName: "reportsCardCheckpoint"
                text: [ReportText.checkpointText(card.horizon.next_checkpoint) || (card.ended ? "" : qsTr("No checkpoint ahead")),
                       Number(card.horizon.checkpoints_due || 0) > 0 ? qsTr("review due") : ""].filter(Boolean).join("  ·  ")
                textFormat: Text.PlainText
                color: Number(card.horizon.checkpoints_due || 0) > 0 ? "#c49a45" : card.win.muted
                font.pixelSize: 12
            }
        }
    }

    TapHandler { onTapped: card.open() }
    HoverHandler { cursorShape: Qt.PointingHandCursor }
    Keys.onReturnPressed: card.open()
}
