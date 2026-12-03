import QtQuick

// The window's overlay-closing and note-editor logic: which note editor is
// active, Enter/Escape routing to the focused form or the top overlay. The
// window keeps wrappers for each function.
QtObject {
    id: coordinator
    required property var win
    // The overlays and pages this routes to.
    required property var sessionPrompt
    required property var entryPopup
    required property var quickPopup
    required property var scheduleDialog
    required property var routineEndDialog
    required property var resourceDrawer
    required property var backlogDrag
    required property var pages
    required property var toast
    readonly property var activeFocusItem: win.activeFocusItem

    property var activeNoteEditor: null
    property int activeNotePage: 0
    function claimNoteEditor(editor) {
        if (activeNoteEditor && activeNoteEditor !== editor) {
            if (activeNoteEditor.dirty) {
                toast.show(qsTr("Unsaved note"))
                if (!activeNoteEditor.visible && win.page !== activeNotePage)
                    win.page = activeNotePage
                activeNoteEditor.focusDraft()
                return false
            }
            activeNoteEditor.cancel()
        }
        activeNoteEditor = editor
        activeNotePage = win.page
        return true
    }
    function releaseNoteEditor(editor) {
        if (activeNoteEditor === editor) activeNoteEditor = null
    }
    function noteIsIn(scope) {
        for (var item = activeNoteEditor; item; item = item.parent)
            if (item === scope) return true
        return false
    }
    function formAction(name) {
        for (var item = activeFocusItem; item; item = item.parent) {
            if (item.visible && item.enabled && typeof item[name] === "function") return item
        }
        return null
    }
    function submitForm() {
        var form = formAction("submitForm")
        if (form) form.submitForm()
        else if (win.sessionPromptVisible) sessionPrompt.save(false)
        else if (win.entryVisible) entryPopup.submitPrimary()
        else if (win.quickVisible) quickPopup.submit()
    }
    function canSubmitForm() {
        return formAction("submitForm") !== null || win.sessionPromptVisible || win.entryVisible || win.quickVisible
    }
    function closeTopOverlay() {
        var form = formAction("cancelForm")
        if (form) { form.cancelForm(); return true }
        if (activeNoteEditor && !win.sessionPromptVisible && !win.entryVisible && !win.quickVisible && !win.helpVisible
                && !scheduleDialog.visible && !routineEndDialog.visible && !resourceDrawer.opened) {
            activeNoteEditor.cancel()
            return true
        }
        if (scheduleDialog.visible) { if (!scheduleDialog.waitingId) scheduleDialog.close(); return true }
        if (routineEndDialog.opened) {
            if (!routineEndDialog.waiting) routineEndDialog.close()
            return true
        }
        if (resourceDrawer.opened) { resourceDrawer.cancel(); return true }
        if (win.sessionPromptVisible) { sessionPrompt.cancel(); return true }
        if (win.entryVisible && entryPopup.saving) return true
        if (win.entryVisible && entryPopup.confirming) { entryPopup.confirming = false; return true }
        if (win.helpVisible) { win.helpVisible = false; return true }
        if (win.entryVisible) { win.entryVisible = false; return true }
        if (win.quickVisible) { win.quickVisible = false; return true }
        if (win.dragging) { win.finishDrag(true); return true }
        if (backlogDrag.active) { backlogDrag.finish(true); return true }
        if (pages.reportsPage.visible && pages.reportsPage.clearSelection()) return true
        if (pages.horizonsPage.visible && pages.horizonsPage.closeForm()) return true
        if (pages.statisticsPage.visible && pages.statisticsPage.tab === "charts")
            pages.statisticsPage.clearTrendHighlight()
        return false
    }
}
