// The horizon: the shared clock (horizon.get / horizon.set), project
// membership (project.join / membership_edit / leave), excused days and the
// month calendar's day colours (horizon.colours). Today's Day N, colour and
// streak come with day.get and status.get.
#include "backend.h"

#include <QJsonArray>
#include <QJsonObject>

#include <optional>

namespace {
const QStringList kKinds{QStringLiteral("growth"), QStringLiteral("maintenance"), QStringLiteral("process"),
                         QStringLiteral("limit")};
const QStringList kReasons{QStringLiteral("sick"), QStringLiteral("travel"), QStringLiteral("other")};

// A whole number in [low, high] from a field, or nothing.
std::optional<int> wholeNumber(const QVariant &value, int low, int high) {
    if (!value.isValid() || value.isNull()) return std::nullopt;
    bool ok = false;
    const QString text = value.toString().trimmed();
    const int number = text.toInt(&ok);
    if (!ok || number < low || number > high) return std::nullopt;
    return number;
}
}

QVariantMap Backend::dayHorizon() const {
    const QJsonValue horizon = m_dayPlan.json.value(QStringLiteral("horizon"));
    return horizon.isObject() ? horizon.toObject().toVariantMap() : QVariantMap();
}

QVariantMap Backend::dayExcuse() const {
    const QJsonValue excused = m_dayPlan.json.value(QStringLiteral("excused"));
    return excused.isObject() ? excused.toObject().toVariantMap() : QVariantMap();
}

void Backend::applyStatusHorizon(const QJsonObject &status) {
    const QJsonValue horizon = status.value(QStringLiteral("horizon"));
    const QVariantMap next = horizon.isObject() ? horizon.toObject().toVariantMap() : QVariantMap();
    if (next == m_statusHorizon) return;
    m_statusHorizon = next;
    emit statusHorizonChanged();
}

void Backend::loadHorizon() {
    m_horizonLoaded = true;
    const quint64 request = ++m_horizonRequest;
    m_client.horizonGet([this, request](const CoreClient::Result &result) {
        if (request != m_horizonRequest) return;
        if (const auto *data = std::get_if<Dto::Json>(&result.value)) {
            m_horizon = data->json.toVariantMap();
            emit horizonChanged();
        } else if (!result.ok) {
            fail(result.error.message);
        }
    });
}

QVariantMap Backend::membershipFor(const QString &projectId) const {
    for (const QVariant &entry : m_horizon.value(QStringLiteral("members")).toList()) {
        const QVariantMap member = entry.toMap();
        if (member.value(QStringLiteral("project_id")).toString() == projectId
            && member.value(QStringLiteral("left_on")).isNull())
            return member;
    }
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
    static const QStringList horizonScopes{QStringLiteral("horizon"), QStringLiteral("projects"),
                                           QStringLiteral("checkpoint_reviews")};
    static const QStringList colourScopes{
        QStringLiteral("horizon"), QStringLiteral("excused_days"), QStringLiteral("sessions"),
        QStringLiteral("goals"), QStringLiteral("items"), QStringLiteral("projects"), QStringLiteral("epics"),
        QStringLiteral("checkpoint_reviews"), QStringLiteral("config")};
    auto touches = [&scopes](const QStringList &wanted) {
        if (scopes.isEmpty()) return true;
        for (const QString &scope : wanted)
            if (scopes.contains(scope)) return true;
        return false;
    };
    if (m_horizonLoaded && touches(horizonScopes)) loadHorizon();
    if (!m_coloursFrom.isEmpty() && touches(colourScopes)) loadDayColours(m_coloursFrom, m_coloursTo);
}

CoreClient::Callback Backend::horizonResponse(const QString &kind) {
    return [this, kind](const CoreClient::Result &result) {
        if (!result.ok) {
            fail(result.error.message);
            emit horizonWriteFinished(kind, false, result.error.message);
            if (result.error.kind == CoreClient::ErrorKind::Conflict) loadHorizon();
            return;
        }
        clearError();
        emit horizonWriteFinished(kind, true, QString());
        m_refreshPending = true;
        loadHorizon();
        refreshHorizonViews({QStringLiteral("horizon")});
    };
}

void Backend::setHorizon(const QString &startDay, int blockDays) {
    QJsonObject params;
    const QDate start = QDate::fromString(startDay.trimmed(), Qt::ISODate);
    if (!startDay.trimmed().isEmpty()) {
        if (!start.isValid()) {
            emit horizonWriteFinished(QStringLiteral("horizon"), false, tr("Enter the start day as YYYY-MM-DD."));
            return;
        }
        params.insert(QStringLiteral("start_day"), start.toString(Qt::ISODate));
    }
    if (blockDays > 0) {
        if (blockDays < 7 || blockDays > 365) {
            emit horizonWriteFinished(QStringLiteral("horizon"), false, tr("A block is 7 to 365 days."));
            return;
        }
        params.insert(QStringLiteral("block_days"), blockDays);
    }
    const QVariantMap current = m_horizon.value(QStringLiteral("horizon")).toMap();
    if (current.isEmpty() && !params.contains(QStringLiteral("start_day"))) {
        emit horizonWriteFinished(QStringLiteral("horizon"), false, tr("Enter the start day as YYYY-MM-DD."));
        return;
    }
    if (!current.isEmpty())
        params.insert(QStringLiteral("expected_version"), current.value(QStringLiteral("version")).toLongLong());
    m_client.mutateEntity(QStringLiteral("horizon.set"), params, horizonResponse(QStringLiteral("horizon")));
}

// `fields`: kind, length_days (empty or "open": open-ended), checkpoint_every
// (empty: the server's 100), outcome (one line, optional). Shared by join and
// edit; `edit` sends an empty outcome as null (clears it).
QString Backend::membershipParams(const QVariantMap &fields, bool edit, QJsonObject &params) const {
    const QString kind = fields.value(QStringLiteral("kind")).toString();
    if (!kKinds.contains(kind)) return tr("Pick a type: growth, maintenance, process or limit.");
    params.insert(QStringLiteral("kind"), kind);
    const QVariant length = fields.value(QStringLiteral("length_days"));
    const bool open = fields.value(QStringLiteral("open")).toBool() || length.toString().trimmed().isEmpty();
    if (open) {
        if (edit) params.insert(QStringLiteral("length_days"), QJsonValue::Null);
    } else if (const auto days = wholeNumber(length, 1, 36500)) {
        params.insert(QStringLiteral("length_days"), *days);
    } else {
        return tr("The length is 1 to 36500 days, or open-ended.");
    }
    const QVariant every = fields.value(QStringLiteral("checkpoint_every"));
    if (!every.toString().trimmed().isEmpty()) {
        const auto days = wholeNumber(every, 7, 36500);
        if (!days) return tr("Checkpoints come every 7 to 36500 days.");
        params.insert(QStringLiteral("checkpoint_every"), *days);
    }
    const QString outcome = fields.value(QStringLiteral("outcome")).toString().simplified();
    if (outcome.size() > 200) return tr("Keep the outcome to one line of 200 characters.");
    if (!outcome.isEmpty()) params.insert(QStringLiteral("outcome"), outcome);
    else if (edit) params.insert(QStringLiteral("outcome"), QJsonValue::Null);
    return {};
}

void Backend::joinHorizon(const QString &projectId, const QVariantMap &fields) {
    if (projectId.isEmpty()) return;
    QJsonObject params{{QStringLiteral("project_id"), projectId}};
    if (const QString invalid = membershipParams(fields, false, params); !invalid.isEmpty()) {
        emit horizonWriteFinished(QStringLiteral("membership"), false, invalid);
        return;
    }
    m_client.mutateEntity(QStringLiteral("project.join"), params, horizonResponse(QStringLiteral("membership")));
}

void Backend::editMembership(const QString &projectId, const QVariantMap &fields) {
    const QVariantMap member = membershipFor(projectId);
    if (member.isEmpty()) return;
    QJsonObject params{{QStringLiteral("id"), member.value(QStringLiteral("id")).toString()},
                       {QStringLiteral("expected_version"), member.value(QStringLiteral("version")).toLongLong()}};
    if (const QString invalid = membershipParams(fields, true, params); !invalid.isEmpty()) {
        emit horizonWriteFinished(QStringLiteral("membership"), false, invalid);
        return;
    }
    m_client.mutateEntity(QStringLiteral("project.membership_edit"), params,
                          horizonResponse(QStringLiteral("membership")));
}

void Backend::leaveHorizon(const QString &projectId) {
    const QVariantMap member = membershipFor(projectId);
    if (member.isEmpty()) return;
    m_client.mutateEntity(QStringLiteral("project.leave"),
                          {{QStringLiteral("id"), member.value(QStringLiteral("id")).toString()},
                           {QStringLiteral("expected_version"), member.value(QStringLiteral("version")).toLongLong()}},
                          horizonResponse(QStringLiteral("leave")));
}

void Backend::excuseDay(const QString &day, const QString &reason, const QString &note) {
    const QDate date = QDate::fromString(day, Qt::ISODate);
    if (!date.isValid() || !kReasons.contains(reason)) return;
    QJsonObject params{{QStringLiteral("day"), day}, {QStringLiteral("reason"), reason}};
    if (!note.trimmed().isEmpty()) params.insert(QStringLiteral("note"), note.trimmed());
    const QVariantMap excuse = dayExcuse();
    if (excuse.value(QStringLiteral("day")).toString() == day)
        params.insert(QStringLiteral("expected_version"), excuse.value(QStringLiteral("version")).toLongLong());
    m_client.mutateEntity(QStringLiteral("day.excuse"), params, horizonResponse(QStringLiteral("excuse")));
}

void Backend::unexcuseDay(const QString &day) {
    const QDate date = QDate::fromString(day, Qt::ISODate);
    if (!date.isValid()) return;
    QJsonObject params{{QStringLiteral("day"), day}};
    const QVariantMap excuse = dayExcuse();
    if (excuse.value(QStringLiteral("day")).toString() == day)
        params.insert(QStringLiteral("expected_version"), excuse.value(QStringLiteral("version")).toLongLong());
    m_client.mutateEntity(QStringLiteral("day.unexcuse"), params, horizonResponse(QStringLiteral("excuse")));
}
