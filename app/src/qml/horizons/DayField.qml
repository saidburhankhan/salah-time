import QtQuick
import QtQuick.Controls

// A day typed as YYYY-MM-DD that may stay empty (the placeholder says what
// empty means). `day` is the trimmed text; `valid` a real calendar day.
TextField {
    id: field
    readonly property string day: text.trim()
    readonly property bool empty: day === ""
    readonly property bool valid: /^\d{4}-\d{2}-\d{2}$/.test(day)
        && !isNaN(Date.parse(day)) && new Date(Date.parse(day)).toISOString().slice(0, 10) === day
    inputMethodHints: Qt.ImhDigitsOnly
    validator: RegularExpressionValidator { regularExpression: /[0-9]{0,4}(-[0-9]{0,2}(-[0-9]{0,2})?)?/ }
    placeholderText: qsTr("YYYY-MM-DD")
    font.family: "monospace"
}
