import QtQuick

// The widget's daemon client with its signals wired to the host widget.
SalahClient {
  required property var host

  onStatusLoaded: function(status) { host.acceptReport(status) }
  onStatusFailed: function(message) { host.reportFailure(message) }
  onMutationSucceeded: function(opId, kind, result) { host.handleMutationSuccess(opId, kind, result) }
  onMutationFailed: function(opId, kind, message, data) { host.handleMutationFailure(opId, kind, message, data) }
  onProjectsLoaded: function(rows) { host.projects = rows || [] }
  onTagsLoaded: function(rows) { host.tags = rows || [] }
  onEpicsLoaded: function(rows) { host.epics = rows || [] }
  onMetricsLoaded: function(rows) { host.metricCatalogue = rows || [] }
  onReviewLoaded: function(requestId, review) {
    if (host.reviewWeek && requestId === host.reviewRequestId) host.weeklyReview = review
  }
  onEntitiesChanged: function(scopes) {
    if (scopes.indexOf("projects") >= 0 || scopes.indexOf("tags") >= 0
        || scopes.indexOf("metrics") >= 0) loadProjects()
    if (scopes.indexOf("metrics") >= 0) loadMetrics()
    if (scopes.indexOf("tags") >= 0) loadTags()
    if (scopes.indexOf("epics") >= 0 || scopes.indexOf("projects") >= 0) loadEpics()
    if (scopes.indexOf("reviews") >= 0) {
      host.weeklyReview = null
      host.refreshWeeklyReview()
    }
  }
  onTransportChanged: function(active) {
    host.weeklyReview = null
    host.refreshWeeklyReview()
    if (!active) host.refresh()
    else {
      loadProjects()
      loadTags()
      loadEpics()
      loadMetrics()
    }
  }
}
