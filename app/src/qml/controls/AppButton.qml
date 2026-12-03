import QtQuick
import QtQuick.Controls
import "FormKeys.js" as FormKeys

// The app's one button (docs/design.md). `role`:
//   "primary"     filled accent, the one main action of a card or form;
//   "neutral"     outline, every other action (the default);
//   "destructive" red text, Delete and nothing else.
// `primary: true` is shorthand for role "primary". `compact` is the small
// size used for Edit and the actions inside a card.
Button {
    id: control
    property var win
    Keys.onPressed: event => FormKeys.route(event, control.win)
    property bool primary: false
    property string role: primary ? "primary" : "neutral"
    property bool compact: false
    readonly property bool isPrimary: role === "primary"
    readonly property bool isDestructive: role === "destructive"
    implicitHeight: compact ? 32 : 42
    // Material's 6 px vertical insets would squash the compact face.
    topInset: compact ? 2 : 6
    bottomInset: compact ? 2 : 6
    leftPadding: compact ? 12 : 17
    rightPadding: compact ? 12 : 17
    contentItem: Text {
        text: control.text
        textFormat: Text.PlainText
        color: !control.enabled ? control.win.muted
            : control.isPrimary ? control.win.primaryText
            : control.isDestructive ? control.win.danger
            : control.win.text
        font.pixelSize: control.compact ? 13 : 14
        font.weight: control.isPrimary ? Font.Medium : Font.Normal
        horizontalAlignment: Text.AlignHCenter
        verticalAlignment: Text.AlignVCenter
    }
    background: Rectangle {
        radius: Math.max(6, theme.radius)
        color: control.isPrimary
            ? (!control.enabled ? control.win.raised : (control.down ? control.win.primaryFillPressed : control.win.primaryFill))
            : (control.down ? control.win.border : (control.hovered && control.enabled ? control.win.hoverFill : "transparent"))
        border.width: 1
        border.color: control.isPrimary
            ? (control.enabled ? control.win.primaryFill : control.win.border)
            : control.isDestructive ? control.win.dangerBorder : control.win.border
    }
}
