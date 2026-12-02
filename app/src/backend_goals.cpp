// Active goals and history share the same socket and CLI read paths.
#include "backend.h"

#include <QJsonArray>
#include <QJsonObject>

#include <cmath>
#include <optional>

namespace {
QString text(const QVariantMap &fields, const char *key) { return fields.value(QLatin1String(key)).toString(); }

// An optional tier bound: absent, null or empty means none.
std::optional<double> bound(const QVariantMap &fields, const char *key) {
    const QVariant value = fields.value(QLatin1String(key));
    if (!value.isValid() || value.isNull() || value.toString().trimmed().isEmpty()) return std::nullopt;
    bool ok = false;
    const double number = value.toDouble(&ok);
    if (!ok || !std::isfinite(number)) return std::nullopt;
    return number;
}

// floor (at_least only) <= target <= ceiling, target > 0. Writes the tier
// into `params` and returns an empty string, or the reason it is invalid.
QString writeTier(const QVariantMap &fields, bool atMost, QJsonObject &params) {
    const auto target = bound(fields, "target");
    if (!target || !(*target > 0)) return Backend::tr("The target must be greater than zero.");
    const auto floor = atMost ? std::nullopt : bound(fields, "floor");
    const auto ceiling = bound(fields, "ceiling");
    if (floor && (*floor < 0 || *floor > *target)) return Backend::tr("The floor must be between zero and the target.");
    if (ceiling && *ceiling < *target) return Backend::tr("The ceiling must be at least the target.");
    params.insert(QStringLiteral("target"), *target);
    if (floor) params.insert(QStringLiteral("floor"), *floor);
    if (ceiling) params.insert(QStringLiteral("ceiling"), *ceiling);
    return {};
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
            if (!m_goalHistoryId.isEmpty()) {
                QString activeId;
                for (const QVariant &entry : m_goals)
                    if (entry.toMap().value("id").toString() == m_goalHistoryId) activeId = m_goalHistoryId;
                loadGoalHistory(activeId);
            }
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
    for (const QVariant &entry : m_goals) {
        const QVariantMap row = entry.toMap();
        if (row.value(QStringLiteral("id")).toString() == id) return row.value(QStringLiteral("version"), -1).toLongLong();
    }
    return -1;
}

void Backend::addGoal(const QVariantMap &fields) {
    const QString period = text(fields, "period");
    const bool atMost = text(fields, "direction") == QLatin1String("at_most");
    QJsonObject params{{QStringLiteral("period"), period.isEmpty() ? QStringLiteral("day") : period}};
    if (const QString invalid = writeTier(fields, atMost, params); !invalid.isEmpty()) {
        emit goalWriteFinished(false, invalid);
        return;
    }
    // At most one scope; none means all work.
    for (const char *key : {"project_id", "epic_id", "item_id"})
        if (!text(fields, key).isEmpty()) {
            params.insert(QLatin1String(key), text(fields, key));
            break;
        }
    const QString metric = text(fields, "metric_id");
    if (!metric.isEmpty()) params.insert(QStringLiteral("metric_id"), metric);
    // Minutes goals may be at_most too; no direction is the server's at_least.
    const QString direction = text(fields, "direction");
    if (!direction.isEmpty()) params.insert(QStringLiteral("direction"), direction);
    m_client.mutateEntity(QStringLiteral("goal.add"), params, goalResponse());
}

void Backend::editGoal(const QString &id, const QVariantMap &tier) {
    if (id.isEmpty()) return;
    bool atMost = false;
    for (const QVariant &entry : m_goals) {
        const QVariantMap row = entry.toMap();
        if (row.value(QStringLiteral("id")).toString() == id)
            atMost = row.value(QStringLiteral("direction")).toString() == QLatin1String("at_most");
    }
    QJsonObject params{{QStringLiteral("id"), id}};
    // goal.edit writes the whole tier: an omitted floor or ceiling is none.
    if (const QString invalid = writeTier(tier, atMost, params); !invalid.isEmpty()) {
        emit goalWriteFinished(false, invalid);
        return;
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
            if (result.error.kind == CoreClient::ErrorKind::Conflict) loadGoals();
            return;
        }
        clearError();
        emit goalWriteFinished(true, QString());
        loadGoals();
    };
}
