#pragma once

#include <QDate>
#include <QHash>
#include <QJsonArray>
#include <QObject>
#include <QSet>
#include <QSortFilterProxyModel>
#include <functional>

#include "client/coreclient.h"
#include "models/daytimelinemodel.h"
#include "models/prayermodel.h"
#include "models/routinesmodel.h"
#include "models/statsdailymodel.h"
#include "models/statsitemsmodel.h"
#include "models/statsticksmodel.h"
#include "models/viewstate.h"

// Thin facade between CoreClient and QML. It owns the typed view models and
// singular view states, feeds them from checked DTOs, and exposes intent
// methods. It never hands a JSON blob to QML.
class Backend : public QObject {
    Q_OBJECT
    Q_PROPERTY(QString selectedDay READ selectedDay NOTIFY selectedDayChanged)
    Q_PROPERTY(QString todayDay READ todayDay NOTIFY todayDayChanged)
    Q_PROPERTY(DayTimelineModel *dayTimeline READ dayTimeline CONSTANT)
    Q_PROPERTY(PrayerModel *prayers READ prayers CONSTANT)
    Q_PROPERTY(RoutinesModel *routines READ routines CONSTANT)
    Q_PROPERTY(RoutinesModel *endedRoutines READ endedRoutines CONSTANT)
    Q_PROPERTY(RoutinesModel *pausedRoutines READ pausedRoutines CONSTANT)
    Q_PROPERTY(StatsItemsModel *statsItems READ statsItems CONSTANT)
    Q_PROPERTY(StatsDailyModel *statsDaily READ statsDaily CONSTANT)
    Q_PROPERTY(QSortFilterProxyModel *statsDailyNewest READ statsDailyNewest CONSTANT)
    Q_PROPERTY(int statsDailyNewestCount READ statsDailyNewestCount NOTIFY statsDailyNewestCountChanged)
    Q_PROPERTY(StatsTicksModel *statsTicks READ statsTicks CONSTANT)
    Q_PROPERTY(NowState *nowState READ nowState CONSTANT)
    Q_PROPERTY(StatsTotals *statsTotals READ statsTotals CONSTANT)
    Q_PROPERTY(Config *config READ config CONSTANT)
    Q_PROPERTY(ParseDraftState *parseDraft READ parseDraft CONSTANT)
    Q_PROPERTY(PreviewState *preview READ preview CONSTANT)
    Q_PROPERTY(ItemDraft *editItem READ editItem NOTIFY editItemChanged)
    Q_PROPERTY(QString selectedStatsItem READ selectedStatsItem WRITE setSelectedStatsItem NOTIFY selectedStatsItemChanged)
    Q_PROPERTY(QString error READ error NOTIFY errorChanged)
    Q_PROPERTY(bool busy READ busy NOTIFY busyChanged)
    Q_PROPERTY(bool offlineMode READ offlineMode NOTIFY offlineChanged)
    Q_PROPERTY(int plannedItems READ plannedItems NOTIFY fulfilmentChanged)
    Q_PROPERTY(int doneItems READ doneItems NOTIFY fulfilmentChanged)
    Q_PROPERTY(int plannedMinutes READ plannedMinutes NOTIFY fulfilmentChanged)
    Q_PROPERTY(int actualMinutes READ actualMinutes NOTIFY fulfilmentChanged)
    Q_PROPERTY(int unplannedMinutes READ unplannedMinutes NOTIFY fulfilmentChanged)
    Q_PROPERTY(QVariant fulfilmentRatio READ fulfilmentRatio NOTIFY fulfilmentChanged)
    Q_PROPERTY(QVariantList projects READ projects NOTIFY settingsChanged)
    Q_PROPERTY(QVariantList epics READ epics NOTIFY settingsChanged)
    Q_PROPERTY(QVariantList tags READ tags NOTIFY settingsChanged)
    Q_PROPERTY(QVariantList metrics READ metrics NOTIFY settingsChanged)
    Q_PROPERTY(QVariantMap statsData READ statsData NOTIFY statsDataChanged)
    Q_PROPERTY(QVariantList trackingItems READ trackingItems NOTIFY trackingItemsChanged)
    Q_PROPERTY(QVariantList reportItems READ reportItems NOTIFY reportItemsChanged)
    Q_PROPERTY(QVariantList backlogItems READ backlogItems NOTIFY backlogChanged)
    Q_PROPERTY(bool backlogLoading READ backlogLoading NOTIFY backlogChanged)
    Q_PROPERTY(QVariantMap running READ running NOTIFY runningChanged)
    Q_PROPERTY(QVariantList runningPrompt READ runningPrompt NOTIFY runningChanged)
    Q_PROPERTY(QString runningTitle READ runningTitle NOTIFY runningChanged)
    Q_PROPERTY(QString runningColor READ runningColor NOTIFY runningChanged)
    Q_PROPERTY(QVariantMap trends READ trends NOTIFY trendsChanged)
    Q_PROPERTY(QVariantList noteRows READ noteRows NOTIFY notesReportChanged)
    Q_PROPERTY(bool notesHasMore READ notesHasMore NOTIFY notesReportChanged)
    Q_PROPERTY(bool notesLoading READ notesLoading NOTIFY notesReportChanged)
    Q_PROPERTY(qint64 notesTotal READ notesTotal NOTIFY notesReportChanged)
    Q_PROPERTY(QString notesError READ notesError NOTIFY notesReportChanged)
    Q_PROPERTY(QVariantMap insights READ insights NOTIFY insightsChanged)
    Q_PROPERTY(QVariantMap review READ review NOTIFY reviewChanged)
    Q_PROPERTY(QVariantMap statsTable READ statsTable NOTIFY statsTableChanged)
    Q_PROPERTY(QVariantList sessionsList READ sessionsList NOTIFY sessionsListChanged)
    Q_PROPERTY(bool sessionsHasMore READ sessionsHasMore NOTIFY sessionsListChanged)
    Q_PROPERTY(bool sessionsLoading READ sessionsLoading NOTIFY sessionsLoadingChanged)
    Q_PROPERTY(QVariantMap epicSeries READ epicSeries NOTIFY epicPageChanged)
    Q_PROPERTY(QVariantList epicSessions READ epicSessions NOTIFY epicPageChanged)
    Q_PROPERTY(QVariantList resources READ resources NOTIFY resourcesChanged)
    Q_PROPERTY(bool resourcesLoading READ resourcesLoading NOTIFY resourcesChanged)
    Q_PROPERTY(QVariantList goals READ goals NOTIFY goalsChanged)
    Q_PROPERTY(QVariantList goalHistory READ goalHistory NOTIFY goalHistoryChanged)
    Q_PROPERTY(QString goalHistoryId READ goalHistoryId NOTIFY goalHistoryChanged)
    // The selected day's horizon summary from day.get ({horizons: [{id, name,
    // day, block, starts_in, length_days}], colour, over, streak}; empty when
    // no live horizon exists).
    Q_PROPERTY(QVariantMap dayHorizon READ dayHorizon NOTIFY fulfilmentChanged)
    // status.get's horizon fields: {horizons: [HorizonView], next_checkpoint
    // ({horizon_id, horizon_name, checkpoint, date, days_left, final} or
    // null), checkpoints_due, day_colour, day_over, streak}.
    Q_PROPERTY(QVariantMap statusHorizon READ statusHorizon NOTIFY statusHorizonChanged)
    // horizon.list with ended ones ([HorizonView], position order) and each
    // one's horizon.get with its ended goals too, by id ({horizon,
    // checkpoints, due, goals}); loaded by loadHorizons().
    Q_PROPERTY(QVariantList horizons READ horizons NOTIFY horizonsChanged)
    Q_PROPERTY(QVariantMap horizonDetails READ horizonDetails NOTIFY horizonsChanged)
    // report.horizons (include_ended): the Reports page's cards, each
    // {horizon: HorizonView, colour, over, week: {from, to, red, yellow,
    // green, over, none}, streak}; loaded by loadHorizonCards().
    Q_PROPERTY(QVariantList horizonCards READ horizonCards NOTIFY horizonCardsChanged)
    // report.series of the open horizon report (loadHorizonSeries), with
    // the request under "_request": {horizon_id, range, anchor, from, to,
    // show_by} ("" for a param not sent).
    Q_PROPERTY(QVariantMap horizonSeries READ horizonSeries NOTIFY horizonSeriesChanged)
    // report.series of the report page's selected bar (loadHorizonBucket:
    // its days by day, with its hours and, for one day, its sessions), with
    // "_request" {horizon_id, from, to, interval}; empty when nothing is selected.
    Q_PROPERTY(QVariantMap horizonBucket READ horizonBucket NOTIFY horizonBucketChanged)
    // The Horizons page's 14-day hours chart: report.series by day of the
    // selected horizon (loadHorizonRecent), with "_request" as above.
    Q_PROPERTY(QVariantMap horizonRecent READ horizonRecent NOTIFY horizonRecentChanged)
    // horizon.colours of the calendar's range, by date: {date, colour, over}.
    Q_PROPERTY(QVariantMap dayColours READ dayColours NOTIFY dayColoursChanged)
    // report.day for the day it was asked for (Today's day report); empty until
    // loaded or when the daemon lacks it.
    Q_PROPERTY(QVariantMap dayReport READ dayReport NOTIFY dayReportChanged)
    // checkpoint.pending (everything the checkpoint review shows) and
    // checkpoint.reviews (past reviews, newest first).
    Q_PROPERTY(QVariantMap checkpointPending READ checkpointPending NOTIFY checkpointPendingChanged)
    Q_PROPERTY(QVariantList checkpointReviews READ checkpointReviews NOTIFY checkpointReviewsChanged)
public:
    explicit Backend(QObject *parent = nullptr, const QString &program = {}, int timeoutMs = 10000,
                     const QString &socketPath = {});
    ~Backend() override;

    QString selectedDay() const { return m_selected.toString(Qt::ISODate); }
    QString todayDay() const { return m_today.toString(Qt::ISODate); }
    DayTimelineModel *dayTimeline() { return &m_timeline; }
    PrayerModel *prayers() { return &m_prayers; }
    RoutinesModel *routines() { return &m_routines; }
    RoutinesModel *endedRoutines() { return &m_endedRoutines; }
    RoutinesModel *pausedRoutines() { return &m_pausedRoutines; }
    StatsItemsModel *statsItems() { return &m_statsItems; }
    StatsDailyModel *statsDaily() { return &m_statsDaily; }
    QSortFilterProxyModel *statsDailyNewest() { return &m_statsDailyNewest; }
    int statsDailyNewestCount() const { return m_statsDailyNewest.rowCount(); }
    StatsTicksModel *statsTicks() { return &m_ticks; }
    NowState *nowState() { return &m_now; }
    StatsTotals *statsTotals() { return &m_totals; }
    Config *config() { return &m_configState; }
    ParseDraftState *parseDraft() { return &m_parseDraft; }
    PreviewState *preview() { return &m_preview; }
    ItemDraft *editItem() { return m_editItem; }
    QString selectedStatsItem() const { return m_selectedStatsItem; }
    void setSelectedStatsItem(const QString &id);
    QString error() const { return m_error; }
    bool busy() const { return m_client.busy(); }
    bool offlineMode() const { return m_client.offline(); }
    int plannedItems() const { return m_dayPlan.json.value(QStringLiteral("fulfilment")).toObject().value(QStringLiteral("planned_items")).toInt(); }
    int doneItems() const { return m_dayPlan.json.value(QStringLiteral("fulfilment")).toObject().value(QStringLiteral("done_items")).toInt(); }
    int plannedMinutes() const { return m_dayPlan.json.value(QStringLiteral("fulfilment")).toObject().value(QStringLiteral("planned_minutes")).toInt(); }
    int actualMinutes() const { return m_dayPlan.json.value(QStringLiteral("fulfilment")).toObject().value(QStringLiteral("actual_minutes")).toInt(); }
    int unplannedMinutes() const { return m_dayPlan.json.value(QStringLiteral("fulfilment")).toObject().value(QStringLiteral("unplanned_minutes")).toInt(); }
    // Plan-line minutes over planned minutes, capped at 1; null when nothing
    // was planned (the day.get fulfilment carries the two sums only).
    QVariant fulfilmentRatio() const {
        const QJsonObject fulfilment = m_dayPlan.json.value(QStringLiteral("fulfilment")).toObject();
        const QJsonValue ratio = fulfilment.value(QStringLiteral("fulfilment_ratio"));
        if (ratio.isDouble()) return ratio.toDouble();
        const double planned = fulfilment.value(QStringLiteral("planned_minutes")).toDouble();
        if (planned <= 0) return QVariant();
        return qMin(1.0, fulfilment.value(QStringLiteral("actual_minutes")).toDouble() / planned);
    }
    QVariantList projects() const { return m_projects; }
    QVariantList epics() const { return m_epics; }
    QVariantList tags() const { return m_tags; }
    QVariantMap epicSeries() const { return m_epicSeries; }
    QVariantList epicSessions() const { return m_epicSessions; }
    QVariantList resources() const { return m_resources; }
    bool resourcesLoading() const { return m_resourcesLoading; }
    QVariantList goals() const { return m_goals; }
    QVariantList goalHistory() const { return m_goalHistory; }
    QString goalHistoryId() const { return m_goalHistoryId; }
    QVariantMap dayHorizon() const;
    QVariantMap statusHorizon() const { return m_statusHorizon; }
    QVariantList horizons() const { return m_horizons; }
    QVariantMap horizonDetails() const { return m_horizonDetails; }
    QVariantList horizonCards() const { return m_horizonCards; }
    QVariantMap horizonSeries() const { return m_horizonSeries; }
    QVariantMap horizonBucket() const { return m_horizonBucket; }
    QVariantMap horizonRecent() const { return m_horizonRecent; }
    QVariantMap dayColours() const { return m_dayColours; }
    QVariantMap dayReport() const { return m_dayReport; }
    QVariantMap checkpointPending() const { return m_checkpointPending; }
    QVariantList checkpointReviews() const { return m_checkpointReviews; }
    QVariantList metrics() const { return m_metrics; }
    QVariantList trackingItems() const { return m_trackingItems; }
    QVariantList reportItems() const { return m_reportItems; }
    QVariantList backlogItems() const { return m_backlogItems; }
    bool backlogLoading() const { return m_backlogLoading; }
    QVariantMap statsData() const { return m_stats.json.toVariantMap(); }
    QVariantMap running() const { return m_running; }
    QVariantList runningPrompt() const { return m_runningPrompt; }
    QString runningTitle() const { return m_runningTitle; }
    QString runningColor() const { return m_runningColor; }
    QVariantMap trends() const { return m_trends; }
    QVariantList noteRows() const { return m_noteRows; }
    bool notesHasMore() const { return !m_notesNext.isEmpty(); }
    bool notesLoading() const { return m_notesLoading; }
    qint64 notesTotal() const { return m_notesTotal; }
    QString notesError() const { return m_notesError; }
    QVariantMap insights() const { return m_insights; }
    QVariantMap review() const { return m_review; }
    QVariantMap statsTable() const { return m_statsTable; }
    QVariantList sessionsList() const { return m_sessionsList; }
    bool sessionsHasMore() const { return !m_sessionsNext.isEmpty(); }
    bool sessionsLoading() const { return m_sessionsLoading; }

    Q_INVOKABLE void reload();
    Q_INVOKABLE void loadStats(int days);
    Q_INVOKABLE void loadStatsFiltered(int days, const QString &tagId, const QString &projectId,
                                       const QString &itemId = {});
    Q_INVOKABLE void loadStatsRange(const QString &from, const QString &to, const QString &tagId = {},
                                    const QString &projectId = {}, const QString &itemId = {});
    // Reports (backend_reports.cpp). `filter` is the shared Statistics/Notes
    // filter: days or from/to, tag_id, project_id, item_id, minutes_min,
    // minutes_max, values {metric_id: {min?, max?}}; unknown keys are dropped.
    Q_INVOKABLE void loadNotesReport(const QVariantMap &filter, const QString &query, const QString &kind);
    Q_INVOKABLE void loadMoreNotesReport();
    Q_INVOKABLE void loadSessionForNote(int request, const QString &id, const QVariantMap &context);
    Q_INVOKABLE void loadSessionNoteEntries(int request, const QString &id, const QString &after);
    Q_INVOKABLE void writeSessionNote(const QVariantMap &edit, const QString &operation);
    Q_INVOKABLE void loadInsights(const QVariantMap &filter);
    // Weekly review (backend_review.cpp). Weeks are Monday dates; an empty note removes the reflection.
    Q_INVOKABLE void loadReview(const QString &week);
    Q_INVOKABLE void searchReviewNotes(int request, const QString &week, const QString &query, const QString &after);
    Q_INVOKABLE void saveReview(const QString &week, const QString &note);
    Q_INVOKABLE QString reviewWeekStart(const QString &day, int offsetWeeks = 0) const;
    Q_INVOKABLE void loadStatsQuery(const QVariantMap &filter);
    Q_INVOKABLE void loadTrends(const QVariantMap &filter, const QStringList &measures,
                                const QString &interval, const QString &split);
    Q_INVOKABLE void loadStatsTable(const QVariantMap &filter, const QString &group = {});
    // sessions.list: the filter plus with_note and q. loadMoreSessions pages
    // with the last `next` cursor and the same filter.
    Q_INVOKABLE void loadSessions(const QVariantMap &filter);
    Q_INVOKABLE void loadMoreSessions();
    // Small UI preferences (table columns) kept in QSettings.
    Q_INVOKABLE QVariant uiSetting(const QString &key, const QVariant &fallback = {}) const;
    Q_INVOKABLE void setUiSetting(const QString &key, const QVariant &value);
    Q_INVOKABLE void loadTrackingItems();
    Q_INVOKABLE void loadReportItems();
    Q_INVOKABLE void setRoutinesOpen(bool open);
    Q_INVOKABLE void loadBacklog(const QString &tagId, const QString &projectId);
    Q_INVOKABLE void closeBacklog();
    Q_INVOKABLE void moveBacklogItem(const QString &id, const QString &anchorId, bool before);
    Q_INVOKABLE void scheduleItem(const QString &id, const QString &day, const QString &block);
    Q_INVOKABLE void sendToBacklog(const QString &id);
    Q_INVOKABLE void moveDay(int amount);
    Q_INVOKABLE void selectDay(const QString &day);
    Q_INVOKABLE void jumpToday();
    Q_INVOKABLE void dismissError();
    Q_INVOKABLE void parseQuick(const QString &text);
    Q_INVOKABLE void previewItem(const QVariantMap &item);
    Q_INVOKABLE void addQuick(const QString &text, const QString &block = {});
    Q_INVOKABLE void saveItem(const QVariantMap &item);
    Q_INVOKABLE void setRoutineEndDay(const QString &id, const QString &day, qint64 expectedVersion);
    Q_INVOKABLE void removeItem(const QString &id, qint64 expectedVersion = -1);
    Q_INVOKABLE void moveItem(const QString &id, const QString &block,
                              const QString &afterId = {}, const QString &beforeId = {});
    // Done is an explicit tick: an item with a tick today is unticked (its
    // tick sessions removed), otherwise ticked. Timed sessions never count.
    Q_INVOKABLE bool toggleDone(const QString &id, const QString &state = {});
    Q_INVOKABLE QString newOperationId() const { return CoreClient::makeOpId(); }
    Q_INVOKABLE void tickItem(const QString &id, const QVariantMap &values = {}, const QString &note = {},
                              const QString &operation = {});
    Q_INVOKABLE void untickItem(const QString &id);
    // With an epic and no item the session is logged against the epic (the
    // server takes its project from it).
    Q_INVOKABLE void logSession(const QString &itemId, const QString &projectId, int minutes,
                                const QVariantMap &values = {}, const QString &note = {},
                                const QString &epicId = {}, const QString &day = {}, const QString &operation = {});
    Q_INVOKABLE void startSession(const QString &itemId, const QString &projectId = {});
    Q_INVOKABLE void stopSession(const QString &sessionId, const QVariantMap &values = {},
                                 const QString &note = {}, bool done = false, int minutes = -1, const QString &operation = {});
    Q_INVOKABLE void editSession(const QString &sessionId, int minutes, const QVariantMap &values,
                                 const QString &note, qint64 version = -1, const QString &operation = {});
    Q_INVOKABLE void removeSession(const QString &sessionId);
    Q_INVOKABLE void bumpDistractions(const QString &sessionId, int delta);
    Q_INVOKABLE void addRunningNote(const QString &sessionId, const QString &text);
    Q_INVOKABLE void toggleTimer(const QString &id, bool running);
    Q_INVOKABLE void togglePrayer(const QString &prayer, bool marked);
    Q_INVOKABLE void setSleepTime(const QString &time);
    // How many past days a task move re-stamps (config `settle_days`, 0–60).
    Q_INVOKABLE void setSettleDays(int days);
    Q_INVOKABLE void loadSettings();
    Q_INVOKABLE void saveEntity(const QString &kind, const QVariantMap &fields);
    Q_INVOKABLE void loadProjectPausePreview(int request, const QString &id);
    Q_INVOKABLE void setProjectArchived(const QString &id, bool archived, qint64 expectedVersion);
    Q_INVOKABLE void removeTag(const QString &id);
    // Epics (backend_epics.cpp). Remove only works for an epic without sessions.
    Q_INVOKABLE void removeEpic(const QString &id);
    // The Epic page: minutes per day (stats.series) and the epic's sessions
    // (sessions.list), kept apart from the Statistics results.
    Q_INVOKABLE void loadEpicPage(const QString &epicId);
    // Resources (backend_resources.cpp). `kind` is "item" or "epic". The list
    // follows the open target and refreshes on `changed` notifications.
    Q_INVOKABLE void loadResources(const QString &kind, const QString &id);
    Q_INVOKABLE void closeResources();
    // `fields`: kind (add only), title, body, url, remind_at; an empty optional
    // string clears it on edit. Edit also takes `done`.
    Q_INVOKABLE void attachTaskResource(const QString &id, const QVariantMap &fields, const QString &operation);
    Q_INVOKABLE void addResource(const QVariantMap &fields);
    Q_INVOKABLE void editResource(const QString &id, const QVariantMap &fields);
    Q_INVOKABLE void removeResource(const QString &id);
    // Goals (backend_goals.cpp). `goals` holds the active goals with today's
    // progress (GoalView rows, position order). Every goal lives in one
    // horizon: addGoal takes horizon_id (required), an optional kind
    // (growth/maintenance/process/limit), period
    // (day/week/month), target, optional floor (at_least only) and ceiling,
    // include/exclude scope lists (ScopeTarget or ScopeEntry maps; an
    // omitted exclude lets the server prefill an all-work goal, an empty one
    // is sent as []) or the one-id shorthand project_id/epic_id/item_id,
    // metric_id and direction; editGoal writes the whole tier {floor?,
    // target, ceiling?}, full include/exclude replacements and/or kind ("" or
    // null clears it) from the current period on (same id, version bumped);
    // endGoal stops a goal
    // after its current period; removeGoal deletes one still in its first
    // period. loadGoalHistory("") closes the history.
    Q_INVOKABLE void loadGoals();
    Q_INVOKABLE void loadGoalHistory(const QString &id);
    Q_INVOKABLE void addGoal(const QVariantMap &fields);
    Q_INVOKABLE void editGoal(const QString &id, const QVariantMap &fields);
    Q_INVOKABLE void endGoal(const QString &id);
    Q_INVOKABLE void removeGoal(const QString &id);
    // Horizons (backend_horizon.cpp). Horizon fields: name, start_day,
    // length_days (empty or open=true: open-ended), checkpoint_every,
    // block_days (empty: the server's 100), outcome (empty clears it on
    // edit), position. editHorizon sends only what differs from the loaded
    // horizon; moveHorizon renumbers positions. Every write reports
    // horizonWriteFinished.
    Q_INVOKABLE void loadHorizons();
    Q_INVOKABLE QVariantMap horizonById(const QString &id) const;
    Q_INVOKABLE void loadDayColours(const QString &from, const QString &to);
    Q_INVOKABLE void addHorizon(const QVariantMap &fields);
    Q_INVOKABLE void editHorizon(const QString &id, const QVariantMap &fields);
    Q_INVOKABLE void moveHorizon(const QString &id, int delta);
    Q_INVOKABLE void endHorizon(const QString &id, const QString &endedOn = {});
    Q_INVOKABLE void removeHorizon(const QString &id);
    // A horizon's stored projects (schema v12): add appends one; remove
    // takes it off and out of its goals' Counts. previewHorizonProjectRemoval
    // asks horizon.project_remove {preview} and answers with
    // horizonProjectPreview (ProjectRemoval, or {} with `error`).
    Q_INVOKABLE void addHorizonProject(const QString &horizonId, const QString &projectId);
    Q_INVOKABLE void previewHorizonProjectRemoval(const QString &horizonId, const QString &projectId);
    Q_INVOKABLE void removeHorizonProject(const QString &horizonId, const QString &projectId);
    Q_INVOKABLE void loadHorizonRecent(const QString &horizonId, int days = 14);
    // Horizon reports and the checkpoint review (backend_horizon_reports.cpp).
    // loadDayReport reads report.day for a day (YYYY-MM-DD, or "" for today);
    // a malformed day sends nothing.
    // loadHorizonCards reads report.horizons with the ended ones;
    // loadHorizonSeries reads report.series for one horizon's range kind
    // ("day", "week", "month", "block", "all", "custom"), with an anchor day
    // (not for all / custom), a custom from and to (both or neither) and a
    // show_by ("hour", "day", "week", "month"); "" leaves a param out and the
    // server resolves the rest (anything malformed sends nothing).
    // saveCheckpointReview sends one
    // checkpoint.review for a horizon's due checkpoint: {horizon_id,
    // checkpoint, decisions: [{goal_id, decision, note?, floor?, target?,
    // ceiling?}] (tiers with adjust only),
    // horizon_decision?, renew_length_days? / renew_open?, note?,
    // focus_project_id?}. editCheckpointReview takes note, focus_project_id,
    // horizon_decision, renew_length_days, decisions (each "" clears).
    Q_INVOKABLE void loadDayReport(const QString &day = {});
    Q_INVOKABLE void loadHorizonCards();
    Q_INVOKABLE void loadHorizonSeries(const QString &horizonId, const QString &range, const QString &anchor = {},
                                       const QString &from = {}, const QString &to = {},
                                       const QString &showBy = {});
    Q_INVOKABLE void loadHorizonBucket(const QString &horizonId, const QString &from, const QString &to);
    Q_INVOKABLE void clearHorizonBucket();
    Q_INVOKABLE void loadCheckpointPending();
    Q_INVOKABLE void saveCheckpointReview(const QVariantMap &review);
    Q_INVOKABLE void editCheckpointReview(const QString &id, const QVariantMap &fields);
    Q_INVOKABLE void removeCheckpointReview(const QString &id);
    Q_INVOKABLE bool loadHistoricalTaskForEdit(const QString &id, int request);
    Q_INVOKABLE ItemDraft *itemFromCurrentView(const QVariantMap &row);
    Q_INVOKABLE ItemDraft *itemForId(const QString &id);
    Q_INVOKABLE ItemDraft *itemFromParse(const QString &fallbackTitle = {});
    Q_INVOKABLE QString hijriHeader(const QString &isoDate) const;
    Q_INVOKABLE QString gregorianHeader(const QString &isoDate) const;

signals:
    void selectedDayChanged();
    void todayDayChanged();
    void selectedStatsItemChanged();
    void statsDailyNewestCountChanged();
    void editItemChanged();
    void historicalTaskForEdit(int request, const QVariantMap &row);
    void errorChanged();
    void busyChanged();
    void offlineChanged();
    void requestFinished(QStringList arguments, bool success);
    void fulfilmentChanged();
    void settingsChanged();
    void tagsLoaded();
    void statsDataChanged();
    void trackingItemsChanged();
    void reportItemsChanged();
    void backlogChanged();
    void scheduleFinished(const QString &id, bool ok, const QString &message);
    // A project/tag/metric write finished. `id` is the saved row's id (empty
    // for a removal); on failure `error` carries the server message.
    void entitySaved(const QString &kind, const QString &id);
    void projectPausePreviewLoaded(int request, const QVariantMap &counts, const QString &error);
    void projectArchiveFinished(const QString &id, bool archived, bool ok, const QString &error);
    void entitySaveFailed(const QString &kind, const QString &error);
    // A session write (tick, log, stop, edit, remove) finished.
    void sessionWriteFinished(bool ok, const QString &message, const QString &operation);
    void reportsInvalidated();
    void runningNoteFinished(const QString &sessionId, bool ok);
    void runningChanged();
    void trendsChanged();
    void notesReportChanged();
    void sessionForNoteLoaded(int request, const QVariantMap &session, const QString &error);
    void sessionNoteEntriesLoaded(int request, const QVariantMap &page, const QString &error);
    void sessionNoteWriteFinished(const QString &operation, bool ok, bool uncertain,
                                  const QVariantMap &session, const QString &error);
    void insightsChanged();
    void reviewChanged();
    void reviewSaveFinished(bool ok, const QString &message, const QString &week, const QString &submitted);
    void reviewsInvalidated();
    void reviewNotesLoaded(int request, const QVariantMap &page, const QString &error, bool methodUnavailable);
    void statsTableChanged();
    void sessionsListChanged();
    void sessionsLoadingChanged();
    void epicPageChanged();
    void resourcesChanged();
    void goalsChanged();
    void goalHistoryChanged();
    // A goal add/edit/end/remove finished; `message` is the server error on failure.
    void goalWriteFinished(bool ok, const QString &message);
    void statusHorizonChanged();
    void horizonsChanged();
    void dayColoursChanged();
    void dayReportChanged();
    void horizonCardsChanged();
    void horizonSeriesChanged();
    void horizonBucketChanged();
    void horizonRecentChanged();
    void horizonProjectPreview(const QString &horizonId, const QString &projectId, const QVariantMap &preview, const QString &error);
    void checkpointPendingChanged();
    void checkpointReviewsChanged();
    // kind: review, edit or remove.
    void checkpointReviewFinished(const QString &kind, bool ok, const QString &message);
    // kind: horizon, move, end, remove or project; `message` is the error on failure.
    void horizonWriteFinished(const QString &kind, bool ok, const QString &message);
    // A resource add/edit/remove finished; `message` is the server error on failure.
    void routineEditFinished(const QString &id, bool ok, const QString &error);
    void taskCreateFinished(const QString &operation, const QString &id, const QString &error, bool rejected);
    void attachmentFinished(const QString &operation, const QString &error, bool rejected);
    void resourceWriteFinished(bool ok, const QString &message);

private:
    struct PendingCreate {
        QString opId;
        QString localId;
        QString title;
        QString block;
        QString repeat = QStringLiteral("none");
        QString projectId;
        int plannedMinutes = 0;
        QStringList weekdays;
    };

    void fail(const QString &message);
    void clearError();
    CoreClient::Callback readResponse(std::function<void(const CoreClient::Result &)> success,
                                      bool reloadAfter = false);
    CoreClient::Callback routineEditResponse(const QString &id);
    CoreClient::Callback mutationResponse(const QString &pendingId = {}, const QString &pendingOpId = {});
    CoreClient::Callback entityResponse(const QString &kind);
    CoreClient::Callback settingsListResponse(QVariantList &target);
    void loadProjectCatalogues();
    CoreClient::Callback goalResponse();
    CoreClient::Callback horizonResponse(const QString &kind);
    QString horizonParams(const QVariantMap &fields, const QVariantMap &current, QJsonObject &params) const;
    QVariantMap goalById(const QString &id) const;
    void loadHorizonDetail(const QString &id, quint64 generation);
    CoreClient::Callback checkpointResponse(const QString &kind);
    void applyStatusHorizon(const QJsonObject &status);
    void refreshHorizonViews(const QStringList &scopes);
    void refreshHorizonReports(const QStringList &scopes);
    qint64 goalVersion(const QString &id) const;
    CoreClient::Callback sessionResponse(const QString &pendingItemId, bool announce = true);
    CoreClient::Callback statsResponse();
    void applyRunningWrite(const CoreClient::Result &result);
    void applyStatus(const QJsonObject &status);
    QJsonObject filterParams(const QVariantMap &filter, bool allowAnyDays);
    void requestSessions(const QJsonObject &params, bool append);
    void refreshRunning();
    QJsonArray sessionsOf(const QString &itemId) const;
    QDate writeDate() const;
    void applyDayPlan(const Dto::DayPlan &plan);
    void applyStats(const Dto::Stats &stats);
    void loadRoutineHistory(const QDate &through, const QString &before = {});
    void applyConfig(const Dto::Config &config);
    void applyMutation(const Dto::MutationResult &mutation);
    void rebuildTimeline();
    void rebuildPrayers();
    void setItemPending(const QString &id, bool pending);
    void setPrayerPending(const QString &prayer, bool pending);
    void insertPending(const PendingCreate &pending);
    void removePendingCreate(const QString &opId);
    void optimisticMove(const QString &id, const QString &block, const QString &afterId,
                        const QString &beforeId);
    qint64 versionFor(const QString &id) const;
    void reloadFromNotification(qint64 revision, const QStringList &scopes);
    void reloadChangedScopes(const QStringList &scopes);
    bool dayContains(const QString &id) const;
    void refreshBacklog();
    void refreshResources();
    void applyResourceWrite(const CoreClient::Result &result);
    qint64 resourceVersion(const QString &id) const;
    QVariantMap backlogItem(const QString &id) const;
    qint64 backlogVersionFor(const QString &id) const;

    CoreClient m_client;
    QDate m_today = QDate::currentDate();
    QDate m_selected;
    quint64 m_dayRequest = 0;
    Dto::DayPlan m_dayPlan;
    Dto::Stats m_stats;
    bool m_routinesOpen = false;
    quint64 m_routineRequest = 0;
    RoutinesModel::History m_pendingRoutineHistory;
    Dto::Config m_config;
    Dto::ParseDraft m_parse;
    qint64 m_dayPlanFetchedAt = 0;
    QString m_error;
    QString m_selectedStatsItem;
    bool m_refreshPending = false;
    qint64 m_lastNotificationRevision = -1;
    QHash<QString, qint64> m_versions;
    QSet<QString> m_pendingItems;
    QSet<QString> m_pendingPrayers;
    QHash<QString, PendingCreate> m_pendingCreates;
    ItemDraft *m_editItem = nullptr;

    DayTimelineModel m_timeline;
    PrayerModel m_prayers;
    RoutinesModel m_routines, m_endedRoutines, m_pausedRoutines;
    StatsItemsModel m_statsItems;
    StatsDailyModel m_statsDaily;
    QSortFilterProxyModel m_statsDailyNewest;
    StatsTicksModel m_ticks;
    NowState m_now;
    StatsTotals m_totals;
    Config m_configState;
    ParseDraftState m_parseDraft;
    PreviewState m_preview;
    QVariantList m_projects, m_epics, m_tags, m_metrics;
    QVariantMap m_epicSeries;
    QVariantList m_resources;
    QString m_resourceKind, m_resourceTarget;
    quint64 m_resourcesRequest = 0;
    bool m_resourcesOpen = false;
    bool m_resourcesLoading = false;
    QVariantList m_epicSessions;
    QVariantList m_goals, m_goalHistory;
    QVariantMap m_statusHorizon, m_horizonDetails, m_dayColours;
    QVariantList m_horizons;
    QString m_coloursFrom, m_coloursTo;
    QVariantList m_horizonCards;
    QVariantMap m_horizonSeries, m_horizonBucket, m_horizonRecent;
    QString m_recentHorizon;
    int m_recentDays = 14;
    quint64 m_recentRequest = 0, m_projectPreviewRequest = 0;
    QJsonObject m_seriesParams, m_bucketParams;
    quint64 m_cardsRequest = 0, m_seriesRequest = 0, m_bucketRequest = 0;
    bool m_cardsLoaded = false;
    quint64 m_horizonRequest = 0, m_coloursRequest = 0;
    bool m_horizonLoaded = false;
    QVariantMap m_dayReport, m_checkpointPending;
    QVariantList m_checkpointReviews;
    QString m_dayReportDay;
    quint64 m_dayReportRequest = 0;
    quint64 m_checkpointRequest = 0, m_checkpointReviewsRequest = 0;
    bool m_dayReportLoaded = false, m_checkpointLoaded = false;
    QString m_goalHistoryId;
    quint64 m_goalsRequest = 0;
    quint64 m_goalHistoryRequest = 0;
    quint64 m_epicRequest = 0;
    QVariantList m_trackingItems, m_endedItems, m_reportItems;
    quint64 m_itemsRequest = 0, m_reportItemsRequest = 0;
    QVariantList m_backlogItems;
    QJsonObject m_backlogParams;
    quint64 m_backlogRequest = 0;
    bool m_backlogOpen = false;
    bool m_backlogLoading = false;
    quint64 m_statsRequest = 0;
    QVariantMap m_running, m_lastRunning;
    QVariantList m_runningPrompt, m_lastRunningPrompt;
    QString m_runningTitle, m_runningColor;
    QVariantMap m_trends;
    quint64 m_trendsRequest = 0;
    void requestNotesReport(const QString &before);
    void findSessionForNote(int request, const QString &id, QJsonObject params);
    QVariantList m_noteRows;
    QJsonObject m_notesParams;
    QString m_notesNext, m_notesError;
    quint64 m_notesRequest = 0;
    int m_sessionForNoteRequest = 0;
    qint64 m_notesTotal = 0;
    bool m_notesLoading = false;
    QVariantMap m_insights;
    QJsonObject m_insightsParams;
    quint64 m_insightsRequest = 0;
    QVariantMap m_review;
    QString m_reviewWeek;
    QHash<QString, QHash<QString, QString>> m_reviewSaveOperations;
    quint64 m_reviewRequest = 0;
    QVariantMap m_statsTable;
    quint64 m_statsTableRequest = 0;
    QVariantList m_sessionsList;
    QJsonObject m_sessionsParams;
    QString m_sessionsNext;
    quint64 m_sessionsRequest = 0;
    bool m_sessionsLoading = false;
};

// A tier bound as the user typed it: nothing for empty, a number when the text
// is one ("," read as "."), else the text itself so the server rejects it.
// The server judges the tier (floor <= target <= ceiling); this only parses.
QJsonValue typedBound(const QVariant &value);
