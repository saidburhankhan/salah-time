// Horizon reports (report.day / week / month / block / horizon) and the
// checkpoint review (checkpoint.pending / reviews / review). Each report is
// kept with the period it was asked for, so a `changed` notification reloads
// the same periods. A report's `available` flag decides whether the app shows
// it at all; the server answers with data either way.
#include "backend.h"

#include <QJsonArray>
#include <QJsonObject>
#include <QRegularExpression>

#include <optional>

namespace {
const QStringList kReportKinds{QStringLiteral("day"), QStringLiteral("week"), QStringLiteral("month"),
                               QStringLiteral("block"), QStringLiteral("horizon")};
const QStringList kDecisions{QStringLiteral("keep"), QStringLiteral("adjust"), QStringLiteral("end"),
                             QStringLiteral("replace"), QStringLiteral("renew")};

// The params of one report for `period` ("" for the current one), or
// nothing when the period is malformed.
std::optional<QJsonObject> reportParams(const QString &kind, const QString &period) {
    const QString value = period.trimmed();
    if (value.isEmpty() || kind == QLatin1String("horizon")) return QJsonObject{};
    if (kind == QLatin1String("day") || kind == QLatin1String("week")) {
        const QDate date = QDate::fromString(value, Qt::ISODate);
        if (!date.isValid()) return std::nullopt;
        return QJsonObject{{kind, date.toString(Qt::ISODate)}};
    }
    if (kind == QLatin1String("month")) {
        static const QRegularExpression month(QStringLiteral("^\\d{4}-(0[1-9]|1[0-2])$"));
        if (!month.match(value).hasMatch()) return std::nullopt;
        return QJsonObject{{kind, value}};
    }
    bool ok = false;
    const int block = value.toInt(&ok);
    if (!ok || block < 1) return std::nullopt;
    return QJsonObject{{kind, block}};
}
} // namespace

void Backend::loadHorizonReports() {
    for (const QString &kind : kReportKinds) loadHorizonReport(kind, m_reportPeriods.value(kind));
}

void Backend::loadHorizonReport(const QString &kind, const QString &period) {
    if (!kReportKinds.contains(kind)) return;
    const auto params = reportParams(kind, period);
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
        QStringLiteral("horizon"), QStringLiteral("excused_days"), QStringLiteral("sessions"),
        QStringLiteral("goals"), QStringLiteral("items"), QStringLiteral("projects"), QStringLiteral("epics"),
        QStringLiteral("checkpoint_reviews"), QStringLiteral("metrics"), QStringLiteral("config")};
    bool touched = scopes.isEmpty();
    for (const QString &scope : wanted)
        if (scopes.contains(scope)) touched = true;
    if (!touched) return;
    if (m_reportsLoaded) loadHorizonReports();
    if (m_checkpointLoaded) loadCheckpointPending();
}

// `decisions`: [{membership_id, checkpoint, decision, note?, renew_length_days?
// (empty or renew_open: open-ended)}], one per due goal. Every goal must have
// a decision the pending view allows; the whole review is one write.
void Backend::saveCheckpointReview(const QVariantList &decisions, const QString &note, const QString &focusProjectId) {
    auto refuse = [this](const QString &message) { emit checkpointReviewFinished(false, message); };
    if (decisions.isEmpty()) return refuse(tr("Choose a decision for each goal."));
    QJsonArray rows;
    QSet<QString> seen;
    for (const QVariant &entry : decisions) {
        const QVariantMap row = entry.toMap();
        const QString id = row.value(QStringLiteral("membership_id")).toString();
        const QString decision = row.value(QStringLiteral("decision")).toString();
        bool ok = false;
        const int checkpoint = row.value(QStringLiteral("checkpoint")).toInt(&ok);
        if (id.isEmpty() || !ok || checkpoint < 1 || seen.contains(id)) return refuse(tr("Choose a decision for each goal."));
        if (!kDecisions.contains(decision)) return refuse(tr("Choose a decision for each goal."));
        seen.insert(id);
        QJsonObject out{{QStringLiteral("membership_id"), id}, {QStringLiteral("checkpoint"), checkpoint},
                        {QStringLiteral("decision"), decision}};
        const QString text = row.value(QStringLiteral("note")).toString().trimmed();
        if (!text.isEmpty()) out.insert(QStringLiteral("note"), text);
        if (decision == QLatin1String("renew")) {
            const QString length = row.value(QStringLiteral("renew_length_days")).toString().trimmed();
            if (row.value(QStringLiteral("renew_open")).toBool()) {
                out.insert(QStringLiteral("renew_open"), true);
            } else if (!length.isEmpty()) {
                const int days = length.toInt(&ok);
                if (!ok || days < 1 || days > 36500) return refuse(tr("The new length is 1 to 36500 days, or open-ended."));
                out.insert(QStringLiteral("renew_length_days"), days);
            }
        }
        rows.append(out);
    }
    QJsonObject params{{QStringLiteral("decisions"), rows}};
    const QString text = note.trimmed();
    if (text.size() > 5000) return refuse(tr("Keep the review note under 5000 characters."));
    if (!text.isEmpty()) params.insert(QStringLiteral("note"), text);
    if (!focusProjectId.isEmpty()) params.insert(QStringLiteral("focus_project_id"), focusProjectId);
    m_client.mutateEntity(QStringLiteral("checkpoint.review"), params, [this](const CoreClient::Result &result) {
        if (!result.ok) {
            fail(result.error.message);
            emit checkpointReviewFinished(false, result.error.message);
            loadCheckpointPending();
            return;
        }
        clearError();
        emit checkpointReviewFinished(true, QString());
        m_refreshPending = true;
        loadCheckpointPending();
        refreshHorizonViews({QStringLiteral("checkpoint_reviews")});
        if (m_reportsLoaded) loadHorizonReports();
    });
}
