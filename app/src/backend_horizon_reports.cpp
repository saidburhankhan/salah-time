// Horizon reports and the checkpoint review: report.day (Today's day report,
// kept with the day it was asked for), report.horizons (the Reports page's
// cards), report.series (one horizon's report page and its selected bar,
// each kept with its request),
// and checkpoint.pending / reviews / review / edit / remove. A `changed`
// notification reloads each with the same parameters.
#include "backend.h"

#include <QJsonArray>
#include <QJsonObject>

#include <cmath>
#include <optional>

namespace {
const QStringList kReportKinds{QStringLiteral("day")};
const QStringList kDecisions{QStringLiteral("keep"), QStringLiteral("adjust"), QStringLiteral("end"),
                             QStringLiteral("replace")};
const QStringList kHorizonDecisions{QStringLiteral("renew"), QStringLiteral("end")};

// An optional decision tier bound: absent, null or "" is none.
std::optional<double> tierBound(const QVariantMap &row, const char *key, bool *bad) {
    const QVariant value = row.value(QLatin1String(key));
    if (!value.isValid() || value.isNull() || value.toString().trimmed().isEmpty()) return std::nullopt;
    bool ok = false;
    const double number = value.toString().trimmed().replace(QLatin1Char(','), QLatin1Char('.')).toDouble(&ok);
    if (!ok || !std::isfinite(number)) {
        *bad = true;
        return std::nullopt;
    }
    return number;
}

// [{goal_id, decision, note?, floor?, target?, ceiling?}] from the page's
// rows, or an error. Tiers go with `adjust` only, and then need a target
// (floor <= target <= ceiling); an adjust without them only records.
QString decisionRows(const QVariantList &decisions, QJsonArray &rows) {
    QSet<QString> seen;
    for (const QVariant &entry : decisions) {
        const QVariantMap row = entry.toMap();
        const QString id = row.value(QStringLiteral("goal_id")).toString();
        const QString decision = row.value(QStringLiteral("decision")).toString();
        if (id.isEmpty() || seen.contains(id) || !kDecisions.contains(decision))
            return QObject::tr("Choose keep, adjust, end or replace for each goal.");
        seen.insert(id);
        QJsonObject out{{QStringLiteral("goal_id"), id}, {QStringLiteral("decision"), decision}};
        const QString text = row.value(QStringLiteral("note")).toString().trimmed();
        if (text.size() > 500) return QObject::tr("Keep each goal note under 500 characters.");
        if (!text.isEmpty()) out.insert(QStringLiteral("note"), text);
        if (decision == QLatin1String("adjust")) {
            bool bad = false;
            const auto floor = tierBound(row, "floor", &bad);
            const auto target = tierBound(row, "target", &bad);
            const auto ceiling = tierBound(row, "ceiling", &bad);
            if (bad) return QObject::tr("Enter the new floor, target and ceiling as numbers.");
            if ((floor || ceiling) && !target) return QObject::tr("An adjusted tier needs a target.");
            if (target) {
                if (!(*target > 0)) return QObject::tr("The target must be greater than zero.");
                if (floor && (*floor < 0 || *floor > *target))
                    return QObject::tr("The floor must be between zero and the target.");
                if (ceiling && *ceiling < *target) return QObject::tr("The ceiling must be at least the target.");
                out.insert(QStringLiteral("target"), *target);
                if (floor) out.insert(QStringLiteral("floor"), *floor);
                if (ceiling) out.insert(QStringLiteral("ceiling"), *ceiling);
            }
        }
        rows.append(out);
    }
    return {};
}

// The params of report.day for `day` ("" for today), or nothing when the
// day is malformed.
std::optional<QJsonObject> reportParams(const QString &kind, const QString &period) {
    const QString value = period.trimmed();
    if (value.isEmpty()) return QJsonObject{};
    const QDate date = QDate::fromString(value, Qt::ISODate);
    if (!date.isValid()) return std::nullopt;
    return QJsonObject{{kind, date.toString(Qt::ISODate)}};
}
} // namespace

void Backend::loadHorizonReports() {
    for (const QString &kind : kReportKinds) loadHorizonReport(kind, m_reportPeriods.value(kind));
}

void Backend::loadHorizonReport(const QString &kind, const QString &period) {
    if (!kReportKinds.contains(kind)) return;
    auto params = reportParams(kind, period);
    if (!params) return;
    m_reportsLoaded = true;
    m_reportPeriods.insert(kind, period.trimmed());
    const quint64 request = ++m_reportRequests[kind];
    m_client.rpcRead(QStringLiteral("report.") + kind, *params, [this, kind, request](const CoreClient::Result &result) {
        if (request != m_reportRequests.value(kind)) return;
        if (const auto *data = std::get_if<Dto::Json>(&result.value); result.ok && data) {
            m_horizonReports.insert(kind, data->json.toVariantMap());
        } else {
            // An older daemon or the CLI fallback: the report stays hidden.
            m_horizonReports.remove(kind);
            if (!result.ok && result.error.rpcCode != -32601 && !m_client.offline()) fail(result.error.message);
        }
        emit horizonReportsChanged();
    });
}

void Backend::loadHorizonCards() {
    m_cardsLoaded = true;
    const quint64 request = ++m_cardsRequest;
    m_client.rpcRead(QStringLiteral("report.horizons"), {{QStringLiteral("include_ended"), true}},
                     [this, request](const CoreClient::Result &result) {
        if (request != m_cardsRequest) return;
        const auto *data = std::get_if<Dto::Json>(&result.value);
        m_horizonCards = result.ok && data ? data->value.toArray().toVariantList() : QVariantList();
        if (!result.ok && result.error.rpcCode != -32601 && !m_client.offline()) fail(result.error.message);
        emit horizonCardsChanged();
    });
}

void Backend::loadHorizonSeries(const QString &horizonId, const QString &range, const QString &anchor,
                                const QString &from, const QString &to, const QString &showBy) {
    static const QStringList ranges{QStringLiteral("day"),   QStringLiteral("week"), QStringLiteral("month"),
                                    QStringLiteral("block"), QStringLiteral("all"),  QStringLiteral("custom")};
    static const QStringList showBys{QStringLiteral("hour"), QStringLiteral("day"), QStringLiteral("week"),
                                     QStringLiteral("month")};
    const auto day = [](const QString &text) { return QDate::fromString(text.trimmed(), Qt::ISODate); };
    const bool custom = range == QLatin1String("custom");
    const bool anchored = !custom && range != QLatin1String("all");
    // The server resolves and clips the range; this only refuses what it
    // would reject as malformed.
    if (horizonId.isEmpty() || !ranges.contains(range) || (!showBy.isEmpty() && !showBys.contains(showBy))
        || (!anchor.isEmpty() && (!anchored || !day(anchor).isValid()))
        || ((!from.isEmpty() || !to.isEmpty()) && (!custom || !day(from).isValid() || !day(to).isValid())))
        return;
    QJsonObject params{{QStringLiteral("horizon_id"), horizonId}, {QStringLiteral("range"), range}};
    if (!anchor.isEmpty()) params.insert(QStringLiteral("anchor"), day(anchor).toString(Qt::ISODate));
    if (!from.isEmpty()) params.insert(QStringLiteral("from"), day(from).toString(Qt::ISODate));
    if (!to.isEmpty()) params.insert(QStringLiteral("to"), day(to).toString(Qt::ISODate));
    if (!showBy.isEmpty()) params.insert(QStringLiteral("show_by"), showBy);
    m_seriesParams = QJsonObject{{QStringLiteral("horizon_id"), horizonId}, {QStringLiteral("range"), range},
                                 {QStringLiteral("anchor"), anchor}, {QStringLiteral("from"), from},
                                 {QStringLiteral("to"), to}, {QStringLiteral("show_by"), showBy}};
    const QVariantMap asked = m_seriesParams.toVariantMap();
    const quint64 request = ++m_seriesRequest;
    m_client.rpcRead(QStringLiteral("report.series"), params, [this, request, asked](const CoreClient::Result &result) {
        if (request != m_seriesRequest) return;
        if (const auto *data = std::get_if<Dto::Json>(&result.value); result.ok && data) {
            m_horizonSeries = data->json.toVariantMap();
            m_horizonSeries.insert(QStringLiteral("_request"), asked);
        } else {
            m_horizonSeries.clear();
            if (!result.ok && result.error.rpcCode != -32601 && !m_client.offline()) fail(result.error.message);
        }
        emit horizonSeriesChanged();
    });
}

// The selected bar's own read: its days by day (hours, sessions of a day).
void Backend::loadHorizonBucket(const QString &horizonId, const QString &from, const QString &to) {
    const QDate first = QDate::fromString(from.trimmed(), Qt::ISODate);
    const QDate last = QDate::fromString(to.trimmed(), Qt::ISODate);
    if (horizonId.isEmpty() || !first.isValid() || !last.isValid() || last < first || first.daysTo(last) >= 36600)
        return;
    m_bucketParams = QJsonObject{{QStringLiteral("horizon_id"), horizonId},
                                 {QStringLiteral("from"), first.toString(Qt::ISODate)},
                                 {QStringLiteral("to"), last.toString(Qt::ISODate)},
                                 {QStringLiteral("interval"), QStringLiteral("day")}};
    const QJsonObject params = m_bucketParams;
    const quint64 request = ++m_bucketRequest;
    m_client.rpcRead(QStringLiteral("report.series"), params, [this, request, params](const CoreClient::Result &result) {
        if (request != m_bucketRequest) return;
        if (const auto *data = std::get_if<Dto::Json>(&result.value); result.ok && data) {
            m_horizonBucket = data->json.toVariantMap();
            m_horizonBucket.insert(QStringLiteral("_request"), params.toVariantMap());
        } else {
            m_horizonBucket.clear();
            if (!result.ok && result.error.rpcCode != -32601 && !m_client.offline()) fail(result.error.message);
        }
        emit horizonBucketChanged();
    });
}

void Backend::clearHorizonBucket() {
    ++m_bucketRequest;
    m_bucketParams = {};
    if (m_horizonBucket.isEmpty()) return;
    m_horizonBucket.clear();
    emit horizonBucketChanged();
}

void Backend::loadCheckpointPending() {
    m_checkpointLoaded = true;
    const quint64 request = ++m_checkpointRequest;
    m_client.rpcRead(QStringLiteral("checkpoint.pending"), {}, [this, request](const CoreClient::Result &result) {
        if (request != m_checkpointRequest) return;
        if (const auto *data = std::get_if<Dto::Json>(&result.value); result.ok && data) {
            m_checkpointPending = data->json.toVariantMap();
        } else {
            m_checkpointPending.clear();
            if (!result.ok && result.error.rpcCode != -32601 && !m_client.offline()) fail(result.error.message);
        }
        emit checkpointPendingChanged();
    });
    const quint64 reviews = ++m_checkpointReviewsRequest;
    m_client.rpcRead(QStringLiteral("checkpoint.reviews"), {}, [this, reviews](const CoreClient::Result &result) {
        if (reviews != m_checkpointReviewsRequest) return;
        const auto *data = std::get_if<Dto::Json>(&result.value);
        m_checkpointReviews = result.ok && data ? data->value.toArray().toVariantList() : QVariantList();
        emit checkpointReviewsChanged();
    });
}

void Backend::refreshHorizonReports(const QStringList &scopes) {
    static const QStringList wanted{
        QStringLiteral("horizon"), QStringLiteral("sessions"), QStringLiteral("goals"), QStringLiteral("items"),
        QStringLiteral("projects"), QStringLiteral("epics"), QStringLiteral("checkpoint_reviews"),
        QStringLiteral("metrics"), QStringLiteral("config")};
    bool touched = scopes.isEmpty();
    for (const QString &scope : wanted)
        if (scopes.contains(scope)) touched = true;
    if (!touched) return;
    if (m_reportsLoaded) loadHorizonReports();
    if (m_cardsLoaded) loadHorizonCards();
    if (!m_seriesParams.isEmpty())
        loadHorizonSeries(m_seriesParams.value(QStringLiteral("horizon_id")).toString(),
                          m_seriesParams.value(QStringLiteral("range")).toString(),
                          m_seriesParams.value(QStringLiteral("anchor")).toString(),
                          m_seriesParams.value(QStringLiteral("from")).toString(),
                          m_seriesParams.value(QStringLiteral("to")).toString(),
                          m_seriesParams.value(QStringLiteral("show_by")).toString());
    if (!m_bucketParams.isEmpty())
        loadHorizonBucket(m_bucketParams.value(QStringLiteral("horizon_id")).toString(),
                          m_bucketParams.value(QStringLiteral("from")).toString(),
                          m_bucketParams.value(QStringLiteral("to")).toString());
    if (m_checkpointLoaded) loadCheckpointPending();
}

CoreClient::Callback Backend::checkpointResponse(const QString &kind) {
    return [this, kind](const CoreClient::Result &result) {
        if (!result.ok) {
            fail(result.error.message);
            emit checkpointReviewFinished(kind, false, result.error.message);
            loadCheckpointPending();
            return;
        }
        clearError();
        emit checkpointReviewFinished(kind, true, QString());
        m_refreshPending = true;
        loadCheckpointPending();
        refreshHorizonViews({QStringLiteral("checkpoint_reviews"), QStringLiteral("horizon")});
        if (m_reportsLoaded) loadHorizonReports();
        if (m_cardsLoaded) loadHorizonCards();
    };
}

// One checkpoint.review for a horizon's due checkpoint; unlisted goals are
// kept by the server.
void Backend::saveCheckpointReview(const QVariantMap &review) {
    auto refuse = [this](const QString &message) { emit checkpointReviewFinished(QStringLiteral("review"), false, message); };
    const QString horizonId = review.value(QStringLiteral("horizon_id")).toString();
    bool ok = false;
    const int checkpoint = review.value(QStringLiteral("checkpoint")).toInt(&ok);
    if (horizonId.isEmpty() || !ok || checkpoint < 1) return refuse(tr("No checkpoint is due for this horizon."));
    QJsonArray rows;
    if (const QString invalid = decisionRows(review.value(QStringLiteral("decisions")).toList(), rows); !invalid.isEmpty())
        return refuse(invalid);
    QJsonObject params{{QStringLiteral("horizon_id"), horizonId}, {QStringLiteral("checkpoint"), checkpoint},
                       {QStringLiteral("decisions"), rows}};
    const QString decision = review.value(QStringLiteral("horizon_decision")).toString();
    if (review.value(QStringLiteral("final")).toBool() && decision.isEmpty())
        return refuse(tr("Choose whether to renew or end the horizon."));
    if (!decision.isEmpty()) {
        if (!kHorizonDecisions.contains(decision)) return refuse(tr("Choose whether to renew or end the horizon."));
        params.insert(QStringLiteral("horizon_decision"), decision);
        if (decision == QLatin1String("renew")) {
            const QString length = review.value(QStringLiteral("renew_length_days")).toString().trimmed();
            if (review.value(QStringLiteral("renew_open")).toBool()) {
                params.insert(QStringLiteral("renew_open"), true);
            } else if (!length.isEmpty()) {
                const int days = length.toInt(&ok);
                if (!ok || days < 1 || days > 36500) return refuse(tr("The new length is 1 to 36500 days, or open-ended."));
                params.insert(QStringLiteral("renew_length_days"), days);
            }
        }
    }
    const QString text = review.value(QStringLiteral("note")).toString().trimmed();
    if (text.size() > 5000) return refuse(tr("Keep the review note under 5000 characters."));
    if (!text.isEmpty()) params.insert(QStringLiteral("note"), text);
    const QString focus = review.value(QStringLiteral("focus_project_id")).toString();
    if (!focus.isEmpty()) params.insert(QStringLiteral("focus_project_id"), focus);
    m_client.mutateEntity(QStringLiteral("checkpoint.review"), params, checkpointResponse(QStringLiteral("review")));
}

// Fields present are sent; "" clears note, focus and the horizon decision,
// and an empty renew length makes the successor open-ended.
void Backend::editCheckpointReview(const QString &id, const QVariantMap &fields) {
    auto refuse = [this](const QString &message) { emit checkpointReviewFinished(QStringLiteral("edit"), false, message); };
    QVariantMap current;
    for (const QVariant &entry : std::as_const(m_checkpointReviews))
        if (entry.toMap().value(QStringLiteral("id")).toString() == id) current = entry.toMap();
    if (current.isEmpty()) return refuse(tr("That review is no longer there."));
    QJsonObject params{{QStringLiteral("id"), id},
                       {QStringLiteral("expected_version"), current.value(QStringLiteral("version")).toLongLong()}};
    if (fields.contains(QStringLiteral("note"))) {
        const QString text = fields.value(QStringLiteral("note")).toString().trimmed();
        if (text.size() > 5000) return refuse(tr("Keep the review note under 5000 characters."));
        params.insert(QStringLiteral("note"), text.isEmpty() ? QJsonValue(QJsonValue::Null) : QJsonValue(text));
    }
    if (fields.contains(QStringLiteral("focus_project_id"))) {
        const QString focus = fields.value(QStringLiteral("focus_project_id")).toString();
        params.insert(QStringLiteral("focus_project_id"), focus.isEmpty() ? QJsonValue(QJsonValue::Null) : QJsonValue(focus));
    }
    if (fields.contains(QStringLiteral("horizon_decision"))) {
        const QString decision = fields.value(QStringLiteral("horizon_decision")).toString();
        if (!decision.isEmpty() && !kHorizonDecisions.contains(decision))
            return refuse(tr("Choose whether to renew or end the horizon."));
        params.insert(QStringLiteral("horizon_decision"),
                      decision.isEmpty() ? QJsonValue(QJsonValue::Null) : QJsonValue(decision));
    }
    if (fields.contains(QStringLiteral("renew_length_days"))) {
        const QString length = fields.value(QStringLiteral("renew_length_days")).toString().trimmed();
        if (length.isEmpty()) {
            params.insert(QStringLiteral("renew_length_days"), QJsonValue::Null);
        } else {
            bool ok = false;
            const int days = length.toInt(&ok);
            if (!ok || days < 1 || days > 36500) return refuse(tr("The new length is 1 to 36500 days, or open-ended."));
            params.insert(QStringLiteral("renew_length_days"), days);
        }
    }
    if (fields.contains(QStringLiteral("decisions"))) {
        QJsonArray rows;
        if (const QString invalid = decisionRows(fields.value(QStringLiteral("decisions")).toList(), rows); !invalid.isEmpty())
            return refuse(invalid);
        params.insert(QStringLiteral("decisions"), rows);
    }
    m_client.mutateEntity(QStringLiteral("checkpoint.edit"), params, checkpointResponse(QStringLiteral("edit")));
}

void Backend::removeCheckpointReview(const QString &id) {
    QVariantMap current;
    for (const QVariant &entry : std::as_const(m_checkpointReviews))
        if (entry.toMap().value(QStringLiteral("id")).toString() == id) current = entry.toMap();
    if (current.isEmpty()) return;
    m_client.mutateEntity(QStringLiteral("checkpoint.remove"),
                          {{QStringLiteral("id"), id},
                           {QStringLiteral("expected_version"), current.value(QStringLiteral("version")).toLongLong()}},
                          checkpointResponse(QStringLiteral("remove")));
}
