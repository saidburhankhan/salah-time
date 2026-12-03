import QtQuick
import QtQuick.Controls
import QtQuick.Layouts
import "../controls"
import "../statistics"
import "../goals/GoalText.js" as GoalText

// The week picker: previous / next, the week label and the last / this week chips.
RowLayout {
    id: bar
    required property var page
    Layout.fillWidth: true
    spacing: 8
    AppButton {
        objectName: "reviewPrevWeek"
        win: page.win
        text: "‹"
        Accessible.name: qsTr("Previous week")
        implicitWidth: 42
        onClicked: page.shift(-1)
    }
    Label {
        objectName: "reviewWeekLabel"
        text: page.weekText(page.week)
        textFormat: Text.PlainText
        color: page.win.text
        font.pixelSize: 16
        font.weight: Font.DemiBold
        horizontalAlignment: Text.AlignHCenter
        Layout.preferredWidth: 220
    }
    AppButton {
        objectName: "reviewNextWeek"
        win: page.win
        text: "›"
        Accessible.name: qsTr("Next week")
        implicitWidth: 42
        enabled: page.week < page.currentWeek
        onClicked: page.shift(1)
    }
    ChoiceChip {
        objectName: "reviewLastWeek"
        win: page.win
        text: qsTr("Last week")
        selected: page.week === page.lastFullWeek
        onClicked: page.setWeek(page.lastFullWeek)
    }
    ChoiceChip {
        objectName: "reviewThisWeek"
        win: page.win
        text: qsTr("This week")
        selected: page.week === page.currentWeek
        onClicked: page.setWeek(page.currentWeek)
    }
    Item { Layout.fillWidth: true }
}
