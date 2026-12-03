import QtQuick
import qs.Commons
import qs.Ui

// The "what are you logging time to" chips of the log panel: today's items,
// then projects, or a hint to open the app when there is nothing to log to.
Column {
  id: picker

  required property var editor
  visible: editor.logMode
  spacing: Style.space(8)

  Column {
    visible: editor.logMode && editor.targets.length === 0
    width: parent.width
    spacing: Style.space(6)

    Text {
      width: parent.width
      textFormat: Text.PlainText
      text: editor.strings.t("session.nothingToLog")
      color: editor.mutedForeground
      font.family: editor.fontFamily
      font.pixelSize: Style.font.bodySmall
      wrapMode: Text.WordWrap
    }

    Button {
      text: editor.strings.t("session.openApp")
      bordered: true
      foreground: editor.foreground
      fontFamily: editor.fontFamily
      fontSize: Style.font.bodySmall
      onClicked: editor.openAppRequested()
    }
  }

  Repeater {
    model: editor.logMode ? [
      { "caption": editor.strings.t("session.today"), "rows": editor.itemTargets },
      { "caption": editor.strings.t("session.projects"), "rows": editor.projectTargets }
    ] : []

    Column {
      required property var modelData
      visible: modelData.rows.length > 0
      width: picker.width
      spacing: Style.space(3)

      Text {
        textFormat: Text.PlainText
        text: modelData.caption
        color: editor.mutedForeground
        font.family: editor.fontFamily
        font.pixelSize: Style.font.caption
      }

      Flow {
        width: parent.width
        spacing: Style.space(4)

        Repeater {
          model: modelData.rows

          Button {
            required property var modelData
            readonly property string key: modelData.kind + ":" + modelData.id
            text: modelData.label
            // An em space keeps room for the project colour dot.
            iconText: modelData.color !== "" ? " " : ""
            iconSize: Style.font.caption
            leftAlign: true
            selected: editor.targetKey === key
            bordered: true
            foreground: editor.foreground
            fontFamily: editor.fontFamily
            fontSize: Style.font.bodySmall
            horizontalPadding: Style.space(6)
            verticalPadding: Style.space(2)
            width: Math.min(implicitWidth, picker.width)
            onClicked: editor.selectTarget(key)

            Rectangle {
              visible: modelData.color !== ""
              x: parent._reservedContentLeftInset
              anchors.verticalCenter: parent.verticalCenter
              width: Style.space(7)
              height: width
              radius: width / 2
              color: modelData.color !== "" ? modelData.color : "transparent"
            }
          }
        }
      }
    }
  }
}
