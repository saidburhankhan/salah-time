// Active goals and history share the same socket and CLI read paths.
#include "backend.h"

#include <QJsonArray>
#include <QJsonObject>

#include <cmath>
#include <optional>

QJsonValue typedBound(const QVariant &value) {
    const QString typed = value.isNull() ? QString() : value.toString().trimmed();
    if (typed.isEmpty()) return QJsonValue(QJsonValue::Undefined);
    bool ok = false;
    const double number = QString(typed).replace(QLatin1Char(','), QLatin1Char('.')).toDouble(&ok);
    return ok && std::isfinite(number) ? QJsonValue(number) : QJsonValue(typed);
}

namespace {
const QStringList kKinds{QStringLiteral("growth"), QStringLiteral("maintenance"), QStringLiteral("process"),
                         QStringLiteral("limit")};

QString text(const QVariantMap &fields, const char *key) { return fields.value(QLatin1String(key)).toString(); }

// Writes the typed tier into `params`: what was entered, never judged here
// (an at-most goal has no floor). The server validates and its error is shown.
void writeTier(const QVariantMap &fields, bool atMost, QJsonObject &params) {
    for (const char *key : {"target", "floor", "ceiling"}) {
        if (atMost && QLatin1String(key) == QLatin1String("floor")) continue;
        const QJsonValue bound = typedBound(fields.value(QLatin1String(key)));
        if (!bound.isUndefined()) params.insert(QLatin1String(key), bound);
    }
}

// A scope list from QML as `[ScopeTarget]`: each entry is either a target
// ({project_id} | {epic_id} | {item_id}) or a GoalView ScopeEntry ({kind, id};
// kind project, epic or routine). Entries naming nothing are dropped.
QJsonArray scopeTargets(const QVariant &value) {
    QJsonArray targets;
    for (const QVariant &entry : value.toList()) {
        const QVariantMap map = entry.toMap();
        QString key, id;
        for (const char *field : {"project_id", "epic_id", "item_id"})
            if (!text(map, field).isEmpty() && !map.contains(QStringLiteral("kind"))) {
                key = QLatin1String(field);
                id = text(map, field);
                break;
            }
        if (key.isEmpty()) {
            const QString kind = text(map, "kind");
            id = text(map, "id");
            key = kind == QLatin1String("project") ? QStringLiteral("project_id")
                : kind == QLatin1String("epic")    ? QStringLiteral("epic_id")
                : kind == QLatin1String("routine") ? QStringLiteral("item_id")
                                                   : QString();
        }
        if (key.isEmpty() || id.isEmpty()) continue;
        targets.append(QJsonObject{{key, id}});
    }
    return targets;
}
}

void Backend::loadGoals() {
    const quint64 request = ++m_goalsRequest;
    m_client.goalsList([this, request](const CoreClient::Result &result) {
        if (request != m_goalsRequest) return;
        if (const auto *data = std::get_if<Dto::Json>(&result.value)) {
            m_goals = data->value.toArray().toVariantList();
            emit goalsChanged();
            // A tier edit keeps the goal's id, so an open history refreshes in
            // place; a goal gone from the list closes it.
            // A goal of a loaded horizon (not in today's list: another
            // period, or ended) keeps its history open too.
            if (!m_goalHistoryId.isEmpty())
                loadGoalHistory(goalById(m_goalHistoryId).isEmpty() ? QString() : m_goalHistoryId);
        } else if (!result.ok) {
            fail(result.error.message);
        }
    });
}

void Backend::loadGoalHistory(const QString &id) {
    const bool changedId = m_goalHistoryId != id;
    m_goalHistoryId = id;
    const quint64 request = ++m_goalHistoryRequest;
    if (changedId || id.isEmpty()) {
        m_goalHistory.clear();
        emit goalHistoryChanged();
    }
    if (id.isEmpty()) return;
    // The longest span the daemon serves (730 days), ending today.
    m_client.goalsHistory(id, m_today.addDays(-729).toString(Qt::ISODate), todayDay(), [this, request, id](const CoreClient::Result &result) {
        if (request != m_goalHistoryRequest || id != m_goalHistoryId) return;
        if (const auto *data = std::get_if<Dto::Json>(&result.value)) {
            m_goalHistory = data->value.toArray().toVariantList();
            emit goalHistoryChanged();
        } else if (!result.ok) {
            fail(result.error.message);
        }
    });
}

qint64 Backend::goalVersion(const QString &id) const {
    const QVariantMap goal = goalById(id);
    return goal.isEmpty() ? -1 : goal.value(QStringLiteral("version"), -1).toLongLong();
}

void Backend::addGoal(const QVariantMap &fields) {
    const QString period = text(fields, "period");
    const bool atMost = text(fields, "direction") == QLatin1String("at_most");
    // A goal lives in exactly one horizon.
    const QString horizonId = text(fields, "horizon_id");
    if (horizonId.isEmpty()) {
        emit goalWriteFinished(false, tr("A goal belongs to a horizon. Add it on the Horizons page."));
        return;
    }
    QJsonObject params{{QStringLiteral("horizon_id"), horizonId},
                       {QStringLiteral("period"), period.isEmpty() ? QStringLiteral("day") : period}};
    const QString kind = text(fields, "kind");
    if (!kind.isEmpty()) {
        if (!kKinds.contains(kind)) {
            emit goalWriteFinished(false, tr("Pick a kind: growth, maintenance, process or limit."));
            return;
        }
        params.insert(QStringLiteral("kind"), kind);
    }
    writeTier(fields, atMost, params);
    // Scope lists. An omitted exclude list on an all-work goal lets the
    // server prefill the projects that do not count as work; an explicit
    // empty list means truly all work.
    // All work is explicit (`all_work: true`): without it and without
    // include entries the server counts the horizon's projects.
    const bool allWork = fields.value(QStringLiteral("all_work")).toBool();
    if (allWork) {
        params.insert(QStringLiteral("all_work"), true);
    } else if (fields.contains(QStringLiteral("include"))) {
        const QJsonArray include = scopeTargets(fields.value(QStringLiteral("include")));
        if (!include.isEmpty()) params.insert(QStringLiteral("include"), include);
    } else {
        // The single-id shorthand: at most one scope; none means all work.
        for (const char *key : {"project_id", "epic_id", "item_id"})
            if (!text(fields, key).isEmpty()) {
                params.insert(QLatin1String(key), text(fields, key));
                break;
            }
    }
    if (fields.contains(QStringLiteral("exclude")))
        params.insert(QStringLiteral("exclude"), scopeTargets(fields.value(QStringLiteral("exclude"))));
    const QString metric = text(fields, "metric_id");
    if (!metric.isEmpty()) params.insert(QStringLiteral("metric_id"), metric);
    // Minutes goals may be at_most too; no direction is the server's at_least.
    const QString direction = text(fields, "direction");
    if (!direction.isEmpty()) params.insert(QStringLiteral("direction"), direction);
    m_client.mutateEntity(QStringLiteral("goal.add"), params, goalResponse());
}

void Backend::editGoal(const QString &id, const QVariantMap &fields) {
    if (id.isEmpty()) return;
    const bool atMost = goalById(id).value(QStringLiteral("direction")).toString() == QLatin1String("at_most");
    QJsonObject params{{QStringLiteral("id"), id}};
    const bool scoped = fields.contains(QStringLiteral("include")) || fields.contains(QStringLiteral("exclude"));
    const bool kinded = fields.contains(QStringLiteral("kind"));
    // goal.edit writes the whole tier: an omitted floor or ceiling is none.
    // A scope- or kind-only edit leaves the tier out and keeps it.
    if (fields.contains(QStringLiteral("target")) || !(scoped || kinded)) writeTier(fields, atMost, params);
    // Full replacements from the current period on; an omitted list is kept.
    for (const char *key : {"include", "exclude"})
        if (fields.contains(QLatin1String(key)))
            params.insert(QLatin1String(key), scopeTargets(fields.value(QLatin1String(key))));
    if (kinded) {
        const QString kind = text(fields, "kind");
        if (!kind.isEmpty() && !kKinds.contains(kind)) {
            emit goalWriteFinished(false, tr("Pick a kind: growth, maintenance, process or limit."));
            return;
        }
        params.insert(QStringLiteral("kind"), kind.isEmpty() ? QJsonValue(QJsonValue::Null) : QJsonValue(kind));
    }
    const qint64 version = goalVersion(id);
    if (version >= 0) params.insert(QStringLiteral("expected_version"), version);
    m_client.mutateEntity(QStringLiteral("goal.edit"), params, goalResponse());
}

void Backend::endGoal(const QString &id) {
    if (id.isEmpty()) return;
    QJsonObject params{{QStringLiteral("id"), id}};
    const qint64 version = goalVersion(id);
    if (version >= 0) params.insert(QStringLiteral("expected_version"), version);
    m_client.mutateEntity(QStringLiteral("goal.end"), params, goalResponse());
}

void Backend::removeGoal(const QString &id) {
    if (id.isEmpty()) return;
    QJsonObject params{{QStringLiteral("id"), id}};
    const qint64 version = goalVersion(id);
    if (version >= 0) params.insert(QStringLiteral("expected_version"), version);
    m_client.mutateEntity(QStringLiteral("goal.remove"), params, goalResponse());
}

CoreClient::Callback Backend::goalResponse() {
    return [this](const CoreClient::Result &result) {
        if (!result.ok) {
            fail(result.error.message);
            emit goalWriteFinished(false, result.error.message);
            // A conflict means the list is stale.
            if (result.error.kind == CoreClient::ErrorKind::Conflict) {
                loadGoals();
                if (m_horizonLoaded) loadHorizons();
            }
            return;
        }
        clearError();
        emit goalWriteFinished(true, QString());
        loadGoals();
        // The horizon cards hold the goals with their progress.
        if (m_horizonLoaded) loadHorizons();
        refreshHorizonReports({QStringLiteral("goals")});
    };
}
