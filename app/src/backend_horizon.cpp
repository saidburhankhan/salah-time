// Horizons: the list (horizon.list with ended ones) and each horizon's detail
// (horizon.get with its ended goals too), horizon CRUD (horizon.add / edit /
// end / remove), its stored projects (horizon.project_add / project_remove
// with a preview), the Horizons page's 14-day hours (report.series) and the
// month calendar's day colours (horizon.colours). A horizon contains its
// goals and keeps its own project list.
// Today's Day N per horizon, colour and streak come with day.get and
// status.get.
#include "backend.h"

#include <QJsonArray>
#include <QJsonObject>

#include <algorithm>
#include <memory>
#include <optional>

namespace {
// A whole number in [low, high] from a field, or nothing.
std::optional<int> wholeNumber(const QVariant &value, int low, int high) {
    if (!value.isValid() || value.isNull()) return std::nullopt;
    bool ok = false;
    const QString text = value.toString().trimmed();
    const int number = text.toInt(&ok);
    if (!ok || number < low || number > high) return std::nullopt;
    return number;
}

// An ISO day from a field: "" when empty, nothing when malformed.
std::optional<QString> isoDay(const QVariant &value) {
    const QString text = value.toString().trimmed();
    if (text.isEmpty()) return QString();
    const QDate date = QDate::fromString(text, Qt::ISODate);
    if (!date.isValid()) return std::nullopt;
    return date.toString(Qt::ISODate);
}
} // namespace

QVariantMap Backend::dayHorizon() const {
    const QJsonValue horizon = m_dayPlan.json.value(QStringLiteral("horizon"));
    return horizon.isObject() ? horizon.toObject().toVariantMap() : QVariantMap();
}

void Backend::applyStatusHorizon(const QJsonObject &status) {
    QVariantMap next;
    for (const char *key : {"horizons", "next_checkpoint", "checkpoints_due", "day_colour", "day_over", "streak"})
        next.insert(QString::fromLatin1(key), status.value(QLatin1String(key)).toVariant());
    if (next.value(QStringLiteral("horizons")).isNull()) next.insert(QStringLiteral("horizons"), QVariantList());
    if (next == m_statusHorizon) return;
    m_statusHorizon = next;
    emit statusHorizonChanged();
}

void Backend::loadHorizons() {
    m_horizonLoaded = true;
    const quint64 request = ++m_horizonRequest;
    m_client.horizonList([this, request](const CoreClient::Result &result) {
        if (request != m_horizonRequest) return;
        const auto *data = std::get_if<Dto::Json>(&result.value);
        if (!result.ok || !data) {
            if (!result.ok && result.error.rpcCode != -32601) fail(result.error.message);
            return;
        }
        m_horizons = data->value.toArray().toVariantList();
        // Keep the details of horizons still listed until their fresh copy
        // arrives, so the page does not flicker.
        QVariantMap kept;
        for (const QVariant &entry : std::as_const(m_horizons)) {
            const QString id = entry.toMap().value(QStringLiteral("id")).toString();
            if (m_horizonDetails.contains(id)) kept.insert(id, m_horizonDetails.value(id));
        }
        m_horizonDetails = kept;
        emit horizonsChanged();
        for (const QVariant &entry : std::as_const(m_horizons))
            loadHorizonDetail(entry.toMap().value(QStringLiteral("id")).toString(), request);
    });
}

void Backend::loadHorizonDetail(const QString &id, quint64 generation) {
    if (id.isEmpty()) return;
    m_client.horizonShow(id, [this, id, generation](const CoreClient::Result &result) {
        if (generation != m_horizonRequest) return;
        if (const auto *data = std::get_if<Dto::Json>(&result.value); result.ok && data) {
            m_horizonDetails.insert(id, data->json.toVariantMap());
            emit horizonsChanged();
        }
    });
}

QVariantMap Backend::horizonById(const QString &id) const {
    for (const QVariant &entry : m_horizons) {
        const QVariantMap horizon = entry.toMap();
        if (horizon.value(QStringLiteral("id")).toString() == id) return horizon;
    }
    return {};
}

// A goal from today's goals.list, else from a loaded horizon's goals (ended
// ones included).
QVariantMap Backend::goalById(const QString &id) const {
    for (const QVariant &entry : m_goals)
        if (entry.toMap().value(QStringLiteral("id")).toString() == id) return entry.toMap();
    for (const QVariant &detail : m_horizonDetails)
        for (const QVariant &entry : detail.toMap().value(QStringLiteral("goals")).toList())
            if (entry.toMap().value(QStringLiteral("id")).toString() == id) return entry.toMap();
    return {};
}

void Backend::loadDayColours(const QString &from, const QString &to) {
    const QDate first = QDate::fromString(from, Qt::ISODate);
    const QDate last = QDate::fromString(to, Qt::ISODate);
    if (!first.isValid() || !last.isValid() || last < first || first.daysTo(last) >= 400) return;
    m_coloursFrom = from;
    m_coloursTo = to;
    const quint64 request = ++m_coloursRequest;
    m_client.rpcRead(QStringLiteral("horizon.colours"), {{QStringLiteral("from"), from}, {QStringLiteral("to"), to}},
                     [this, request](const CoreClient::Result &result) {
        if (request != m_coloursRequest) return;
        if (const auto *data = std::get_if<Dto::Json>(&result.value)) {
            QVariantMap colours;
            for (const QJsonValue &value : data->value.toArray()) {
                const QJsonObject day = value.toObject();
                colours.insert(day.value(QStringLiteral("date")).toString(), day.toVariantMap());
            }
            m_dayColours = colours;
            emit dayColoursChanged();
        } else if (!result.ok) {
            // No daemon (the CLI fallback) or one without horizon.colours:
            // the calendar stays plain.
            if (!m_dayColours.isEmpty()) {
                m_dayColours.clear();
                emit dayColoursChanged();
            }
        }
    });
}

void Backend::refreshHorizonViews(const QStringList &scopes) {
    // A horizon's goals carry today's progress, so work and goal changes
    // reload the cards too.
    static const QStringList horizonScopes{QStringLiteral("horizon"), QStringLiteral("projects"),
                                           QStringLiteral("checkpoint_reviews"), QStringLiteral("goals"),
                                           QStringLiteral("sessions"), QStringLiteral("epics"),
                                           QStringLiteral("items")};
    static const QStringList colourScopes{
        QStringLiteral("horizon"), QStringLiteral("sessions"), QStringLiteral("goals"), QStringLiteral("items"),
        QStringLiteral("projects"), QStringLiteral("epics"), QStringLiteral("checkpoint_reviews"),
        QStringLiteral("config")};
    auto touches = [&scopes](const QStringList &wanted) {
        if (scopes.isEmpty()) return true;
        for (const QString &scope : wanted)
            if (scopes.contains(scope)) return true;
        return false;
    };
    if (m_horizonLoaded && touches(horizonScopes)) loadHorizons();
    if (!m_recentHorizon.isEmpty() && touches(horizonScopes)) loadHorizonRecent(m_recentHorizon, m_recentDays);
    if (!m_coloursFrom.isEmpty() && touches(colourScopes)) loadDayColours(m_coloursFrom, m_coloursTo);
}

CoreClient::Callback Backend::horizonResponse(const QString &kind) {
    return [this, kind](const CoreClient::Result &result) {
        if (!result.ok) {
            fail(result.error.message);
            emit horizonWriteFinished(kind, false, result.error.message);
            if (result.error.kind == CoreClient::ErrorKind::Conflict) loadHorizons();
            return;
        }
        clearError();
        emit horizonWriteFinished(kind, true, QString());
        m_refreshPending = true;
        loadHorizons();
        refreshHorizonViews({QStringLiteral("horizon")});
        refreshHorizonReports({QStringLiteral("horizon")});
    };
}

// Validates `fields` into `params`. With `current` (an edit) only fields that
// differ from it are sent; an empty outcome then clears it.
QString Backend::horizonParams(const QVariantMap &fields, const QVariantMap &current, QJsonObject &params) const {
    const bool edit = !current.isEmpty();
    auto differs = [&](const QString &key, const QVariant &value) {
        if (!edit) return true;
        const QVariant old = current.value(key);
        if (old.isNull() || !old.isValid()) return !(value.isNull() || !value.isValid());
        if (value.isNull() || !value.isValid()) return true;
        return old.toString() != value.toString();
    };
    if (fields.contains(QStringLiteral("name")) || !edit) {
        const QString name = fields.value(QStringLiteral("name")).toString().simplified();
        if (name.isEmpty()) return tr("Give the horizon a name.");
        if (name.size() > 80) return tr("Keep the name to 80 characters.");
        if (differs(QStringLiteral("name"), name)) params.insert(QStringLiteral("name"), name);
    }
    if (fields.contains(QStringLiteral("start_day")) || !edit) {
        const auto start = isoDay(fields.value(QStringLiteral("start_day")));
        if (!start || start->isEmpty()) return tr("Enter the start day as YYYY-MM-DD.");
        if (differs(QStringLiteral("start_day"), *start)) params.insert(QStringLiteral("start_day"), *start);
    }
    if (fields.contains(QStringLiteral("length_days")) || fields.contains(QStringLiteral("open"))) {
        const QVariant length = fields.value(QStringLiteral("length_days"));
        const bool open = fields.value(QStringLiteral("open")).toBool() || length.toString().trimmed().isEmpty();
        if (open) {
            if (edit && differs(QStringLiteral("length_days"), QVariant()))
                params.insert(QStringLiteral("length_days"), QJsonValue::Null);
        } else if (const auto days = wholeNumber(length, 1, 36500)) {
            if (differs(QStringLiteral("length_days"), *days)) params.insert(QStringLiteral("length_days"), *days);
        } else {
            return tr("The length is 1 to 36500 days, or open-ended.");
        }
    }
    if (const QVariant every = fields.value(QStringLiteral("checkpoint_every")); !every.toString().trimmed().isEmpty()) {
        const auto days = wholeNumber(every, 7, 36500);
        if (!days) return tr("Checkpoints come every 7 to 36500 days.");
        if (differs(QStringLiteral("checkpoint_every"), *days)) params.insert(QStringLiteral("checkpoint_every"), *days);
    }
    if (const QVariant block = fields.value(QStringLiteral("block_days")); !block.toString().trimmed().isEmpty()) {
        const auto days = wholeNumber(block, 7, 365);
        if (!days) return tr("A block is 7 to 365 days.");
        if (differs(QStringLiteral("block_days"), *days)) params.insert(QStringLiteral("block_days"), *days);
    }
    if (fields.contains(QStringLiteral("outcome"))) {
        const QString outcome = fields.value(QStringLiteral("outcome")).toString().simplified();
        if (outcome.size() > 200) return tr("Keep the outcome to one line of 200 characters.");
        if (!outcome.isEmpty()) {
            if (differs(QStringLiteral("outcome"), outcome)) params.insert(QStringLiteral("outcome"), outcome);
        } else if (edit && differs(QStringLiteral("outcome"), QVariant())) {
            params.insert(QStringLiteral("outcome"), QJsonValue::Null);
        }
    }
    // reopen=true clears ended_on (an ended horizon runs again).
    if (edit && fields.value(QStringLiteral("reopen")).toBool() && !current.value(QStringLiteral("ended_on")).isNull())
        params.insert(QStringLiteral("ended_on"), QJsonValue::Null);
    if (const QVariant position = fields.value(QStringLiteral("position")); !position.toString().trimmed().isEmpty()) {
        const auto value = wholeNumber(position, 0, 1000000);
        if (!value) return tr("The position is a whole number from 0.");
        if (differs(QStringLiteral("position"), *value)) params.insert(QStringLiteral("position"), *value);
    }
    return {};
}

void Backend::addHorizon(const QVariantMap &fields) {
    QJsonObject params;
    if (const QString invalid = horizonParams(fields, {}, params); !invalid.isEmpty()) {
        emit horizonWriteFinished(QStringLiteral("horizon"), false, invalid);
        return;
    }
    m_client.mutateEntity(QStringLiteral("horizon.add"), params, horizonResponse(QStringLiteral("horizon")));
}

void Backend::editHorizon(const QString &id, const QVariantMap &fields) {
    const QVariantMap current = horizonById(id);
    if (current.isEmpty()) return;
    QJsonObject params;
    if (const QString invalid = horizonParams(fields, current, params); !invalid.isEmpty()) {
        emit horizonWriteFinished(QStringLiteral("horizon"), false, invalid);
        return;
    }
    if (params.isEmpty()) {
        emit horizonWriteFinished(QStringLiteral("horizon"), true, QString());
        return;
    }
    params.insert(QStringLiteral("id"), id);
    params.insert(QStringLiteral("expected_version"), current.value(QStringLiteral("version")).toLongLong());
    m_client.mutateEntity(QStringLiteral("horizon.edit"), params, horizonResponse(QStringLiteral("horizon")));
}

// Moves a horizon `delta` places in the order the Horizons page shows
// (running ones, then ended ones) and renumbers every position that changed,
// so ties never block a move.
void Backend::moveHorizon(const QString &id, int delta) {
    QVariantList order, ended;
    for (const QVariant &entry : std::as_const(m_horizons))
        (entry.toMap().value(QStringLiteral("ended_on")).isNull() ? order : ended).append(entry);
    order += ended;
    int from = -1;
    for (int i = 0; i < order.size(); ++i)
        if (order.at(i).toMap().value(QStringLiteral("id")).toString() == id) from = i;
    const int to = from + delta;
    if (from < 0 || delta == 0 || to < 0 || to >= order.size()) return;
    order.move(from, to);
    QList<QJsonObject> edits;
    for (int i = 0; i < order.size(); ++i) {
        const QVariantMap horizon = order.at(i).toMap();
        if (horizon.value(QStringLiteral("position")).toInt() == i) continue;
        edits.append(QJsonObject{{QStringLiteral("id"), horizon.value(QStringLiteral("id")).toString()},
                                 {QStringLiteral("expected_version"), horizon.value(QStringLiteral("version")).toLongLong()},
                                 {QStringLiteral("position"), i}});
    }
    if (edits.isEmpty()) return;
    auto remaining = std::make_shared<int>(int(edits.size()));
    auto failed = std::make_shared<QString>();
    for (const QJsonObject &params : std::as_const(edits)) {
        m_client.mutateEntity(QStringLiteral("horizon.edit"), params, [this, remaining, failed](const CoreClient::Result &result) {
            if (!result.ok && failed->isEmpty()) *failed = result.error.message;
            if (--*remaining > 0) return;
            if (!failed->isEmpty()) fail(*failed);
            else clearError();
            emit horizonWriteFinished(QStringLiteral("move"), failed->isEmpty(), *failed);
            m_refreshPending = true;
            loadHorizons();
            refreshHorizonReports({QStringLiteral("horizon")});
        });
    }
}

void Backend::endHorizon(const QString &id, const QString &endedOn) {
    const QVariantMap current = horizonById(id);
    if (current.isEmpty()) return;
    QJsonObject params{{QStringLiteral("id"), id},
                       {QStringLiteral("expected_version"), current.value(QStringLiteral("version")).toLongLong()}};
    const auto day = isoDay(endedOn);
    if (!day) {
        emit horizonWriteFinished(QStringLiteral("end"), false, tr("Enter the last day as YYYY-MM-DD."));
        return;
    }
    if (!day->isEmpty()) params.insert(QStringLiteral("ended_on"), *day);
    m_client.mutateEntity(QStringLiteral("horizon.end"), params, horizonResponse(QStringLiteral("end")));
}

void Backend::removeHorizon(const QString &id) {
    const QVariantMap current = horizonById(id);
    if (current.isEmpty()) return;
    m_client.mutateEntity(QStringLiteral("horizon.remove"),
                          {{QStringLiteral("id"), id},
                           {QStringLiteral("expected_version"), current.value(QStringLiteral("version")).toLongLong()}},
                          horizonResponse(QStringLiteral("remove")));
}

void Backend::addHorizonProject(const QString &horizonId, const QString &projectId) {
    if (horizonId.isEmpty() || projectId.isEmpty()) return;
    m_client.mutateEntity(QStringLiteral("horizon.project_add"),
                          {{QStringLiteral("horizon_id"), horizonId}, {QStringLiteral("project_id"), projectId}},
                          horizonResponse(QStringLiteral("project")));
}

void Backend::previewHorizonProjectRemoval(const QString &horizonId, const QString &projectId) {
    if (horizonId.isEmpty() || projectId.isEmpty()) return;
    const quint64 request = ++m_projectPreviewRequest;
    m_client.rpcRead(QStringLiteral("horizon.project_remove"),
                     {{QStringLiteral("horizon_id"), horizonId}, {QStringLiteral("project_id"), projectId},
                      {QStringLiteral("preview"), true}},
                     [this, request, horizonId, projectId](const CoreClient::Result &result) {
        if (request != m_projectPreviewRequest) return;
        if (const auto *data = std::get_if<Dto::Json>(&result.value); result.ok && data) {
            emit horizonProjectPreview(horizonId, projectId, data->json.toVariantMap(), QString());
            return;
        }
        const QString message = result.ok ? tr("The daemon sent no preview.") : result.error.message;
        if (!result.ok) fail(message);
        emit horizonProjectPreview(horizonId, projectId, {}, message);
    });
}

void Backend::removeHorizonProject(const QString &horizonId, const QString &projectId) {
    if (horizonId.isEmpty() || projectId.isEmpty()) return;
    m_client.mutateEntity(QStringLiteral("horizon.project_remove"),
                          {{QStringLiteral("horizon_id"), horizonId}, {QStringLiteral("project_id"), projectId}},
                          [this, inner = horizonResponse(QStringLiteral("project"))](const CoreClient::Result &result) {
        inner(result);
        // Goals lost a Counts entry (or were left needing one).
        if (result.ok) loadGoals();
    });
}

// The last `days` days through today (or the horizon's end), from Day 1
// at the earliest, by day.
void Backend::loadHorizonRecent(const QString &horizonId, int days) {
    m_recentHorizon = horizonId;
    m_recentDays = std::clamp(days, 1, 366);
    const QVariantMap horizon = horizonById(horizonId);
    if (horizonId.isEmpty() || horizon.isEmpty()) {
        if (!m_horizonRecent.isEmpty()) {
            m_horizonRecent.clear();
            emit horizonRecentChanged();
        }
        return;
    }
    QDate last = m_today;
    for (const char *key : {"ended_on", "ends_on"}) {
        const QDate end = QDate::fromString(horizon.value(QLatin1String(key)).toString(), Qt::ISODate);
        if (end.isValid() && end < last) last = end;
    }
    QDate first = last.addDays(1 - m_recentDays);
    // Not before Day 1 (a horizon that starts later shows its first day).
    const QDate start = QDate::fromString(horizon.value(QStringLiteral("start_day")).toString(), Qt::ISODate);
    if (start.isValid() && start > first) first = std::min(start, last);
    const QJsonObject params{{QStringLiteral("horizon_id"), horizonId},
                             {QStringLiteral("from"), first.toString(Qt::ISODate)},
                             {QStringLiteral("to"), last.toString(Qt::ISODate)},
                             {QStringLiteral("interval"), QStringLiteral("day")}};
    const quint64 request = ++m_recentRequest;
    m_client.rpcRead(QStringLiteral("report.series"), params, [this, request, params](const CoreClient::Result &result) {
        if (request != m_recentRequest) return;
        if (const auto *data = std::get_if<Dto::Json>(&result.value); result.ok && data) {
            m_horizonRecent = data->json.toVariantMap();
            m_horizonRecent.insert(QStringLiteral("_request"), params.toVariantMap());
        } else {
            m_horizonRecent.clear();
        }
        emit horizonRecentChanged();
    });
}
