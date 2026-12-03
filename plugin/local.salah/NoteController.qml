import QtQuick
import "SessionLogic.js" as SessionLogic

// The one open note: which field owns it, its draft, and its save/close rules.
QtObject {
  required property var host

  property string noteSource: ""
  property var noteTarget: null
  property var focusedNoteField: null
  property string noteDraft: ""
  property string noteOp: ""
  property string noteError: ""
  property var noteSubmission: null

  function openNote(source) {
    if (host.canAnnotateTimer) beginNote(source, SessionLogic.noteTarget("append", host.runningTimer))
  }

  function beginNote(source, target) {
    if (!target) return
    if (noteSource === source) {
      host.noteFocusRequested()
      return
    }
    if (!leaveNote()) return
    noteTarget = target
    noteDraft = target.original
    noteError = ""
    noteSource = source
  }

  function leaveNote() {
    if (noteSource === "") return true
    if (noteOp || noteTarget && noteDraft !== noteTarget.original) {
      if (!noteOp) noteError = host.tr.t("session.unsavedNote")
      host.noteFocusRequested()
      return false
    }
    closeNote()
    return true
  }

  function closeNote() {
    if (noteOp) return
    var restoreFocus = noteSource !== "" && noteSource !== "bar" && host.opened
    noteSource = ""
    noteTarget = null
    focusedNoteField = null
    noteDraft = ""
    noteError = ""
    noteSubmission = null
    if (restoreFocus && host.panelContent) host.panelContent.forceActiveFocus()
  }

  function saveNote() {
    if (!noteTarget || noteOp) return
    var value = noteDraft.trim()
    if (value === "") {
      noteError = host.tr.t("session.noteRequired")
      host.noteFocusRequested()
      return
    }
    if (Array.from(value).length > noteTarget.limit) {
      noteError = host.tr.t("session.noteLimit").arg(noteTarget.limit)
      return
    }
    if (!noteSubmission && value === noteTarget.original.trim()) {
      closeNote()
      return
    }
    noteError = ""
    noteSubmission = SessionLogic.noteAttempt(noteSubmission, noteTarget, value, host.resourceClient.newOpId)
    noteOp = host.beginOp("note", "", "", noteSubmission.opId)
    host.resourceClient.rpcMutation(noteOp, noteSubmission.method, Object.assign({}, noteSubmission.params))
  }
}
