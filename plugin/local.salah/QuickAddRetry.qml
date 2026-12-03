import QtQuick
import qs.Commons
import qs.Ui

// Quick add's save-in-progress line, with retry and dismiss after a failure.
Column {
  id: retry

  required property var adder
  visible: !!adder.itemAttempt || adder.taskAdded
  width: parent.width
  spacing: Style.space(3)

  component SheetButton: Button {
    foreground: retry.adder.foreground
    bordered: true
    fontFamily: retry.adder.fontFamily
    fontSize: Style.font.bodySmall
    verticalPadding: Style.space(2)
    opacity: enabled ? 1 : 0.45
  }

  Text {
    width: parent.width
    textFormat: Text.PlainText
    text: {
      if (adder.submitting) return adder.strings.t(adder.taskAdded ? "creation.savingResources" : "creation.savingTask")
      if (adder.itemAttempt) return adder.strings.t("creation.itemConfirmationFailed")
      var failed = adder.resourceBatch && adder.resourceBatch.failed[0]
      if (!failed) return ""
      var summary = adder.strings.t("creation.resourceSaveFailed")
      return failed.error ? summary + " " + failed.error : summary
    }
    color: adder.foreground
    font.family: adder.fontFamily
    font.pixelSize: Style.font.bodySmall
    wrapMode: Text.Wrap
    maximumLineCount: 3
    elide: Text.ElideRight
  }

  Row {
    visible: !adder.submitting
    spacing: Style.space(5)

    SheetButton {
      text: adder.strings.t(adder.taskAdded ? "creation.retryResources" : "creation.retryTask")
      onClicked: {
        if (adder.taskAdded) adder.retryResources()
        else adder.submit(false)
      }
    }

    SheetButton {
      text: adder.strings.t("creation.dismiss")
      onClicked: adder.dismiss()
    }
  }
}
