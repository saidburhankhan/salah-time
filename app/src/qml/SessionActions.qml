import QtQuick

// Opens the session prompt for a reported session or the running timer.
QtObject {
    id: actions
    property var win

    function editReportSession(session) {
        var project = session.project || null
        var item = session.item || null
        win.openSessionPrompt({
            mode: "edit",
            tick: session.minutes === null || session.minutes === undefined,
            version: session.version,
            sessionId: String(session.id),
            itemId: String(session.item_id || ""),
            projectId: String(session.project_id || ""),
            title: item ? String(item.title || "") : (project ? String(project.name || "") : qsTr("Session")),
            color: project ? String(project.color || "") : "",
            minutes: session.minutes || 0,
            values: session.values || {},
            notes: session.notes || [],
            notesMore: !!session.notes_more,
            note: String(session.note || "")
        })
    }
    function pauseRunning() {
        var running = backend.running
        if (!running || !running.id)
            return
        var started = Date.parse(String(running.started_at || ""))
        var elapsed = isNaN(started) ? 0 : Math.round((Date.now() - started) / 60000)
        // The server stops a timer at its day's Sleep and accepts at most
        // max_minutes; never offer more than that.
        var cap = Number(running.max_minutes)
        var hasCap = running.max_minutes !== undefined && running.max_minutes !== null && !isNaN(cap)
        if (hasCap)
            elapsed = Math.min(elapsed, cap)
        win.openSessionPrompt({
            mode: "pause",
            sessionId: String(running.id),
            itemId: String(running.item_id || ""),
            title: backend.runningTitle,
            color: backend.runningColor,
            projectId: String(running.project_id || ""),
            version: running.version,
            notes: running.notes || [],
            note: running.note || "",
            minutes: Math.max(1, Math.min(1440, elapsed)),
            maxMinutes: hasCap ? Math.max(1, cap) : 0,
            stale: running.stale === true,
            metrics: backend.runningPrompt,
            values: running.values || {}
        })
    }
}
