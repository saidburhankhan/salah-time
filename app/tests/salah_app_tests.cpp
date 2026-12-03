#include <limits>
#include <QRegularExpression>
#include <QDir>
#include <cstring>
#include <memory>
#include <tuple>
#include <vector>
#include <QElapsedTimer>
#include <QFileInfo>
#include <QFile>
#include <QJsonArray>
#include <QJsonDocument>
#include <QJsonObject>
#include <QAbstractItemModelTester>
#include <QLocalServer>
#include <QLocalSocket>
#include <QSignalSpy>
#include <QTemporaryDir>
#include <QQmlComponent>
#include <QQmlContext>
#include <QQmlEngine>
#include <QQuickItem>
#include <QQuickStyle>
#include <QQuickWindow>
#include <QSet>
#include <QSettings>
#include <QtTest>
#include <sys/socket.h>
#include <sys/un.h>
#include <unistd.h>
#include "backend.h"
#include "client/coreclient.h"
#include "client/dto.h"
#include "models/statsseriesmodel.h"
#include "launch.h"
#include "theme.h"
#include "translator.h"
#include "tracking_fixture.h"

namespace {
class FakeDaemon : public QObject {
public:
    using Handler = std::function<void(const QJsonObject &, QLocalSocket *, FakeDaemon *)>;
    explicit FakeDaemon(const QString &path) : m_path(path) {
        QLocalServer::removeServer(path);
        m_server.listen(path);
        connect(&m_server, &QLocalServer::newConnection, this, [this] { onNewConnection(); });
    }
    ~FakeDaemon() override {
        const auto clients = m_clients;
        for (QLocalSocket *socket : clients) {
            socket->disconnect(this);
            socket->abort();
            delete socket;
        }
        m_clients.clear();
        m_buffers.clear();
        m_server.close();
        QLocalServer::removeServer(m_path);
    }
    bool ok() const { return m_server.isListening(); }
    void setHandler(Handler handler) { m_handler = std::move(handler); }
    void respond(QLocalSocket *socket, const QJsonObject &request, const QJsonValue &result) {
        write(socket, QJsonObject{{"jsonrpc", "2.0"}, {"id", request.value("id")}, {"result", result}});
    }
    void respondError(QLocalSocket *socket, const QJsonObject &request, int code, const QString &kind, const QString &message,
                      QJsonObject data = {}) {
        data.insert("kind", kind);
        data.insert("retryable", false);
        write(socket, QJsonObject{{"jsonrpc", "2.0"}, {"id", request.value("id")},
                                  {"error", QJsonObject{{"code", code}, {"message", message}, {"data", data}}}});
    }
    void notifyChanged(qint64 revision, const QStringList &scopes = {"items"}) {
        QJsonArray scopeArray;
        for (const QString &scope : scopes) scopeArray.append(scope);
        const QJsonObject frame{{"jsonrpc", "2.0"}, {"method", "changed"},
                                {"params", QJsonObject{{"revision", revision}, {"scopes", scopeArray}, {"actor", "test"}}}};
        const QByteArray line = QJsonDocument(frame).toJson(QJsonDocument::Compact) + '\n';
        for (QLocalSocket *socket : std::as_const(m_clients)) socket->write(line);
    }
    void notifyClock(const QString &day) {
        const QJsonObject frame{{"jsonrpc", "2.0"}, {"method", "clock.boundary"}, {"params", QJsonObject{{"day", day}}}};
        for (QLocalSocket *socket : std::as_const(m_clients)) write(socket, frame);
    }
    void dropClients() {
        const auto clients = m_clients;
        for (QLocalSocket *socket : clients) socket->disconnectFromServer();
    }
    QList<QJsonObject> requests;
    int hellos = 0;
    int subscribes = 0;
    QJsonObject helloResult{{"protocol", 1}, {"server", "salah test"},
                            {"capabilities", QJsonArray{"tracking.v1", "events.v1", "clock.v1"}}, {"revision", 100}};
    QJsonObject subscribeResult{{"revision", 100}};
private:
    void write(QLocalSocket *socket, const QJsonObject &object) {
        if (!socket) return;
        socket->write(QJsonDocument(object).toJson(QJsonDocument::Compact) + '\n');
        socket->flush();
    }
    void onNewConnection() {
        while (QLocalSocket *socket = m_server.nextPendingConnection()) {
            m_clients.append(socket);
            m_buffers.insert(socket, {});
            connect(socket, &QLocalSocket::readyRead, this, [this, socket] { onReadyRead(socket); });
            connect(socket, &QLocalSocket::disconnected, this, [this, socket] {
                m_clients.removeAll(socket);
                m_buffers.remove(socket);
                socket->deleteLater();
            });
        }
    }
    void onReadyRead(QLocalSocket *socket) {
        QByteArray &buffer = m_buffers[socket];
        buffer += socket->readAll();
        for (;;) {
            const int newline = buffer.indexOf('\n');
            if (newline < 0) break;
            const QByteArray line = buffer.left(newline);
            buffer.remove(0, newline + 1);
            if (line.trimmed().isEmpty()) continue;
            const QJsonObject request = QJsonDocument::fromJson(line).object();
            requests.append(request);
            const QString method = request.value("method").toString();
            if (method == "hello") {
                ++hellos;
                respond(socket, request, helloResult);
                continue;
            }
            if (method == "subscribe") {
                ++subscribes;
                respond(socket, request, subscribeResult);
                continue;
            }
            if (m_handler) m_handler(request, socket, this);
            else respond(socket, request, QJsonObject{});
        }
    }
    QLocalServer m_server;
    QString m_path;
    QList<QLocalSocket *> m_clients;
    QHash<QLocalSocket *, QByteArray> m_buffers;
    Handler m_handler;
};

// Fixtures for rendering the pages even when the sandbox cannot bind a socket.
class TrackingUiPreviewBackend : public Backend {
    Q_OBJECT
    Q_PROPERTY(bool offlineMode READ previewOfflineMode CONSTANT)
    Q_PROPERTY(QVariantList projects READ previewProjects NOTIFY settingsChanged)
    Q_PROPERTY(QVariantList tags READ previewTags NOTIFY tagsLoaded)
    Q_PROPERTY(QVariantList epics READ previewEpics CONSTANT)
    Q_PROPERTY(QVariantList metrics READ previewMetrics CONSTANT)
    Q_PROPERTY(QVariantList trackingItems MEMBER m_previewTasks CONSTANT)
    Q_PROPERTY(QVariantList reportItems READ previewReportItems NOTIFY reportItemsChanged)
    Q_PROPERTY(QVariantList backlogItems MEMBER m_previewBacklog CONSTANT)
    Q_PROPERTY(QVariantMap statsTable MEMBER m_previewStatsTable CONSTANT)
public:
    TrackingUiPreviewBackend(const QString &program, const QString &socketPath,
                             const QJsonArray &tasks, const QJsonArray &backlog,
                             const QJsonObject &statsTable = {})
        : Backend(nullptr, program, 3000, socketPath),
          m_previewTasks(tasks.toVariantList()), m_previewBacklog(backlog.toVariantList()),
          m_previewStatsTable(statsTable.toVariantMap()) {}
    bool previewOfflineMode() const { return false; }
    QVariantList projectCatalog = TrackingFixture::projects().toVariantList();
    QVariantList previewProjects() const { return projectCatalog; }
    QVariantList previewReportItems() const { return m_previewTasks.isEmpty() ? reportItems() : m_previewTasks; }
    QVariantList tagCatalog = TrackingFixture::tags().toVariantList();
    QVariantList previewTags() const { return tagCatalog; }
    QVariantList epicCatalog = TrackingFixture::epics().toVariantList();
    QVariantList previewEpics() const { return epicCatalog; }
    QVariantList previewMetrics() const { return TrackingFixture::metrics().toVariantList(); }
private:
    const QVariantList m_previewTasks;
    const QVariantList m_previewBacklog;
    const QVariantMap m_previewStatsTable;
};

class ReportsPreviewBackend : public TrackingUiPreviewBackend {
    Q_OBJECT
    Q_PROPERTY(QString todayDay READ trackingDate NOTIFY todayDayChanged)
    Q_PROPERTY(QVariantMap insights MEMBER report NOTIFY previewChanged)
    Q_PROPERTY(QVariantMap review MEMBER reviewData NOTIFY previewChanged)
    Q_PROPERTY(QVariantList sessionsList MEMBER previewSessions NOTIFY previewChanged)
    Q_PROPERTY(QVariantList epicSessions MEMBER previewEpicSessions NOTIFY previewChanged)
    Q_PROPERTY(QVariantList goals MEMBER goalRows NOTIFY previewChanged)
    Q_PROPERTY(QString goalHistoryId MEMBER historyId CONSTANT)
    Q_PROPERTY(QVariantList goalHistory MEMBER history CONSTANT)
    // One open-ended horizon "Goals" (h1) holding goalRows: the Horizons
    // page is the home of goals.
    Q_PROPERTY(QVariantList horizons READ previewHorizons NOTIFY previewChanged)
    Q_PROPERTY(QVariantMap horizonDetails READ previewHorizonDetails NOTIFY previewChanged)
public:
    using TrackingUiPreviewBackend::TrackingUiPreviewBackend;
    QVariantMap previewHorizon() const {
        return {{"id", "h1"}, {"name", "Goals"}, {"start_day", "2031-05-01"}, {"length_days", QVariant()},
                {"checkpoint_every", 100}, {"block_days", 100}, {"effective_block_days", 100}, {"day", 19}, {"block", 1},
                {"starts_in", QVariant()}, {"ends_on", QVariant()}, {"ended_on", QVariant()}, {"outcome", QVariant()},
                {"position", 0}, {"next_checkpoint", QVariant()}, {"checkpoints_due", 0}, {"version", 1},
                {"goal_count", goalRows.size()}, {"projects", QVariantList{}}};
    }
    QVariantList previewHorizons() const { return {previewHorizon()}; }
    QVariantMap previewHorizonDetails() const {
        return {{"h1", QVariantMap{{"horizon", previewHorizon()}, {"checkpoints", QVariantList{}}, {"due", QVariantList{}},
                                   {"goals", goalRows}}}};
    }
    QString date = "2031-05-19";
    QString trackingDate() const { return date; }
    QStringList reads;
    struct NoteSearch { int request; QString week; QString query; QString after; };
    QList<NoteSearch> noteSearches;
    bool hasRemoteNoteSearch = false;
    Q_INVOKABLE void searchReviewNotes(int request, const QString &week, const QString &query, const QString &after) {
        noteSearches.append({request, week, query, after});
        if (!hasRemoteNoteSearch)
            emit reviewNotesLoaded(request, {}, QStringLiteral("method not found"), true);
    }
    QString submittedWeek, submittedNote;
    Q_INVOKABLE void loadReview(const QString &week) { reads.append(week); }
    Q_INVOKABLE void saveReview(const QString &week, const QString &note) { submittedWeek = week; submittedNote = note; }
    QVariantMap report, reviewData;
    QVariantList goalRows, history, previewSessions, previewEpicSessions;
    QString historyId;
signals:
    void previewChanged();
};

}

class SalahAppTests : public QObject {
    Q_OBJECT
    static void write(const QString &path, const QByteArray &data) { QFile f(path); QVERIFY(f.open(QIODevice::WriteOnly)); QCOMPARE(f.write(data), data.size()); }
    static QJsonDocument readJson(const QString &path) { QFile f(path); if (!f.open(QIODevice::ReadOnly)) qFatal("fixture not readable"); return QJsonDocument::fromJson(f.readAll()); }
    static QByteArray fakeRpc(const QTemporaryDir &dir) {
        return "if [ \"$1\" = rpc ]; then\n"
               "  IFS= read -r hello && IFS= read -r request || exit 2\n"
               "  printf '%s\\n' \"$hello\" \"$request\" >> '" + dir.filePath("frames").toUtf8() + "'\n"
               "  printf '%s\\n' \"$request\" | jq -c 'if .params.id == \"conflicting-edit\" then "
               "{jsonrpc,id,error:{code:-32004,message:\"Session was changed\",data:{kind:\"conflict\"}}} else "
               "{jsonrpc,id,result:{revision:1,op_id:.params.op_id,"
               "changed:{items:(if .method==\"item.add\" then [{id:\"new-item\"}] else [] end),sessions:[],projects:[],tags:[],metrics:[],marks:[],deleted:[]}}} end'\n"
               "  exit 0\nfi\n";
    }
    static QList<QJsonObject> offlineRequests(const QTemporaryDir &dir) {
        QFile frames(dir.filePath("frames"));
        QList<QJsonObject> requests;
        if (frames.open(QIODevice::ReadOnly)) {
            while (!frames.atEnd()) {
                const auto frame = QJsonDocument::fromJson(frames.readLine()).object();
                if (frame.value("id").toInt() == 2) requests.append(frame);
            }
        }
        return requests;
    }
    static QString fake(QTemporaryDir &dir) {
        const QString path=dir.filePath("salah"), log=dir.filePath("args");
        QByteArray script = "#!/bin/sh\nprintf '%s\\n' \"$*\" >> '"+log.toUtf8()+"'\n";
        script += fakeRpc(dir);
        script += "rpc='" TEST_SOURCE_DIR "/../../crates/salah-cli/tests/fixtures/rpc/'\n"
                  "if [ \"$1 $2\" = \"item list\" ]; then jq -c .result \"${rpc}items_list.json\"; exit 0; fi\n"
                  "if [ \"$1\" = day ]; then jq -c .result \"${rpc}day_tracking.json\"; exit 0; fi\n"
                  "if [ \"$1\" = stats ]; then jq -c .result \"${rpc}stats.json\"; exit 0; fi\n";
        const QByteArray status = dir.filePath("status.json").toUtf8();
        script += "if [ \"$1\" = status ] && [ -f '" + status + "' ]; then cat '" + status + "'; exit 0; fi\n";
        script += R"SH(
if [ "$5" = "slow" ]; then sleep 2; printf '{}\n'; exit 0; fi
if [ "$1 $2" = "item done" ]; then sleep 1; printf '{}\n'; exit 0; fi
if [ "$1" = "day" ]; then
 printf '%s\n' '{"day":"2026-11-22","is_today":true,"now":{"block":"dhuhr","sleeping":false,"next":{"id":"asr","name":"Asr","time":"15:18","remaining_seconds":7200}},"prayers":[{"id":"fajr","name":"Fajr","time":"05:58","passed":true,"current":false,"marked":true},{"id":"dhuhr","name":"Dhuhr","time":"12:11","passed":false,"current":true,"marked":false},{"id":"asr","name":"Asr","time":"15:18","passed":false,"current":false,"marked":false},{"id":"maghrib","name":"Maghrib","time":"17:00","passed":false,"current":false,"marked":false},{"id":"isha","name":"Isha","time":"18:20","passed":false,"current":false,"marked":false}],"sunrise":"07:16","sleep":{"time":"23:00","passed":false},"night_start":"23:00","blocks":[{"start":"night","end":"fajr","items":[{"id":"n1","title":"Tahajjud","block":"night","repeat":"daily","weekdays":null,"measure":"check","target":null,"position":0,"state":"open","minutes":3,"count":0,"timer_started_at":"2026-11-22T08:00:00Z"}]},{"start":"fajr","end":"dhuhr","items":[{"id":"a1","title":"Read","block":"fajr","repeat":"daily","weekdays":null,"measure":"minutes","target":20,"position":0,"state":"done","minutes":15,"count":0,"timer_started_at":null}]},{"start":"dhuhr","end":"asr","items":[]},{"start":"asr","end":"maghrib","items":[]},{"start":"maghrib","end":"isha","items":[]},{"start":"isha","end":"sleep","items":[]}],"open":1}'
elif [ "$1" = "stats" ]; then
 printf '%s\n' '{"from":"2026-11-09","to":"2026-11-22","days":14,"items":[{"id":"a1","title":"Read","block":"fajr","repeat":"daily","weekdays":null,"measure":"minutes","target":20,"planned_days":14,"done_days":9,"minutes":180,"count":0,"series":[{"day":"2026-11-22","planned":true,"done":true,"minutes":25,"count":0}]}],"prayers":[{"prayer":"fajr","marked_days":10,"days":14}],"marked_total":10,"prayer_slots":70,"daily":[{"day":"2026-11-22","planned":1,"done":1,"minutes":25,"count":0,"prayers":4}],"totals":{"planned":14,"done":9,"minutes":180,"count":0,"prayers":10,"active_days":11}}'
elif [ "$1 $2" = "config show" ]; then printf '%s\n' '{"asr":"hanafi","auto_location":true,"last_location_provider":null,"last_location_sync":null,"latitude":41.2,"location":"Tashkent","longitude":69.2,"method":"uzbekistan","sleep_time":"23:00","timezone_offset":5}'
elif [ "$1 $2" = "item parse" ]; then printf '%s\n' '{"title":"Read","block":"isha","repeat":"daily","weekdays":null,"measure":"minutes","target":20}'
else printf '%s\n' '{}'; fi
)SH";
        write(path,script); QFile::setPermissions(path,QFile::ReadOwner|QFile::WriteOwner|QFile::ExeOwner); return path;
    }
    static QStringList logLines(QTemporaryDir &dir) { QFile f(dir.filePath("args")); if (!f.open(QIODevice::ReadOnly)) return {}; return QString::fromUtf8(f.readAll()).split('\n',Qt::SkipEmptyParts); }
    static QString fakeCore(QTemporaryDir &dir) {
        const QString path = dir.filePath("core-salah"), log = dir.filePath("core-args");
        QByteArray script = "#!/bin/sh\nfor arg in \"$@\"; do printf '<%s>' \"$arg\"; done >> '" + log.toUtf8() + "'\nprintf '\\n' >> '" + log.toUtf8() + "'\n";
        script += fakeRpc(dir);
        script += QByteArray(R"SH(
case "$*" in
  *2099-01-01*) sleep 1 ;;
  *malformed*) printf 'not-json\n'; exit 0 ;;
  *failure*) printf 'salah: requested failure\n' >&2; exit 7 ;;
esac
)SH") + "fixture='" TEST_SOURCE_DIR "/../../crates/salah-cli/tests/fixtures/rpc/'\n" + R"SH(
case "$1 $2" in
  'day --date') jq -c .result "${fixture}day_tracking.json" ;;
  'stats --days'|'stats --from') jq -c .result "${fixture}stats.json" ;;
  'config show') printf '%s\n' '{"asr":"hanafi","auto_location":true,"last_location_provider":null,"last_location_sync":null,"latitude":41.2,"location":"Tashkent","longitude":69.2,"method":"uzbekistan","sleep_time":"23:00","timezone_offset":5}' ;;
  *) printf '{"ok":true}\n' ;;
esac
)SH";
        write(path, script);
        QFile::setPermissions(path, QFile::ReadOwner | QFile::WriteOwner | QFile::ExeOwner);
        return path;
    }
    static QStringList coreLogLines(QTemporaryDir &dir) {
        QFile file(dir.filePath("core-args"));
        if (!file.open(QIODevice::ReadOnly)) return {};
        return QString::fromUtf8(file.readAll()).split('\n', Qt::SkipEmptyParts);
    }
    static bool hasLabelText(QObject *root, const QString &text) {
        for (QObject *object : root->findChildren<QObject *>())
            if (object->property("text").toString() == text) return true;
        return false;
    }
    static int timelineItem(DayTimelineModel *model, const QString &id) {
        for (int row = 0; row < model->rowCount(); ++row)
            if (model->data(model->index(row, 0), DayTimelineModel::RowKindRole).toString() == "item" &&
                model->data(model->index(row, 0), DayTimelineModel::ItemIdRole).toString() == id)
                return row;
        return -1;
    }
    static int timelineTitle(DayTimelineModel *model, const QString &title) {
        for (int row = 0; row < model->rowCount(); ++row)
            if (model->data(model->index(row, 0), DayTimelineModel::RowKindRole).toString() == "item" &&
                model->data(model->index(row, 0), DayTimelineModel::TitleRole).toString() == title)
                return row;
        return -1;
    }
    // A day with items in several blocks and one deliberately empty block, so
    // the drag tests exercise both in-block and cross-block drops.
    static QJsonObject dragDay() {
        QJsonObject day = fixture("day");
        QJsonArray blocks = day.value("blocks").toArray();
        for (int b = 0; b < blocks.size(); ++b) {
            QJsonObject block = blocks[b].toObject();
            if (block.value("start").toString() != "fajr") continue;
            QJsonArray items = block.value("items").toArray();
            if (items.isEmpty()) return day;
            QJsonObject second = items.first().toObject();
            second["id"] = "fajr-2";
            second["title"] = "Fajr second";
            second["position"] = 1;
            items.append(second);
            block["items"] = items;
            blocks[b] = block;
            break;
        }
        day["blocks"] = blocks;
        return day;
    }
    static QJsonObject movedDay(QJsonObject day, const QString &id, const QString &targetBlock, int index) {
        QJsonArray blocks = day.value("blocks").toArray();
        QJsonObject moving;
        for (int b = 0; b < blocks.size(); ++b) {
            QJsonObject block = blocks[b].toObject();
            QJsonArray rows = block.value("items").toArray();
            for (int i = 0; i < rows.size(); ++i) {
                if (rows[i].toObject().value("id").toString() != id) continue;
                moving = rows.takeAt(i).toObject(); block["items"] = rows; blocks[b] = block; break;
            }
        }
        if (moving.isEmpty()) return day;
        for (int b = 0; b < blocks.size(); ++b) {
            QJsonObject block = blocks[b].toObject();
            if (block.value("start").toString() != targetBlock) continue;
            QJsonArray rows = block.value("items").toArray();
            const int at = qBound(0, index, rows.size());
            moving["block"] = targetBlock; moving["position"] = at; rows.insert(at, moving);
            for (int i = 0; i < rows.size(); ++i) { QJsonObject row = rows[i].toObject(); row["position"] = i; rows[i] = row; }
            block["items"] = rows; blocks[b] = block; break;
        }
        day["blocks"] = blocks;
        return day;
    }
    static QJsonObject movedDay(QJsonObject day, const QJsonObject &params) {
        int index = params.value("index").toInt();
        const QString target = params.value("block").toString();
        const QString anchor = params.contains("after_id") ? params.value("after_id").toString()
                                                            : params.value("before_id").toString();
        if (!anchor.isEmpty()) {
            for (const QJsonValue &blockValue : day.value("blocks").toArray()) {
                const QJsonObject block = blockValue.toObject();
                if (block.value("start").toString() != target) continue;
                const QJsonArray rows = block.value("items").toArray();
                for (int i = 0; i < rows.size(); ++i)
                    if (rows[i].toObject().value("id").toString() == anchor)
                        index = i + (params.contains("after_id") ? 1 : 0);
            }
        }
        return movedDay(day, params.value("id").toString(), target, index);
    }
    static QQuickItem *timelineView(QObject *root) {
        for (QObject *object : root->findChildren<QObject *>()) {
            auto *item = qobject_cast<QQuickItem *>(object);
            if (item && QByteArray(item->metaObject()->className()).contains("QQuickListView"))
                return item;
        }
        return nullptr;
    }
    static void appendQuickItems(QQuickItem *parent, QList<QQuickItem *> &items) {
        for (QQuickItem *child : parent->childItems()) {
            items.append(child);
            appendQuickItems(child, items);
        }
    }
    static QList<QQuickItem *> quickDescendants(QQuickItem *root) {
        QList<QQuickItem *> items;
        appendQuickItems(root, items);
        return items;
    }
    static QQuickItem *rowDelegate(QQuickItem *list, int row) {
        auto *content = list->property("contentItem").value<QQuickItem *>();
        if (!content) return nullptr;
        for (QQuickItem *item : content->childItems())
            if (item->property("index").toInt() == row && item->property("rowKind").isValid())
                return item;
        return nullptr;
    }
    static QQuickItem *itemDelegate(QQuickItem *list, const QString &id) {
        auto *content = list->property("contentItem").value<QQuickItem *>();
        if (!content) return nullptr;
        for (QQuickItem *item : quickDescendants(content))
            if (item->property("itemId").toString() == id && item->property("rowIndex").isValid())
                return item;
        return nullptr;
    }
    static QQuickItem *dragHandle(QQuickItem *card) {
        for (QQuickItem *item : quickDescendants(card)) {
            if (item->property("text").toString() != QString::fromUtf8("⠿")) continue;
            for (QQuickItem *child : quickDescendants(item))
                if (child->property("pressed").isValid()) return child;
        }
        return nullptr;
    }
    static QPoint sceneCenter(QQuickItem *item, qreal yFraction = 0.5) {
        return item->mapToScene(QPointF(item->width() / 2, item->height() * yFraction)).toPoint();
    }
    static QStringList timelineKeys(DayTimelineModel *model) {
        QStringList keys;
        for (int row = 0; row < model->rowCount(); ++row) keys.append(model->keyAt(row));
        return keys;
    }
    static int rowForKey(DayTimelineModel *model, const QString &key) {
        for (int row = 0; row < model->rowCount(); ++row)
            if (model->keyAt(row) == key) return row;
        return -1;
    }
    static QJsonObject lastRequest(const FakeDaemon &daemon, const QString &method) {
        for (int i = daemon.requests.size() - 1; i >= 0; --i) {
            const QJsonObject &request = daemon.requests.at(i);
            if (request.value("method").toString() == method) return request;
        }
        return {};
    }
    static int requestCount(const FakeDaemon &daemon, const QString &method) {
        int count = 0;
        for (const QJsonObject &request : daemon.requests)
            if (request.value("method").toString() == method) ++count;
        return count;
    }
    // Showing/activating the window makes Main.qml reload the day. Let those
    // requests land before a drag starts, so a late rebuild cannot reorder the
    // list under the pointer.
    static void waitForBackendIdle(Backend &backend) {
        QTest::qWait(200);
        QTRY_VERIFY_WITH_TIMEOUT(!backend.busy(), 3000);
        QTest::qWait(100);
        QTRY_VERIFY_WITH_TIMEOUT(!backend.busy(), 3000);
    }
    static int prayerRow(PrayerModel *model, const QString &id) {
        for (int row = 0; row < model->rowCount(); ++row)
            if (model->data(model->index(row, 0), PrayerModel::PrayerIdRole).toString() == id) return row;
        return -1;
    }
    static QVariantMap itemEditMap(Backend &backend, const QString &id) {
        ItemDraft *draft = backend.itemForId(id);
        if (!draft) return {};
        QVariantMap item{{"id", draft->id()}, {"title", draft->title()}, {"block", draft->block()},
                         {"repeat", draft->repeat()}, {"weekdays", draft->weekdays()}};
        return item;
    }

    static QJsonObject fixture(const QString &name) {
        QString file = name;
        if (name == "day") file = "day_tracking";
        else if (name == "stats_days" || name == "stats_range") file = "stats";
        const QJsonObject envelope = readJson(QStringLiteral(TEST_SOURCE_DIR "/../../crates/salah-cli/tests/fixtures/rpc/") + file + ".json").object();
        return envelope.value("result").toObject();
    }
    static FakeDaemon::Handler readHandler(QJsonObject day) {
        return [day](const QJsonObject &request, QLocalSocket *socket, FakeDaemon *daemon) {
            const QString method = request.value("method").toString();
            if (method == "day.get") daemon->respond(socket, request, day);
            else if (method == "stats.get") daemon->respond(socket, request, QJsonValue(fixture("stats_days")));
            else if (method == "config.get") daemon->respond(socket, request, QJsonObject{{"sleep_time", "23:00"}, {"location", "Tashkent"}, {"latitude", 41.2}, {"longitude", 69.2}, {"timezone_offset", 5}, {"method", "uzbekistan"}, {"asr", "hanafi"}, {"auto_location", true}, {"last_location_provider", QJsonValue::Null}, {"last_location_sync", QJsonValue::Null}});
            else daemon->respond(socket, request, QJsonObject{});
        };
    }


    // A daemon serving the rich tracking fixture. Mutations are recorded in
    // FakeDaemon::requests and answered with an empty canonical result (or
    // the saved row for entity adds), so the app refetches.
    struct TrackingState {
        QJsonObject day;
        QJsonObject status;
        QJsonArray backlog;
        QJsonArray resources;
        QJsonArray goals;
        QJsonArray goalHistory;
        qint64 revision = 100;
    };
    static QJsonObject resourceRow(const QString &kind, const QString &id, const QJsonValue &item, const QJsonValue &epic,
                                   const QJsonValue &title, const QJsonValue &body, const QJsonValue &url,
                                   const QJsonValue &remind, bool done) {
        return QJsonObject{{"id", id}, {"kind", kind}, {"item_id", item.isUndefined() ? QJsonValue(QJsonValue::Null) : item},
                          {"epic_id", epic.isUndefined() ? QJsonValue(QJsonValue::Null) : epic},
                          {"title", title.isUndefined() ? QJsonValue(QJsonValue::Null) : title},
                          {"body", body.isUndefined() ? QJsonValue(QJsonValue::Null) : body},
                          {"url", url.isUndefined() ? QJsonValue(QJsonValue::Null) : url},
                          {"remind_at", remind.isUndefined() ? QJsonValue(QJsonValue::Null) : remind},
                          {"done", done}, {"position", 0}, {"version", 1}, {"created_at", "2031-05-14T04:30:00Z"},
                          {"updated_at", "2031-05-14T04:30:00Z"}, {"deleted_at", QJsonValue(QJsonValue::Null)}};
    }
    // The state colours of docs/design.md (GoalText.stateTint).
    static QColor stateTint(const QString &state) {
        if (state == "green") return QColor("#6c9a64");
        if (state == "yellow") return QColor("#c49a45");
        if (state == "red") return QColor("#b5574a");
        if (state == "over") return QColor("#6a8fb3");
        return QColor();
    }
    static QJsonObject rpcFixture(const QString &name) {
        return readJson(QStringLiteral(TEST_SOURCE_DIR "/../../crates/salah-cli/tests/fixtures/rpc/") + name + ".json").object();
    }
    static QJsonObject emptyChanged() {
        return QJsonObject{{"items", QJsonArray{}}, {"sessions", QJsonArray{}}, {"projects", QJsonArray{}},
                           {"epics", QJsonArray{}}, {"tags", QJsonArray{}}, {"metrics", QJsonArray{}}, {"marks", QJsonArray{}},
                           {"resources", QJsonArray{}}, {"goals", QJsonArray{}}, {"deleted", QJsonArray{}}};
    }
    static FakeDaemon::Handler trackingHandler(std::shared_ptr<TrackingState> state) {
        return [state](const QJsonObject &request, QLocalSocket *socket, FakeDaemon *server) {
            const QString method = request.value("method").toString();
            const QJsonObject params = request.value("params").toObject();
            if (method == "day.get") server->respond(socket, request, state->day);
            else if (method == "status.get") server->respond(socket, request, state->status);
            else if (method == "stats.get") {
                int days = params.value("days").toInt(28);
                if (params.contains("from"))
                    days = int(QDate::fromString(params.value("from").toString(), Qt::ISODate)
                                   .daysTo(QDate::fromString(params.value("to").toString(), Qt::ISODate))) + 1;
                const QString narrow = params.value("project_id").toString().isEmpty() ? params.value("item_id").toString()
                                                                                         : params.value("project_id").toString();
                server->respond(socket, request, TrackingFixture::stats(params.value("tag_id").toString(), narrow,
                                                                        days > 0 ? days : 28));
            }
            else if (method == "stats.series") {
                if (params.value("interval") == "week")
                    server->respond(socket, request, fixture("stats_series_split_item"));
                else
                    server->respond(socket, request, TrackingFixture::trendMonth(params.value("measures").toArray(),
                                                                                  params.value("split").toString()));
            }
            else if (method == "stats.table") {
                QJsonObject table = TrackingFixture::statsTable(params.value("group").toString("week"));
                table["filter"] = QJsonObject{{"tag_id", params.value("tag_id")}, {"project_id", params.value("project_id")},
                                              {"epic_id", params.value("epic_id")}, {"item_id", params.value("item_id")}};
                server->respond(socket, request, table);
            }
            else if (method == "sessions.list") {
                const bool filtered = params.contains("values") || params.contains("q") || params.contains("minutes_min");
                if (params.contains("before")) {
                    const QJsonObject older = TrackingFixture::listRow(
                        "l-6", "2031-05-09", "quran", "Read Quran", "quran", "2031-05-09T00:40:00Z", 20,
                        QJsonObject{{"focus", 3.0}}, "Juz 12 started");
                    server->respond(socket, request, QJsonObject{{"rows", QJsonArray{older}}, {"next", QJsonValue::Null}});
                } else {
                    QJsonObject list = TrackingFixture::sessionsList(filtered, !filtered);
                    if (params.contains("epic_id")) {
                        QJsonArray rows;
                        for (const QJsonValue &row : list.value("rows").toArray())
                            if (row.toObject().value("epic_id").toString() == params.value("epic_id").toString()) rows.append(row);
                        list = QJsonObject{{"rows", rows}, {"next", QJsonValue::Null}};
                    }
                    server->respond(socket, request, list);
                }
            }
            else if (method == "items.list") {
                QJsonArray rows;
                for (const QJsonValue &block : state->day.value("blocks").toArray())
                    for (const QJsonValue &value : block.toObject().value("items").toArray()) {
                        QJsonObject row = value.toObject();
                        row["project_id"] = row.take("project").toObject().value("id");
                        rows.append(row);
                    }
                for (const QJsonValue &row : state->backlog)
                    rows.append(row);
                server->respond(socket, request, rows);
            }
            else if (method == "config.get") server->respond(socket, request, QJsonObject{{"sleep_time", "23:00"}, {"location", "Tashkent"}, {"latitude", 41.2}, {"longitude", 69.2}, {"timezone_offset", 5}, {"method", "uzbekistan"}, {"method_name", "Muslim Board of Uzbekistan"}, {"asr", "hanafi"}, {"auto_location", true}, {"last_location_provider", QJsonValue::Null}, {"last_location_sync", QJsonValue::Null}});
            else if (method == "projects.list") server->respond(socket, request, TrackingFixture::projects());
            else if (method == "epics.list") {
                QJsonArray rows;
                for (const QJsonValue &row : TrackingFixture::epics())
                    if (!params.contains("project_id") || row.toObject().value("project_id") == params.value("project_id")) rows.append(row);
                server->respond(socket, request, rows);
            }
            else if (method == "backlog.list") {
                QJsonArray rows;
                const QString project = params.value("project_id").toString();
                const QString tag = params.value("tag_id").toString();
                for (const QJsonValue &row : state->backlog) {
                    const QJsonObject task = row.toObject();
                    const QString owner = task.value("project_id").toString();
                    const QJsonArray tags = task.value("tag_ids").toArray();
                    const bool matchesProject = project.isEmpty() || (project == "none" ? owner.isEmpty() : owner == project);
                    const bool matchesTag = tag.isEmpty() || (tag == "none" ? tags.isEmpty() : tags.contains(tag));
                    if (matchesProject && matchesTag)
                        rows.append(row);
                }
                server->respond(socket, request, rows);
            }
            else if (method == "resources.list") {
                QJsonArray rows;
                for (const QJsonValue &row : state->resources) {
                    const QJsonObject r = row.toObject();
                    if (params.contains("item_id") ? r.value("item_id") == params.value("item_id")
                                                   : r.value("epic_id") == params.value("epic_id"))
                        rows.append(row);
                }
                server->respond(socket, request, rows);
            }
            else if (method == "goals.list") server->respond(socket, request, state->goals);
            else if (method == "goals.history") server->respond(socket, request, state->goalHistory);
            else if (method == "tags.list") server->respond(socket, request, TrackingFixture::tags());
            else if (method == "metrics.list") server->respond(socket, request, TrackingFixture::metrics());
            else if (method == "item.preview") server->respond(socket, request, fixture("item_preview"));
            else if (params.contains("op_id")) {
                QJsonObject changed = emptyChanged();
                if (method == "item.add")
                    changed["items"] = QJsonArray{QJsonObject{{"id", "new-item"}}};
                else if (method == "project.add" || method == "project.edit")
                    changed["projects"] = QJsonArray{QJsonObject{{"id", params.value("id").toString("new-project")},
                                                                 {"name", params.value("name")}}};
                else if (method == "epic.add" || method == "epic.edit")
                    changed["epics"] = QJsonArray{QJsonObject{{"id", params.value("id").toString("new-epic")},
                                                              {"name", params.value("name")}}};
                else if (method == "resource.add")
                    changed["resources"] = QJsonArray{resourceRow(params.value("kind").toString(), "new-resource",
                                                                  params.value("item_id"), params.value("epic_id"),
                                                                  params.value("title"), params.value("body"),
                                                                  params.value("url"), params.value("remind_at"), false)};
                else if (method == "resource.edit") {
                    for (const QJsonValue &row : state->resources)
                        if (row.toObject().value("id") == params.value("id")) {
                            QJsonObject edited = row.toObject();
                            for (const QString &key : {"title", "body", "url", "remind_at", "done"})
                                if (params.contains(key)) edited[key] = params.value(key);
                            changed["resources"] = QJsonArray{edited};
                        }
                }
                else if (method == "resource.remove")
                    changed["deleted"] = QJsonArray{params.value("id")};
                else if (method == "goal.edit") {
                    for (int i = 0; i < state->goals.size(); ++i) {
                        auto row = state->goals.at(i).toObject();
                        if (row.value("id") != params.value("id")) continue;
                        // The whole tier; an omitted bound is none. Same id, version bumped.
                        row["floor"] = params.value("floor").isUndefined() ? QJsonValue() : params.value("floor");
                        row["target"] = params.value("target");
                        row["ceiling"] = params.value("ceiling").isUndefined() ? QJsonValue() : params.value("ceiling");
                        row["version"] = row.value("version").toInt() + 1;
                        state->goals[i] = row;
                        changed["goals"] = QJsonArray{row};
                        break;
                    }
                }
                else if (method == "goal.add" || method == "goal.end")
                    changed["goals"] = QJsonArray{QJsonObject{{"id", params.value("id").toString("new-goal")}}};
                else if (method == "goal.remove")
                    changed["deleted"] = QJsonArray{params.value("id")};
                else if (method == "epic.remove")
                    changed["deleted"] = QJsonArray{params.value("id")};
                else if (method == "tag.add" || method == "tag.edit")
                    changed["tags"] = QJsonArray{QJsonObject{{"id", params.value("id").toString("new-tag")}}};
                else if (method == "metric.add" || method == "metric.edit")
                    changed["metrics"] = QJsonArray{QJsonObject{{"id", params.value("id").toString("new-metric")}}};
                else if (method == "session.remove" || method == "tag.remove")
                    changed["deleted"] = QJsonArray{params.value("id")};
                server->respond(socket, request, QJsonObject{{"revision", ++state->revision},
                                                             {"op_id", params.value("op_id")},
                                                             {"changed", changed}});
            }
            else server->respond(socket, request, QJsonObject{});
        };
    }
    static std::shared_ptr<TrackingState> trackingState(bool withRunning = true) {
        auto state = std::make_shared<TrackingState>();
        state->day = TrackingFixture::day(fixture("day"), withRunning);
        state->status = TrackingFixture::status(fixture("status_running"), withRunning);
        return state;
    }
    // Saves a PNG of the window when SALAH_UI_SHOT_DIR is set; always checks
    // that the window renders.
    static void shotWindow(QQuickWindow *window, const QString &name) {
        QTest::qWait(250);
        const QImage image = window->grabWindow();
        QVERIFY2(!image.isNull(), qPrintable(name));
        const QString dir = qEnvironmentVariable("SALAH_UI_SHOT_DIR");
        if (dir.isEmpty()) return;
        QDir().mkpath(dir);
        QVERIFY2(image.save(dir + "/" + name), qPrintable(name));
    }
    static void trendsScreens(QQuickWindow *window, QObject *stats) {
        auto *chart = qobject_cast<QQuickItem *>(findByName(stats, "trendsChart"));
        auto *flick = stats->property("contentItem").value<QQuickItem *>();
        QVERIFY(chart && flick);
        auto click = [&](const QString &name) {
            QObject *button = findItemByName(chart, name);
            return button && QMetaObject::invokeMethod(button, "clicked");
        };
        auto placeChart = [&] {
            const qreal top = chart->mapToItem(flick, QPointF()).y();
            flick->setProperty("contentY", flick->property("contentY").toReal() + top - 10);
        };
        QVERIFY(click("trendsMeasure_focus"));
        QVERIFY(click("trendsMeasure_minutes"));
        QVERIFY(click("trendsSplit_item"));
        QTRY_COMPARE(chart->property("shown").toList().size(), 3);
        QCOMPARE(chart->property("periods").toList().size(), 28);
        QCOMPARE(chart->property("axes").toList().size(), 1);
        QTest::qWait(50);
        placeChart();
        shotWindow(window, "trends-focus-tasks.png");
        QVERIFY(click("trendsHide_1"));
        QCOMPARE(chart->property("shown").toList().size(), 2);
        QVERIFY(click("trendsLine_1"));

        QVERIFY(click("trendsSplit_"));
        QVERIFY(click("trendsMeasure_minutes"));
        QTRY_COMPARE(chart->property("axes").toList().size(), 2);
        placeChart();
        shotWindow(window, "trends-mixed-split.png");
        QVERIFY(click("trendsRelative"));
        QVERIFY(chart->property("normalized").toBool());
        auto *hover = qobject_cast<QQuickItem *>(findItemByName(chart, "trendsHover"));
        QVERIFY(hover);
        // The second period has Focus 3.2 and 32 minutes across two sessions.
        QTest::mouseMove(window, hover->mapToScene({hover->width() / 27, 95}).toPoint());
        QObject *tip = findByName(window, "statsTooltip");
        QVERIFY(tip);
        QTRY_VERIFY(tip->property("visible").toBool());
        const QString tooltip = tip->property("text").toString();
        QVERIFY2(tooltip.contains("32 min") && tooltip.contains("3.2"), qPrintable(tooltip));
        QCOMPARE(tooltip.count("2 sessions"), 2);
        shotWindow(window, "trends-mixed-relative.png");
        QTest::mouseMove(window, QPoint(10, 10));
        QVERIFY(click("chartTableButton"));
        const auto rows = chart->property("tableRows").toList();
        QCOMPARE(rows.size(), 28);
        QVERIFY(rows[5].toList().contains("—"));
        QVERIFY(rows[5].toList().contains("0 min"));
        QVERIFY(click("chartChartButton"));
        QVERIFY(click("trendsAxesView"));
        QVERIFY(click("trendsMeasure_focus"));
        flick->setProperty("contentY", 0);
    }
    static QObject *findItemByName(QObject *root, const QString &name) {
        auto *item = qobject_cast<QQuickItem *>(root);
        if (!item) return nullptr;
        for (QQuickItem *child : quickDescendants(item))
            if (child->objectName() == name) return child;
        return nullptr;
    }
    // Visual search: delegates of a Repeater are not QObject children of the
    // items above them, so findChildren cannot see them.
    static QList<QObject *> visualNamed(QQuickWindow *window, const QString &name) {
        QList<QObject *> found;
        for (QQuickItem *item : quickDescendants(window->contentItem()))
            if (item->objectName() == name) found.append(item);
        return found;
    }
    // The first visible item with this name (hidden pages keep their own copies).
    static QObject *firstShown(QQuickWindow *window, const QString &name) {
        for (QObject *object : visualNamed(window, name))
            if (auto *item = qobject_cast<QQuickItem *>(object); item && item->isVisible()) return object;
        return nullptr;
    }
    // The first visible item with this name inside `parent` (a delegate).
    static QObject *findChildShown(QObject *parent, const QString &name) {
        auto *item = qobject_cast<QQuickItem *>(parent);
        if (!item) return nullptr;
        for (QQuickItem *child : quickDescendants(item))
            if (child->objectName() == name && child->isVisible()) return child;
        return nullptr;
    }
    // Visible buttons with this role (docs/design.md) inside `parent`.
    static int shownWithRole(QObject *parent, const QString &role) {
        auto *item = qobject_cast<QQuickItem *>(parent);
        int count = 0;
        if (!item) return 0;
        for (QQuickItem *child : quickDescendants(item))
            if (child->isVisible() && child->property("role").toString() == role) ++count;
        return count;
    }
    static bool hasVisualText(QQuickWindow *window, const QString &text) {
        for (QQuickItem *item : quickDescendants(window->contentItem()))
            if (item->isVisible() && item->property("text").toString() == text) return true;
        return false;
    }
    static QObject *findByName(QObject *root, const QString &name) {
        for (QObject *object : root->findChildren<QObject *>())
            if (object->objectName() == name) return object;
        return nullptr;
    }
    static QString daemon_path(const QTemporaryDir &dir) { return dir.filePath("salah.sock"); }
    // Create a Unix socket inode with no listener: connecting to it is refused,
    // exactly like a daemon that exited without cleaning up its socket file.
    static bool createStaleSocket(const QString &path) {
        const int fd = ::socket(AF_UNIX, SOCK_STREAM, 0);
        if (fd < 0) return false;
        sockaddr_un address{};
        address.sun_family = AF_UNIX;
        const QByteArray encoded = QFile::encodeName(path);
        if (encoded.size() >= int(sizeof(address.sun_path))) { ::close(fd); return false; }
        std::memcpy(address.sun_path, encoded.constData(), size_t(encoded.size()) + 1);
        QLocalServer::removeServer(path);
        const bool bound = ::bind(fd, reinterpret_cast<sockaddr *>(&address), sizeof(address)) == 0;
        ::close(fd);
        return bound;
    }

    QTemporaryDir *m_runtime = nullptr;
    QTemporaryDir m_settingsDir;
    bool m_integrationEnvironment = false;

private slots:
    void initTestCase() {
        // The app runs with the Material style (main.cpp); render the same.
        QQuickStyle::setStyle("Material");
        // The opt-in integration tests below intentionally use the caller's
        // desktop environment; everything else runs in the sandbox set up in
        // init().
        // UI preferences (Statistics tab, table columns) never touch the
        // user's own settings file.
        QVERIFY(m_settingsDir.isValid());
        QSettings::setPath(QSettings::NativeFormat, QSettings::UserScope, m_settingsDir.path());
        QSettings::setPath(QSettings::IniFormat, QSettings::UserScope, m_settingsDir.path());
        m_integrationEnvironment = !qEnvironmentVariableIsEmpty("SALAH_PROTOCOL_SMOKE") ||
                                   !qEnvironmentVariableIsEmpty("SALAH_APP_SMOKE") ||
                                   !qEnvironmentVariableIsEmpty("A9_SCREENSHOT_DIR");
    }
    void init() {
        QSettings(QStringLiteral("salah"), QStringLiteral("salah-app")).clear();
        if (m_integrationEnvironment) return;
        delete m_runtime;
        m_runtime = new QTemporaryDir;
        QVERIFY(m_runtime->isValid());
        // Never inherit the desktop session's daemon socket or CLI binary.
        qputenv("XDG_RUNTIME_DIR", m_runtime->path().toUtf8());
        qunsetenv("SALAH_SOCKET");
        qputenv("SALAH_BIN", m_runtime->filePath("salah").toUtf8());
    }
    void cleanup() {
        delete m_runtime;
        m_runtime = nullptr;
    }

    void socketHandshakeSubscribesAndCorrelatesRequests() {
        QTemporaryDir dir; FakeDaemon daemon(dir.filePath("salah.sock")); if (!daemon.ok()) QSKIP("AF_UNIX unavailable in sandbox");
        daemon.setHandler(readHandler(fixture("day")));
        CoreClient client(nullptr, QString(), 2000, daemon_path(dir));
        QSignalSpy spy(&client, &CoreClient::requestFinished);
        QTRY_VERIFY_WITH_TIMEOUT(!client.offline(), 3000);
        CoreClient::Result dayResult, configResult;
        client.day(QDate(2026,11,22), [&](const CoreClient::Result &result) { dayResult = result; });
        client.configShow([&](const CoreClient::Result &result) { configResult = result; });
        QTRY_COMPARE_WITH_TIMEOUT(spy.size(), 2, 3000);
        QVERIFY2(dayResult.ok, qPrintable(dayResult.error.message)); QVERIFY(std::holds_alternative<Dto::DayPlan>(dayResult.value));
        QVERIFY(configResult.ok); QVERIFY(std::holds_alternative<Dto::Config>(configResult.value));
        QCOMPARE(daemon.hellos, 1); QCOMPARE(daemon.subscribes, 1);
        QCOMPARE(daemon.requests.at(0).value("method").toString(), QString("hello"));
        QCOMPARE(daemon.requests.at(0).value("params").toObject().value("protocol").toArray().first().toInt(), 1);
        QCOMPARE(daemon.requests.at(0).value("params").toObject().value("actor").toString(), QString("app"));
        QCOMPARE(daemon.requests.at(1).value("method").toString(), QString("subscribe"));
        QCOMPARE(daemon.requests.at(1).value("params").toObject().value("topics").toArray(),
                 (QJsonArray{"changes", "clock"}));
        QSet<qint64> ids;
        for (const QJsonObject &request : std::as_const(daemon.requests)) ids.insert(request.value("id").toVariant().toLongLong());
        QCOMPARE(ids.size(), daemon.requests.size());
    }
    void socketRequestTimesOut() {
        QTemporaryDir dir; FakeDaemon daemon(dir.filePath("salah.sock")); if (!daemon.ok()) QSKIP("AF_UNIX unavailable in sandbox");
        daemon.setHandler([](const QJsonObject &, QLocalSocket *, FakeDaemon *) {});
        CoreClient client(nullptr, QString(), 120, daemon_path(dir));
        QSignalSpy spy(&client, &CoreClient::requestFinished);
        CoreClient::Result result;
        QTRY_VERIFY_WITH_TIMEOUT(!client.offline(), 3000);
        client.parse("slow", [&](const CoreClient::Result &reply) { result = reply; });
        QTRY_COMPARE_WITH_TIMEOUT(spy.size(), 1, 3000);
        QVERIFY(!result.ok); QCOMPARE(result.error.kind, CoreClient::ErrorKind::Timeout);
        QVERIFY(result.error.message.contains("timed out"));
    }
    void socketReconnectsAfterDrop() {
        QTemporaryDir dir; FakeDaemon daemon(dir.filePath("salah.sock")); if (!daemon.ok()) QSKIP("AF_UNIX unavailable in sandbox");
        daemon.setHandler(readHandler(fixture("day")));
        CoreClient client(nullptr, QString(), 3000, daemon_path(dir));
        QSignalSpy spy(&client, &CoreClient::requestFinished);
        CoreClient::Result first;
        QTRY_VERIFY_WITH_TIMEOUT(!client.offline(), 3000);
        client.configShow([&](const CoreClient::Result &result) { first = result; });
        QTRY_COMPARE_WITH_TIMEOUT(spy.size(), 1, 3000); QVERIFY(first.ok);
        daemon.dropClients();
        QTest::qWait(200);
        CoreClient::Result second;
        client.configShow([&](const CoreClient::Result &result) { second = result; });
        QTRY_COMPARE_WITH_TIMEOUT(spy.size(), 2, 6000);
        QVERIFY(second.ok);
        QCOMPARE(daemon.hellos, 2); QCOMPARE(daemon.subscribes, 2);
    }
    void openReportsRefreshOnSameDayReconnect() {
        QTemporaryDir dir;
        FakeDaemon daemon(daemon_path(dir));
        if (!daemon.ok()) QSKIP("AF_UNIX unavailable in sandbox");
        auto state = goalsState();
        auto review = fixture("review_get");
        auto insights = fixture("insights");
        const auto tracking = goalsHorizonHandler(state);
        daemon.setHandler([&](const QJsonObject &request, QLocalSocket *socket, FakeDaemon *server) {
            const auto method = request.value("method").toString();
            if (method == "review.get") {
                auto row = review;
                row["week"] = request.value("params").toObject().value("week");
                server->respond(socket, request, row);
            } else if (method == "insights.get") {
                server->respond(socket, request, insights);
            } else {
                tracking(request, socket, server);
            }
        });
        Backend backend(nullptr, fake(dir), 3000, daemon_path(dir));
        backend.reload();
        waitForBackendIdle(backend);
        const auto today = backend.todayDay();
        Theme theme(dir.path());
        QQmlEngine engine;
        engine.rootContext()->setContextProperty("backend", &backend);
        engine.rootContext()->setContextProperty("theme", &theme);
        QQmlComponent component(&engine, QUrl("qrc:/qml/Main.qml"));
        QScopedPointer<QObject> root(component.create());
        QVERIFY2(root, qPrintable(component.errorString()));
        auto *window = qobject_cast<QQuickWindow *>(root.data());
        window->resize(1280, 1400);
        window->setProperty("page", 8);
        QTRY_VERIFY(firstShown(window, "reviewNote"));
        firstShown(window, "reviewNote")->setProperty("text", "Unsaved draft");
        waitForBackendIdle(backend);
        const QStringList catalogues{"items.list", "projects.list", "epics.list", "tags.list", "metrics.list", "goals.list"};
        QMap<QString, int> reads;
        for (const auto &method : catalogues) reads[method] = requestCount(daemon, method);
        review["note"] = "Written during disconnect";
        daemon.helloResult["revision"] = 201;
        daemon.dropClients();
        QTRY_COMPARE(backend.review().value("note").toString(), QString("Written during disconnect"));
        QCOMPARE(firstShown(window, "reviewNote")->property("text").toString(), QString("Unsaved draft"));
        for (const auto &method : catalogues) QTRY_VERIFY(requestCount(daemon, method) > reads.value(method));
        QCOMPARE(backend.todayDay(), today);

        window->setProperty("page", 7);
        QTRY_VERIFY(!backend.insights().isEmpty());
        waitForBackendIdle(backend);
        const int reports = requestCount(daemon, "insights.get");
        insights["by_hour"] = QJsonArray{};
        daemon.helloResult["revision"] = 202;
        daemon.dropClients();
        QTRY_VERIFY(requestCount(daemon, "insights.get") > reports);
        QTRY_VERIFY(backend.insights().value("by_hour").toList().isEmpty());
        QCOMPARE(backend.todayDay(), today);

        window->setProperty("page", 12);   // Horizons, the home of goals
        QTRY_VERIFY(firstShown(window, "goalMeter_g1"));
        backend.loadGoalHistory("g1");
        QTRY_COMPARE(backend.goalHistory().size(), 2);
        auto firstGoal = state->goals.first().toObject();
        firstGoal["target"] = 77.0;
        state->goals[0] = firstGoal;
        state->goalHistory.removeLast();
        daemon.helloResult["revision"] = 203;
        daemon.dropClients();
        QTRY_COMPARE(backend.goals().first().toMap().value("target").toDouble(), 77.0);
        QTRY_COMPARE(backend.goalHistory().size(), 1);
        QCOMPARE(backend.goalHistoryId(), QString("g1"));
        QCOMPARE(backend.todayDay(), today);
        QCOMPARE(daemon.hellos, 4);
    }

    void socketConflictReloadsAndShowsServerMessage() {
        QTemporaryDir dir; FakeDaemon daemon(dir.filePath("salah.sock")); if (!daemon.ok()) QSKIP("AF_UNIX unavailable in sandbox");
        QJsonObject day = fixture("day");
        QJsonArray blocks = day.value("blocks").toArray();
        for (int b = 0; b < blocks.size(); ++b) {
            QJsonObject block = blocks[b].toObject();
            QJsonArray items = block.value("items").toArray();
            for (int i = 0; i < items.size(); ++i) {
                QJsonObject item = items[i].toObject();
                if (item.value("id").toString() == "<id:4>") item["version"] = 7;
                items[i] = item;
            }
            block["items"] = items;
            blocks[b] = block;
        }
        day["blocks"] = blocks;
        auto reads = readHandler(day);
        int dayRequests = 0, editRequests = 0;
        QJsonObject editParams;
        daemon.setHandler([&, reads](const QJsonObject &request, QLocalSocket *socket, FakeDaemon *server) {
            if (request.value("method").toString() == "item.edit") {
                ++editRequests;
                editParams = request.value("params").toObject();
                server->respondError(socket, request, -32004, "conflict", "item \"<id:4>\" is at version 4, not 3");
                return;
            }
            if (request.value("method").toString() == "day.get") ++dayRequests;
            reads(request, socket, server);
        });
        Backend backend(nullptr, QString(), 3000, daemon_path(dir));
        QSignalSpy spy(&backend, &Backend::requestFinished);
        backend.reload(); QTRY_COMPARE_WITH_TIMEOUT(spy.size(), 4, 3000);
        const int row = timelineItem(backend.dayTimeline(), "<id:4>");
        QVERIFY(row >= 0);
        QVariantMap item = itemEditMap(backend, "<id:4>");
        item["title"] = "Changed";
        backend.saveItem(item);
        QTRY_VERIFY_WITH_TIMEOUT(editRequests == 1, 3000);
        QCOMPARE(editParams.value("expected_version").toInt(), 7);
        QTRY_VERIFY_WITH_TIMEOUT(backend.error().contains("version 4, not 3"), 3000);
        QTRY_VERIFY_WITH_TIMEOUT(dayRequests >= 2, 3000);
    }
    void changedNotificationReloadsOncePerRevision() {
        QTemporaryDir dir; FakeDaemon daemon(dir.filePath("salah.sock")); if (!daemon.ok()) QSKIP("AF_UNIX unavailable in sandbox");
        daemon.setHandler(readHandler(fixture("day")));
        Backend backend(nullptr, QString(), 3000, daemon_path(dir));
        QSignalSpy spy(&backend, &Backend::requestFinished);
        backend.reload(); QTRY_COMPARE_WITH_TIMEOUT(spy.size(), 4, 3000);
        auto dayRequests = [&] {
            int count = 0;
            for (const QJsonObject &request : std::as_const(daemon.requests))
                if (request.value("method").toString() == "day.get") ++count;
            return count;
        };
        const int base = dayRequests();
        daemon.notifyChanged(11);
        daemon.notifyChanged(11);
        QTRY_VERIFY_WITH_TIMEOUT(dayRequests() >= base + 1, 3000);
        QTest::qWait(300);
        QCOMPARE(dayRequests(), base + 1);
        daemon.notifyChanged(12);
        QTRY_COMPARE_WITH_TIMEOUT(dayRequests(), base + 2, 3000);
    }
    void socketMutationAppliesCanonicalRows() {
        QTemporaryDir dir; FakeDaemon daemon(dir.filePath("salah.sock")); if (!daemon.ok()) QSKIP("AF_UNIX unavailable in sandbox");
        QJsonObject currentDay = fixture("day");
        daemon.setHandler([currentDay](const QJsonObject &request, QLocalSocket *socket, FakeDaemon *server) mutable {
            const QString method = request.value("method").toString();
            if (request.value("method").toString() == "item.add") {
                const QJsonObject params = request.value("params").toObject();
                QJsonObject row = fixture("item_add").value("changed").toObject().value("items").toArray().first().toObject();
                row["id"] = "new-1"; row["title"] = params.value("title").toString(); row["version"] = 2;
                QJsonObject changed = fixture("item_add").value("changed").toObject();
                changed["items"] = QJsonArray{row};
                QJsonArray blocks = currentDay.value("blocks").toArray();
                for (int i = 0; i < blocks.size(); ++i) {
                    QJsonObject block = blocks[i].toObject();
                    if (block.value("start").toString() != "fajr") continue;
                    QJsonArray rows = block.value("items").toArray();
                    QJsonObject dayRow = rows.first().toObject();
                    dayRow["id"] = "new-1";
                    dayRow["title"] = params.value("title").toString();
                    dayRow["done"] = false;
                    dayRow["actual_minutes"] = 0;
                    dayRow["sessions"] = QJsonArray{};
                    dayRow["position"] = rows.size();
                    dayRow["version"] = 2;
                    rows.append(dayRow); block["items"] = rows; blocks[i] = block;
                    break;
                }
                currentDay["blocks"] = blocks;
                server->respond(socket, request, QJsonObject{{"revision", 101}, {"op_id", params.value("op_id")}, {"changed", changed}});
                return;
            }
            if (method == "day.get") server->respond(socket, request, currentDay);
            else if (method == "stats.get") server->respond(socket, request, fixture("stats"));
            else if (method == "config.get") server->respond(socket, request, QJsonObject{{"sleep_time", "23:00"}, {"location", "Tashkent"}, {"latitude", 41.2}, {"longitude", 69.2}, {"timezone_offset", 5}, {"method", "uzbekistan"}, {"asr", "hanafi"}, {"auto_location", true}, {"last_location_provider", QJsonValue::Null}, {"last_location_sync", QJsonValue::Null}});
            else server->respond(socket, request, QJsonObject{});
        });
        Backend backend(nullptr, QString(), 3000, daemon_path(dir));
        QSignalSpy spy(&backend, &Backend::requestFinished);
        backend.reload(); QTRY_COMPARE_WITH_TIMEOUT(spy.size(), 4, 3000);
        backend.addQuick("Canonical", "fajr");
        auto contains = [&](const QString &id) { return timelineItem(backend.dayTimeline(), id) >= 0; };
        QTRY_VERIFY_WITH_TIMEOUT(contains("new-1"), 3000);
        for (int row = 0; row < backend.dayTimeline()->rowCount(); ++row)
            QVERIFY(!backend.dayTimeline()->data(backend.dayTimeline()->index(row, 0),
                    DayTimelineModel::ItemIdRole).toString().startsWith("pending-"));
    }
    void missingSocketFallsBackToCliAndReportsOffline() {
        QTemporaryDir dir;
        const QString log = dir.filePath("cli-args");
        const QString script = dir.filePath("salah");
        const QString fixturePath = dir.filePath("config.json");
        write(fixturePath, R"JSON({"asr":"hanafi","auto_location":true,"last_location_provider":null,"last_location_sync":null,"latitude":41.2,"location":"Tashkent","longitude":69.2,"method":"uzbekistan","sleep_time":"23:00","timezone_offset":5})JSON");
        write(script, "#!/bin/sh\nprintf '%s\\n' \"$*\" >> '" + log.toUtf8() + "'\ncat '" + fixturePath.toUtf8() + "'\n");
        QFile::setPermissions(script, QFile::ReadOwner | QFile::WriteOwner | QFile::ExeOwner);
        CoreClient client(nullptr, script, 2000, dir.filePath("missing/salah.sock"));
        QSignalSpy spy(&client, &CoreClient::requestFinished);
        QTRY_VERIFY_WITH_TIMEOUT(client.offline(), 3000);
        CoreClient::Result result;
        client.configShow([&](const CoreClient::Result &reply) { result = reply; });
        QTRY_COMPARE_WITH_TIMEOUT(spy.size(), 1, 3000);
        QVERIFY(result.ok);
        QFile file(log); QVERIFY(file.open(QIODevice::ReadOnly));
        QCOMPARE(QString::fromUtf8(file.readAll()).trimmed(), QString("config show"));
        QVERIFY(client.offline());
    }

    void refusingSocketFallsBackToCliImmediately() {
        QTemporaryDir dir;
        const QString socket = dir.filePath("stale.sock");
        if (!createStaleSocket(socket)) QSKIP("AF_UNIX unavailable in sandbox");
        QVERIFY(QFileInfo::exists(socket));

        const QString log = dir.filePath("cli-args");
        const QString script = dir.filePath("salah");
        const QString fixturePath = dir.filePath("config.json");
        write(fixturePath, R"JSON({"asr":"hanafi","auto_location":true,"last_location_provider":null,"last_location_sync":null,"latitude":41.2,"location":"Tashkent","longitude":69.2,"method":"uzbekistan","sleep_time":"23:00","timezone_offset":5})JSON");
        write(script, "#!/bin/sh\nprintf '%s\\n' \"$*\" >> '" + log.toUtf8() + "'\ncat '" + fixturePath.toUtf8() + "'\n");
        QFile::setPermissions(script, QFile::ReadOwner | QFile::WriteOwner | QFile::ExeOwner);
        CoreClient client(nullptr, script, 2000, socket);
        QSignalSpy spy(&client, &CoreClient::requestFinished);
        CoreClient::Result result;
        QElapsedTimer elapsed;
        elapsed.start();
        client.configShow([&](const CoreClient::Result &reply) { result = reply; });
        QTRY_COMPARE_WITH_TIMEOUT(spy.size(), 1, 3000);
        QVERIFY2(result.ok, qPrintable(result.error.message));
        QVERIFY(client.offline());
        // No activation retry/delay when the socket refuses the connection.
        QVERIFY2(elapsed.elapsed() < 1000, qPrintable(QString::number(elapsed.elapsed())));
        QFile file(log); QVERIFY(file.open(QIODevice::ReadOnly));
        QCOMPARE(QString::fromUtf8(file.readAll()).trimmed(), QString("config show"));
    }

    void failedCliResultIsReportedWithoutCrashing() {
        QTemporaryDir dir;
        const QString script = dir.filePath("salah");
        write(script, "#!/bin/sh\nprintf 'salah: no item \\\"id-1\\\"\\n' >&2\nexit 7\n");
        QFile::setPermissions(script, QFile::ReadOwner | QFile::WriteOwner | QFile::ExeOwner);
        CoreClient client(nullptr, script, 2000, dir.filePath("missing.sock"));
        QSignalSpy spy(&client, &CoreClient::requestFinished);
        CoreClient::Result result;
        client.sessionStop("id-1", {}, {}, [&](const CoreClient::Result &reply) { result = reply; });
        QTRY_COMPARE_WITH_TIMEOUT(spy.size(), 1, 3000);
        QVERIFY(!result.ok);
        QCOMPARE(result.error.kind, CoreClient::ErrorKind::Exit);
        QCOMPARE(result.error.message, QString("no item \"id-1\""));
        QVERIFY(std::holds_alternative<std::monostate>(result.value));
    }

    void protocolSmoke() {
        if (qEnvironmentVariableIsEmpty("SALAH_PROTOCOL_SMOKE")) return;
        Backend backend;
        Theme theme;
        QSignalSpy spy(&backend, &Backend::requestFinished);
        backend.reload();
        QTRY_VERIFY_WITH_TIMEOUT(spy.size() >= 3, 8000);
        QVERIFY2(backend.error().isEmpty(), qPrintable(backend.error()));
        QVERIFY(!backend.offlineMode());
        QQmlEngine engine;
        engine.rootContext()->setContextProperty("backend", &backend);
        engine.rootContext()->setContextProperty("theme", &theme);
        QQmlComponent component(&engine, QUrl::fromLocalFile(QStringLiteral(TEST_SOURCE_DIR "/../src/qml/Main.qml")));
        QScopedPointer<QObject> root(component.create());
        QVERIFY2(root, qPrintable(component.errorString()));
        root->setProperty("visible", false);
        auto findItem = [&](const QString &title) { return timelineTitle(backend.dayTimeline(), title); };
        backend.addQuick("Smoke add", "fajr");
        auto canonical = [&](const QString &title) {
            const int row = findItem(title);
            if (row < 0) return false;
            const auto id = backend.dayTimeline()->data(backend.dayTimeline()->index(row, 0),
                                                        DayTimelineModel::ItemIdRole).toString();
            const bool pending = backend.dayTimeline()->data(backend.dayTimeline()->index(row, 0),
                                                             DayTimelineModel::PendingRole).toBool();
            return !id.startsWith("pending-") && !pending;
        };
        QTRY_VERIFY_WITH_TIMEOUT(canonical("Smoke add"), 8000);
        const int added = findItem("Smoke add");
        const QString id = backend.dayTimeline()->data(backend.dayTimeline()->index(added, 0),
                                                       DayTimelineModel::ItemIdRole).toString();
        backend.moveItem(id, "dhuhr", {}, {});
        QTRY_VERIFY_WITH_TIMEOUT([&] {
            const int row = timelineItem(backend.dayTimeline(), id);
            return row >= 0 && backend.dayTimeline()->data(backend.dayTimeline()->index(row, 0),
                    DayTimelineModel::BlockRole).toString() == "dhuhr";
        }(), 8000);
        auto started = [&] {
            const int row = findItem("Smoke add");
            return row >= 0 && !backend.dayTimeline()->data(backend.dayTimeline()->index(row, 0),
                    DayTimelineModel::TimerStartedAtRole).toString().isEmpty();
        };
        backend.toggleTimer(id, false);
        QTRY_VERIFY_WITH_TIMEOUT(started(), 8000);
        backend.toggleTimer(id, true);
        QTRY_VERIFY_WITH_TIMEOUT(!started(), 8000);
        const int prayer = prayerRow(backend.prayers(), "fajr");
        QVERIFY(prayer >= 0);
        bool marked = backend.prayers()->data(backend.prayers()->index(prayer, 0),
                                             PrayerModel::MarkedRole).toBool();
        backend.togglePrayer("fajr", marked);
        QTRY_VERIFY_WITH_TIMEOUT([&] {
            const int row = prayerRow(backend.prayers(), "fajr");
            return row >= 0 && backend.prayers()->data(backend.prayers()->index(row, 0),
                    PrayerModel::MarkedRole).toBool() != marked;
        }(), 8000);
        QProcess external;
        external.start(qEnvironmentVariable("SALAH_BIN", "salah"), {"item", "add", "--json", "--", "External smoke"});
        QVERIFY(external.waitForFinished(8000));
        QCOMPARE(external.exitCode(), 0);
        QTRY_VERIFY_WITH_TIMEOUT(findItem("External smoke") >= 0, 8000);
        QVERIFY2(backend.error().isEmpty(), qPrintable(backend.error()));
        root->setProperty("visible", false);
    }
    void decodersAcceptGoldenFixtures() {
        QVERIFY(Dto::decode<Dto::DayPlan>(fixture("day")));
        QVERIFY(Dto::decode<Dto::Stats>(fixture("stats")));
        QVERIFY(Dto::decode<Dto::ParseDraft>(fixture("item_parse")));
        for (const QString &name : {"item_add", "item_edit", "item_move", "item_remove",
                                    "session_start", "session_log", "session_stop", "prayer_mark",
                                    "project_add", "tag_add", "metric_add"})
            QVERIFY2(Dto::decode<Dto::MutationResult>(fixture(name)), qPrintable(name));
    }
    void decoderRejectsBadFieldsAndAllowsExtras() {
        QJsonObject day=fixture("day");
        day["future_v1_field"] = QJsonObject{{"anything",true}};
        QVERIFY(Dto::decode<Dto::DayPlan>(day));
        QJsonObject missing=day; missing.remove("blocks"); auto a=Dto::decode<Dto::DayPlan>(missing);
        QVERIFY(!a); QCOMPARE(a.error->formatted(),QString("day.blocks: missing required field"));
        QJsonObject mistyped=day; mistyped["open"]="zero"; auto b=Dto::decode<Dto::DayPlan>(mistyped);
        QVERIFY(!b); QCOMPARE(b.error->formatted(),QString("day.open: expected number"));
        QJsonArray blocks=day["blocks"].toArray(); int blockIndex = -1; QJsonObject block; QJsonArray items;
        for (int i = 0; i < blocks.size(); ++i) { block = blocks[i].toObject(); items = block["items"].toArray(); if (!items.isEmpty()) { blockIndex = i; break; } }
        QVERIFY(blockIndex >= 0); QJsonObject item=items[0].toObject(); item["done"]="future"; items[0]=item; block["items"]=items; blocks[blockIndex]=block; day["blocks"]=blocks;
        auto c=Dto::decode<Dto::DayPlan>(day); QVERIFY(!c);
        QCOMPARE(c.error->formatted(),QString("day.blocks[%1].items[0].done: expected boolean").arg(blockIndex));
    }
    void trackingSurfacesFollowCanonicalFixtures() {
        const QString rpc = QStringLiteral(TEST_SOURCE_DIR "/../../crates/salah-cli/tests/fixtures/rpc/");
        const QJsonObject invalid = readJson(rpc + "session_stop_invalid_value.json").object()
                                        .value("error").toObject().value("data").toObject();
        QCOMPARE(invalid.value("field").toString(), QString("values"));

        const QJsonArray projects = readJson(rpc + "projects_list.json").object().value("result").toArray();
        const QJsonObject binding = projects.first().toObject().value("metrics").toArray().first().toObject();
        QVERIFY(binding.value("metric").isObject());
        QVERIFY(binding.contains("required"));

        const QJsonObject stats = fixture("stats");
        QCOMPARE(stats.value("series").toArray().first().toObject().value("metric_id").toString(), QString("minutes"));
        QVERIFY(stats.value("projects").isArray());
        QVERIFY(stats.value("blocks").isArray());

        // The bar widget's own sources are checked by plugin/local.salah/tests;
        // the app suite does not pin the plugin's internals.

        QFile settings(QStringLiteral(TEST_SOURCE_DIR "/../src/backend.cpp"));
        QVERIFY(settings.open(QIODevice::ReadOnly));
        const QByteArray settingsSource = settings.readAll();
        QVERIFY(settingsSource.contains("void Backend::saveEntity"));
        QVERIFY(settingsSource.contains("QStringLiteral(\".edit\")"));
        QVERIFY(settingsSource.contains("QStringLiteral(\".add\")"));
    }
    void coreClientDecodesSessionStopMutation() {
        QTemporaryDir dir; const QString path=dir.filePath("salah");
        const QString fixture=QStringLiteral(TEST_SOURCE_DIR "/../../crates/salah-cli/tests/fixtures/rpc/session_stop.json");
        write(path,"#!/bin/sh\ncat >/dev/null\njq -c '{jsonrpc,id:2,result}' '"+fixture.toUtf8()+"'\n"); QFile::setPermissions(path,QFile::ReadOwner|QFile::WriteOwner|QFile::ExeOwner);
        CoreClient client(nullptr,path,2000,dir.filePath("missing.sock"));
        QSignalSpy spy(&client,&CoreClient::requestFinished); CoreClient::Result result;
        client.sessionStop("id-1",{}, {}, [&](const CoreClient::Result&r){result=r;}); QTRY_COMPARE(spy.size(),1);
        QVERIFY2(result.ok, qPrintable(result.error.message)); QVERIFY(std::holds_alternative<Dto::MutationResult>(result.value));
    }
    void coreClientBuildsEveryCommand() {
        QTemporaryDir dir; CoreClient client(nullptr, fakeCore(dir)); QSignalSpy spy(&client, &CoreClient::requestFinished);
        CoreClient::ItemFields add; add.title = "Title -- literal"; add.block = "asr"; add.repeat = "weekly";
        add.weekdays = {"mon", "wed"}; add.projectId = "project-1"; add.plannedMinutes = 30; add.hasPlannedMinutes = true; add.date = QDate(2026,11,23);
        CoreClient::ItemFields edit = add; edit.title = "New title"; edit.hasPlannedMinutes = false;
        client.day(QDate(2026,11,22), {}); client.stats(QDate(2026,11,1),QDate(2026,11,30),{});
        client.itemAdd(add); client.itemEdit("id-1",edit); client.itemRemove("id-old"); client.itemMove("id-1","isha",-2);
        client.sessionLog("id-1", {}, 15, {{"focus", 4}}, "Chapter finished", QDate(2026,11,23));
        client.sessionLog("id-1", "project-1");
        client.sessionStart({}, "project-1"); client.sessionStop("session-1");
        client.prayerMark("fajr",QDate(2026,11,22)); client.prayerUnmark("fajr",QDate(2026,11,22));
        client.parse("read -- carefully",{}); client.configShow({}); client.configSetSleepTime("22:45");
        client.sessionStop("session-2", QJsonObject{{"focus", 4}}, "Finished chapter", {}, true, 32);
        QTRY_COMPARE_WITH_TIMEOUT(spy.size(),16,5000);
        const QStringList lines = coreLogLines(dir);
        QCOMPARE(lines.size(), 16);
        QCOMPARE(lines.at(0),"<day><--date><2026-11-22><--json>");
        QCOMPARE(lines.at(1),"<stats><--from><2026-11-01><--to><2026-11-30><--json>");
        QCOMPARE(lines.at(12), "<item><parse><--json><--><read -- carefully>");
        QCOMPARE(lines.at(13), "<config><show>");
        const auto writes = offlineRequests(dir);
        QCOMPARE(writes.size(), 12);
        const QStringList expected{"item.add", "item.edit", "item.remove", "item.move", "session.log", "session.log",
                                   "session.start", "session.stop", "prayer.mark", "prayer.unmark", "config.set", "session.stop"};
        QSet<QString> ids;
        for (int i = 0; i < writes.size(); ++i) {
            QCOMPARE(writes[i].value("method").toString(), expected[i]);
            const auto id = writes[i].value("params").toObject().value("op_id").toString();
            QVERIFY(!id.isEmpty());
            QVERIFY(!ids.contains(id));
            ids.insert(id);
        }
        auto params = [&](int i) { return writes[i].value("params").toObject(); };
        QCOMPARE(params(0).value("title"), "Title -- literal");
        QCOMPARE(params(0).value("weekdays").toArray(), (QJsonArray{"mon", "wed"}));
        QCOMPARE(params(0).value("planned_minutes"), 30);
        QCOMPARE(params(1).value("planned_minutes"), QJsonValue(QJsonValue::Null));
        QCOMPARE(params(2).value("id"), "id-old");
        QCOMPARE(params(3).value("block"), "isha");
        QCOMPARE(params(4).value("item_id"), "id-1");
        QCOMPARE(params(4).value("minutes"), 15);
        QCOMPARE(params(4).value("date"), "2026-11-23");
        QCOMPARE(params(4).value("values").toObject().value("focus"), 4);
        QCOMPARE(params(4).value("note"), "Chapter finished");
        QVERIFY(!params(5).contains("minutes"));
        QCOMPARE(params(6).value("project_id"), "project-1");
        QCOMPARE(params(7).value("id"), "session-1");
        QCOMPARE(params(8).value("prayer"), "fajr");
        QCOMPARE(params(9).value("date"), "2026-11-22");
        QCOMPARE(params(10).value("sleep_time"), "22:45");
        QCOMPARE(params(11).value("minutes"), 32);
        QCOMPARE(params(11).value("done"), true);
        QCOMPARE(params(11).value("values").toObject().value("focus"), 4);
        QCOMPARE(params(11).value("note"), "Finished chapter");
    }
    void changedNotificationRefreshesTheVisibleReportAndPicker() {
        QTemporaryDir dir;
        FakeDaemon daemon(daemon_path(dir));
        if (!daemon.ok()) QSKIP("AF_UNIX unavailable in sandbox");
        auto state = trackingState();
        daemon.setHandler(trackingHandler(state));
        Backend backend(nullptr, QString(), 3000, daemon_path(dir));
        Theme theme(dir.path());
        QQmlEngine engine;
        engine.rootContext()->setContextProperty("backend", &backend);
        engine.rootContext()->setContextProperty("theme", &theme);
        QQmlComponent component(&engine, QUrl("qrc:/qml/Main.qml"));
        QScopedPointer<QObject> root(component.create());
        QVERIFY2(root, qPrintable(component.errorString()));
        backend.reload();
        waitForBackendIdle(backend);
        root->setProperty("page", 2);
        QObject *stats = findByName(root.data(), "statsScroll");
        QVERIFY(stats);
        QVERIFY(QMetaObject::invokeMethod(stats, "setFilter", Q_ARG(QVariant, "project"), Q_ARG(QVariant, "study")));
        auto invalidate = [&](int revision, const QString &method, const QString &field, const QString &id) {
            waitForBackendIdle(backend);
            const int reports = requestCount(daemon, method);
            const int lists = requestCount(daemon, "items.list");
            daemon.notifyChanged(revision, {"items", "sessions"});
            QTRY_VERIFY(requestCount(daemon, method) > reports);
            QTRY_VERIFY(requestCount(daemon, "items.list") > lists);
            waitForBackendIdle(backend);
            QCOMPARE(lastRequest(daemon, method).value("params").toObject().value(field).toString(), id);
        };
        invalidate(101, "stats.series", "project_id", "study");
        QVERIFY(QMetaObject::invokeMethod(stats, "setTab", Q_ARG(QVariant, "table")));
        invalidate(102, "stats.table", "project_id", "study");
        auto *table = findByName(root.data(), "generalTable");
        QVERIFY(table);
        QVERIFY(QMetaObject::invokeMethod(table, "setGroup", Q_ARG(QVariant, "project")));
        waitForBackendIdle(backend);
        QVERIFY(QMetaObject::invokeMethod(table, "setGroup", Q_ARG(QVariant, "epic")));
        // The project report is still on screen during the epic read.
        auto *action = findItemByName(table, "epicRowOpen");
        QVERIFY(action && !action->property("enabled").toBool());
        waitForBackendIdle(backend);
        QVERIFY(QMetaObject::invokeMethod(stats, "setTab", Q_ARG(QVariant, "notes")));
        invalidate(103, "sessions.list", "project_id", "study");

        QVERIFY(QMetaObject::invokeMethod(root.data(), "openEpic", Q_ARG(QVariant, "e-grammar")));
        waitForBackendIdle(backend);
        const int series = requestCount(daemon, "stats.series");
        invalidate(104, "sessions.list", "epic_id", "e-grammar");
        QVERIFY(requestCount(daemon, "stats.series") > series);
        QCOMPARE(lastRequest(daemon, "stats.series").value("params").toObject().value("epic_id"), "e-grammar");

        // An epic log uses the current tracking day even if Today is browsing history.
        state->day["day"] = "2031-05-13";
        state->day["is_today"] = false;
        backend.selectDay("2031-05-13");
        waitForBackendIdle(backend);
        QVERIFY(backend.selectedDay() != backend.todayDay());
        auto *epic = findByName(root.data(), "epicPage");
        auto *prompt = findByName(root.data(), "sessionPrompt");
        auto *minutes = findByName(root.data(), "sessionMinutesField");
        QVERIFY(epic && prompt && minutes);
        QVERIFY(QMetaObject::invokeMethod(epic, "logTime"));
        minutes->setProperty("text", "15");
        QVERIFY(QMetaObject::invokeMethod(prompt, "save", Q_ARG(QVariant, false), Q_ARG(QVariant, false)));
        QTRY_COMPARE(requestCount(daemon, "session.log"), 1);
        const auto log = lastRequest(daemon, "session.log").value("params").toObject();
        QCOMPARE(log.value("epic_id"), "e-grammar");
        QVERIFY(!log.contains("date"));
    }

    void countdownUsesDeadlineAndQuickAddShowsLiteralMarkup() {
        QTemporaryDir dir;
        Backend backend(nullptr, fake(dir));
        Theme theme(dir.path());
        QQmlEngine engine;
        engine.rootContext()->setContextProperty("backend", &backend);
        engine.rootContext()->setContextProperty("theme", &theme);
        QQmlComponent component(&engine, QUrl("qrc:/qml/Main.qml"));
        QScopedPointer<QObject> root(component.create());
        QVERIFY2(root, qPrintable(component.errorString()));
        waitForBackendIdle(backend);
        auto day = Dto::decode<Dto::DayPlan>(fixture("day"));
        QVERIFY(day && day.value->now);
        auto next = day.value->now->json.value("next").toObject();
        next["at"] = QDateTime::currentDateTimeUtc().addSecs(61).toString(Qt::ISODateWithMs);
        day.value->now->json["next"] = next;
        backend.nowState()->update(*day.value, QDateTime::currentMSecsSinceEpoch());
        root->setProperty("countdown", 400);
        QTRY_VERIFY_WITH_TIMEOUT(root->property("countdown").toInt() <= 61, 2500);
        QVERIFY(root->property("countdown").toInt() >= 57);
        auto *preview = findByName(root.data(), "quickPreview");
        QVERIFY(preview);
        Dto::ParseDraft draft;
        draft.title = "<b>Read</b>";
        backend.parseDraft()->update(draft);
        QCOMPARE(preview->property("textFormat").toInt(), int(Qt::PlainText));
        QVERIFY(preview->property("text").toString().contains("<b>Read</b>"));
    }

    void socketReadsCoalesceOnlyIdenticalParamsAndFinishEveryCaller() {
        QTemporaryDir dir;
        FakeDaemon daemon(daemon_path(dir));
        if (!daemon.ok()) QSKIP("AF_UNIX unavailable in sandbox");
        daemon.setHandler([](const QJsonObject &request, QLocalSocket *socket, FakeDaemon *server) {
            // Slow enough that the first read is still in flight when the
            // later calls are queued or coalesced.
            QTimer::singleShot(400, server, [=] { server->respond(socket, request, request.value("params")); });
        });
        CoreClient client(nullptr, QString(), 4000, daemon_path(dir));
        const QJsonObject a{{"measures", QJsonArray{"minutes"}}, {"epic_id", "a"}};
        QJsonObject b = a, explicitBounds = a;
        b["epic_id"] = "b";
        explicitBounds["values"] = QJsonObject{}; // Same CLI arguments, different RPC params.
        QList<QJsonObject> replies;
        auto call = [&](const QJsonObject &params) {
            client.statsSeries(params, [&](const CoreClient::Result &reply) {
                QVERIFY(reply.ok);
                replies.append(std::get<Dto::Json>(reply.value).json);
            });
        };
        call(a);
        QTRY_COMPARE(requestCount(daemon, "stats.series"), 1);
        call(b);
        call(a);
        call(explicitBounds);
        QTRY_COMPARE(replies.size(), 4);
        QCOMPARE(replies, (QList<QJsonObject>{a, a, b, explicitBounds}));
        QCOMPARE(requestCount(daemon, "stats.series"), 3);
    }

    void sessionEditorCorrelatesRepliesAndKeepsExplicitClears() {
        QTemporaryDir dir;
        Backend backend(nullptr, fake(dir));
        Theme theme(dir.path());
        QQmlEngine engine;
        engine.rootContext()->setContextProperty("backend", &backend);
        engine.rootContext()->setContextProperty("theme", &theme);
        QQmlComponent component(&engine, QUrl("qrc:/qml/Main.qml"));
        QScopedPointer<QObject> root(component.create());
        QVERIFY2(root, qPrintable(component.errorString()));
        QObject *notes = findByName(root.data(), "notesList");
        QObject *prompt = findByName(root.data(), "sessionPrompt");
        QObject *note = findByName(root.data(), "sessionNoteField");
        QVERIFY(notes && prompt && note);
        auto submit = [&](const QString &id, int version) {
            QVariantMap row{{"id", id}, {"minutes", 15}, {"values", QVariantMap{{"focus", 3}}},
                            {"version", version}, {"note", "old"}};
            QVERIFY(QMetaObject::invokeMethod(notes, "openSession", Q_ARG(QVariant, row)));
            note->setProperty("text", "");
            prompt->setProperty("values", QVariantMap{});
            QVERIFY(QMetaObject::invokeMethod(prompt, "save", Q_ARG(QVariant, false), Q_ARG(QVariant, false)));
        };
        submit("first", 7);
        const QString first = prompt->property("operation").toString();
        QVERIFY(!first.isEmpty());
        root->setProperty("sessionPromptVisible", false);
        submit("conflicting-edit", 4);
        const QString second = prompt->property("operation").toString();
        QVERIFY(!second.isEmpty() && first != second);
        QTRY_COMPARE(prompt->property("serverError").toString(), "Session was changed");
        QVERIFY(root->property("sessionPromptVisible").toBool());
        QVERIFY(!prompt->property("waiting").toBool());
        const auto writes = offlineRequests(dir);
        QCOMPARE(writes.size(), 2);
        const auto params = writes.last().value("params").toObject();
        QCOMPARE(params.value("op_id"), second);
        QCOMPARE(params.value("expected_version"), 4);
        QCOMPARE(params.value("values"), QJsonValue(QJsonObject{}));
        QCOMPARE(params.value("note"), QJsonValue(QJsonValue::Null));
    }

    void alreadyTickedCompletesPromptWithoutWriting() {
        QTemporaryDir dir;
        Backend backend(nullptr, fake(dir));
        backend.reload();
        waitForBackendIdle(backend);
        QSignalSpy finished(&backend, &Backend::sessionWriteFinished);
        backend.tickItem("<id:5>", {}, {}, "skip");
        backend.tickItem("<id:5>", {{"focus", 2}}, "unsaved note", "done");
        QCOMPARE(finished.size(), 2);
        QCOMPARE(finished[0].at(0).toBool(), true);
        QCOMPARE(finished[0].at(2).toString(), "skip");
        QCOMPARE(finished[1].at(0).toBool(), false);
        QVERIFY(finished[1].at(1).toString().contains("not saved"));
        QCOMPARE(finished[1].at(2).toString(), "done");
        QVERIFY(offlineRequests(dir).isEmpty());
    }

    void filteredChartsUseWeightedTotalsAndClearOnReadFailure() {
        QTemporaryDir dir;
        fake(dir);
        QJsonObject stats = fixture("stats");
        auto totals = stats.value("totals").toObject();
        totals["avg_focus"] = 4.6;
        stats["totals"] = totals;
        QJsonArray points{QJsonObject{{"day", "2031-05-13"}, {"value", 1}},
                          QJsonObject{{"day", "2031-05-14"}, {"value", 5}}};
        QJsonObject series{{"metric_id", "focus"}, {"name", "Focus"}, {"rollup", "avg"}, {"points", points}};
        auto custom = series;
        custom["metric_id"] = "clarity";
        stats["series"] = QJsonArray{series, custom};
        write(dir.filePath("report.json"), QJsonDocument(stats).toJson());
        const auto script = dir.filePath("report-cli");
        write(script, "#!/bin/sh\ncd '" + dir.path().toUtf8() + "'\n" + R"SH(
if [ "$1" = stats ]; then
    printf '%s\n' "$*" >> report-args
    case "$*" in
        *broken*) exit 1 ;;
        "stats table"*) echo '{"totals":{"values":{"clarity":2.4}}}' ;;
        *) cat report.json ;;
    esac
else
    exec ./salah "$@"
fi
)SH");
        QFile::setPermissions(script, QFile::ReadOwner | QFile::WriteOwner | QFile::ExeOwner);
        Backend backend(nullptr, script);
        Theme theme(dir.path());
        QQmlEngine engine;
        engine.rootContext()->setContextProperty("backend", &backend);
        engine.rootContext()->setContextProperty("theme", &theme);
        QQmlComponent component(&engine, QUrl("qrc:/qml/Main.qml"));
        QScopedPointer<QObject> root(component.create());
        QVERIFY2(root, qPrintable(component.errorString()));
        const QVariantMap filter{{"days", 7}, {"project_id", "none"}, {"epic_id", "none"},
            {"minutes_min", 10}, {"values", QVariantMap{{"focus", QVariantMap{{"min", 2}, {"max", 5}}}}}};
        backend.loadStatsQuery(filter);
        waitForBackendIdle(backend);
        auto *window = qobject_cast<QQuickWindow *>(root.data());
        auto focus = visualNamed(window, "metricChart_focus").value(0);
        auto clarity = visualNamed(window, "metricChart_clarity").value(0);
        QVERIFY(focus && clarity);
        QCOMPARE(focus->property("summary").toDouble(), 4.6);
        QCOMPARE(clarity->property("summary").toDouble(), 2.4);
        QFile args(dir.filePath("report-args"));
        QVERIFY(args.open(QIODevice::ReadOnly));
        const auto output = args.readAll();
        QVERIFY(output.contains("stats --days 7 --project none --epic none --min-minutes 10 --max focus=5 --min focus=2 --json"));
        QVERIFY(output.contains("stats table --days 7 --project none --epic none --min-minutes 10 --max focus=5 --min focus=2"));
        backend.loadStatsQuery({{"project_id", "broken"}});
        waitForBackendIdle(backend);
        QVERIFY(!backend.error().isEmpty());
        QVERIFY(backend.statsData().isEmpty());
    }

    void taskSearchIncludesUnassignedWorkBeyondFirstPage() {
        QTemporaryDir dir;
        const auto cli = fake(dir);
        const auto script = dir.filePath("items-cli");
        QJsonArray tasks;
        for (int n = 1; n <= 31; ++n)
            tasks.append(QJsonObject{{"id", QString::number(n)}, {"title", QString("Read chapter %1").arg(n)},
                                     {"project_id", n == 31 ? QJsonValue("book") : QJsonValue(QJsonValue::Null)}});
        write(dir.filePath("items.json"), QJsonDocument(tasks).toJson());
        write(script, "#!/bin/sh\nif [ \"$1 $2\" = 'item list' ]; then cat '" + dir.filePath("items.json").toUtf8()
              + "'; else exec '" + cli.toUtf8() + "' \"$@\"; fi\n");
        QFile::setPermissions(script, QFile::ReadOwner | QFile::WriteOwner | QFile::ExeOwner);
        Backend backend(nullptr, script);
        Theme theme(dir.path());
        QQmlEngine engine;
        engine.rootContext()->setContextProperty("backend", &backend);
        engine.rootContext()->setContextProperty("theme", &theme);
        QQmlComponent component(&engine, QUrl("qrc:/qml/Main.qml"));
        QScopedPointer<QObject> root(component.create());
        QVERIFY2(root, qPrintable(component.errorString()));
        root->setProperty("page", 2);
        QVERIFY(QMetaObject::invokeMethod(root.data(), "loadStatistics"));
        waitForBackendIdle(backend);
        QObject *stats = findByName(root.data(), "statsScroll");
        QObject *bar = stats->property("filterBar").value<QObject *>();
        QVERIFY(bar);
        auto *none = findByName(bar, "statsProject_none");
        QVERIFY(none && QMetaObject::invokeMethod(none, "clicked"));
        QCOMPARE(bar->property("taskChoices").toList().size(), 30);
        auto *search = findByName(bar, "statsTaskSearch");
        QVERIFY(search);
        search->setProperty("text", "CHAPTER 30");
        QVERIFY(QMetaObject::invokeMethod(search, "textEdited"));
        QCOMPARE(bar->property("matchingTasks").toList().size(), 1);
        auto *last = findItemByName(bar, "statsTask_30");
        QVERIFY(last && QMetaObject::invokeMethod(last, "clicked"));
        QVariant query;
        QVERIFY(QMetaObject::invokeMethod(bar, "query", Q_RETURN_ARG(QVariant, query)));
        QCOMPARE(query.toMap().value("project_id").toString(), "none");
        QCOMPARE(query.toMap().value("item_id").toString(), "30");
    }

    void coreClientQueueCoalescingAndOrdering() {
        QTemporaryDir dir; CoreClient client(nullptr,fakeCore(dir),3000); QSignalSpy spy(&client,&CoreClient::requestFinished);
        int callbacks = 0;
        const auto callback = [&callbacks](const CoreClient::Result &result){ QVERIFY(result.ok); ++callbacks; };
        client.day(QDate(2099,1,1),callback); client.day(QDate(2099,1,1),callback);
        client.statsDays(7,callback); client.day(QDate(2099,1,1),callback);
        QTRY_COMPARE_WITH_TIMEOUT(spy.size(),2,5000);
        QCOMPARE(callbacks,4);
        QCOMPARE(coreLogLines(dir),QStringList({"<day><--date><2099-01-01><--json>","<stats><--days><7><--json>"}));
    }
    void coreClientTypedErrorsAndTimeoutKill() {
        QTemporaryDir dir; CoreClient client(nullptr,fakeCore(dir),100); QSignalSpy spy(&client,&CoreClient::requestFinished);
        QList<CoreClient::Result> results;
        client.parse("failure",[&](const CoreClient::Result &r){results<<r;});
        client.parse("malformed",[&](const CoreClient::Result &r){results<<r;});
        client.day(QDate(2099,1,1),[&](const CoreClient::Result &r){results<<r;});
        client.configShow([&](const CoreClient::Result &r){results<<r;});
        QTRY_COMPARE_WITH_TIMEOUT(spy.size(),4,5000);
        QCOMPARE(results.at(0).error.kind,CoreClient::ErrorKind::Exit); QCOMPARE(results.at(0).error.message,QString("requested failure"));
        QCOMPARE(results.at(1).error.kind,CoreClient::ErrorKind::Decode); QVERIFY(results.at(1).error.message.contains("invalid JSON"));
        QCOMPARE(results.at(2).error.kind,CoreClient::ErrorKind::Timeout); QVERIFY(results.at(2).error.message.contains("timed out"));
        QVERIFY(results.at(3).ok);
    }
    void realCliScreenshots() {
        const QString outputDir=qEnvironmentVariable("A9_SCREENSHOT_DIR");
        if(outputDir.isEmpty()) return;
        QDir().mkpath(outputDir);
        Backend backend(nullptr,qEnvironmentVariable("SALAH_BIN")); Theme theme;
        QSignalSpy spy(&backend,&Backend::requestFinished); backend.reload(); QTRY_COMPARE_WITH_TIMEOUT(spy.size(),4,5000);
        QQmlEngine engine; engine.rootContext()->setContextProperty("backend",&backend); engine.rootContext()->setContextProperty("theme",&theme);
        QQmlComponent component(&engine,QUrl::fromLocalFile(QStringLiteral(TEST_SOURCE_DIR "/../src/qml/Main.qml")));
        QScopedPointer<QObject> root(component.create()); QVERIFY2(root,qPrintable(component.errorString()));
        auto *window=qobject_cast<QQuickWindow *>(root.data()); QVERIFY(window); window->setWidth(1440);window->setHeight(900);window->show();QTest::qWait(250);
        auto shot=[&](const QString &name){QTest::qWait(200);QImage image=window->grabWindow();QVERIFY2(!image.isNull(),qPrintable(name));QVERIFY(image.save(outputDir+"/"+name));};
        shot("a9-today.png");
        root->setProperty("page",2);root->setProperty("statsMode","week");root->setProperty("statsAnchor",QDateTime(QDate(2026,11,22),QTime()));
        QVERIFY(QMetaObject::invokeMethod(root.data(),"loadStatistics"));QTRY_VERIFY_WITH_TIMEOUT(!backend.busy(),5000);shot("a9-week.png");
        root->setProperty("statsMode","month");root->setProperty("statsAnchor",QDateTime(QDate(2026,11,22),QTime()));
        QVERIFY(QMetaObject::invokeMethod(root.data(),"loadStatistics"));QTRY_VERIFY_WITH_TIMEOUT(!backend.busy(),5000);
        auto *scroll=root->findChild<QObject *>("statsScroll");QVERIFY(scroll);for(QObject *child:scroll->findChildren<QObject *>())if(child->property("contentY").isValid()){child->setProperty("contentY",240);break;}shot("a9-month.png");
        for(QObject *child:scroll->findChildren<QObject *>())if(child->property("contentY").isValid()){child->setProperty("contentY",0);break;}
        root->setProperty("statsTableVisible",true);shot("a9-table.png");
        root->setProperty("statsTableVisible",false);QTest::qWait(150);
        // Month chart plot spans x=298..1396. Day 17 is column index 16.
        QTest::mouseMove(window,QPoint(902,450));auto *tooltip=root->findChild<QObject *>("statsTooltip");QVERIFY(tooltip);QTRY_VERIFY_WITH_TIMEOUT(tooltip->property("visible").toBool(),1000);QCOMPARE(tooltip->property("text").toString(),QString("Tue 17 Nov · 2 / 2 done · 105 min · 9 counts · 3 prayers"));shot("a9-tooltip.png");
        window->hide();
    }
    void isolatedRealCliSmoke() {
        if (qEnvironmentVariableIsEmpty("SALAH_APP_SMOKE")) return;
        Backend backend(nullptr,qEnvironmentVariable("SALAH_BIN")); Theme theme;
        QSignalSpy spy(&backend,&Backend::requestFinished); backend.reload(); QTRY_COMPARE_WITH_TIMEOUT(spy.size(),4,5000);
        QVERIFY2(backend.error().isEmpty(),qPrintable(backend.error()));
        QQmlEngine engine; engine.rootContext()->setContextProperty("backend",&backend); engine.rootContext()->setContextProperty("theme",&theme);
        QQmlComponent component(&engine,QUrl::fromLocalFile(QStringLiteral(TEST_SOURCE_DIR "/../src/qml/Main.qml")));
        QScopedPointer<QObject> root(component.create()); QVERIFY2(root,qPrintable(component.errorString())); root->setProperty("visible",false);
        root->setProperty("page",2); root->setProperty("statsMode","week");
        QVERIFY(QMetaObject::invokeMethod(root.data(),"loadStatistics")); QTRY_VERIFY_WITH_TIMEOUT(!backend.busy(),5000);
        QVERIFY2(backend.error().isEmpty(),qPrintable(backend.error())); QVERIFY(backend.statsItems()->rowCount() > 0);
    }
    static QJsonObject routineActivityPage(bool older) {
        QJsonArray rows = fixture("routines_activity").value("rows").toArray();
        // Map the golden task ID to the weekly task used by the app tests.
        for (qsizetype i = 0; i < rows.size(); ++i) {
            auto row = rows.at(i).toObject();
            row["item_id"] = "weekly";
            rows[i] = row;
        }
        if (older) {
            rows.removeFirst();
            return {{"rows", rows}, {"next", QJsonValue::Null}};
        }
        return {{"rows", QJsonArray{rows.first()}}, {"next", QStringLiteral(R"(["2031-05-14","weekly"])")}};
    }

    void routineActivityUsesPagedRpc() {
        QTemporaryDir dir;
        FakeDaemon daemon(daemon_path(dir));
        if (!daemon.ok()) QSKIP("AF_UNIX unavailable in sandbox");
        auto weekly = rpcFixture("items_list").value("result").toArray().first().toObject();
        weekly["id"] = "weekly";
        weekly["repeat"] = "weekly";
        const auto reads = readHandler(fixture("day"));
        daemon.setHandler([weekly, reads](const QJsonObject &request, QLocalSocket *socket, FakeDaemon *server) {
            const QString method = request.value("method").toString();
            if (method == "items.list")
                server->respond(socket, request, QJsonArray{weekly});
            else if (method == "routines.activity")
                server->respond(socket, request, routineActivityPage(request.value("params").toObject().contains("before")));
            else
                reads(request, socket, server);
        });
        Backend backend(nullptr, fake(dir), 3000, daemon_path(dir));
        backend.reload();
        waitForBackendIdle(backend);
        backend.setRoutinesOpen(true);
        auto *model = backend.routines();
        const auto index = model->index(0, 0);
        QTRY_COMPARE(model->data(index, RoutinesModel::MinutesRole).toLongLong(), 37);
        QCOMPARE(model->data(index, RoutinesModel::DoneDaysRole).toInt(), 2);
        QCOMPARE(requestCount(daemon, "sessions.list"), 0);
        QCOMPARE(lastRequest(daemon, "items.list").value("params").toObject(),
                 (QJsonObject{{"include_ended", true}, {"include_paused", true}}));
        QList<QJsonObject> pages;
        for (const auto &request : daemon.requests)
            if (request.value("method") == "routines.activity")
                pages.append(request.value("params").toObject());
        const QJsonObject range{{"from", "2031-05-01"}, {"to", "2031-05-14"}, {"limit", 500}};
        auto continuation = range;
        continuation["before"] = routineActivityPage(false).value("next");
        QCOMPARE(pages, (QList<QJsonObject>{range, continuation}));
    }

    void projectArchiveRpcRefreshesDependentViews() {
        QTemporaryDir dir;
        FakeDaemon daemon(daemon_path(dir));
        if (!daemon.ok()) QSKIP("AF_UNIX unavailable in sandbox");
        const QString projectId("<id:1>");
        auto project = TrackingFixture::projects().at(1).toObject();
        project["id"] = projectId;
        project["archived"] = false;
        project["version"] = 5;
        const auto items = rpcFixture("items_list_paused").value("result").toArray();
        const auto epics = rpcFixture("epics_list_paused").value("result").toArray();
        const auto goals = rpcFixture("goals_list_paused").value("result").toArray();
        const auto history = rpcFixture("goals_history_paused").value("result").toArray();
        const auto preview = fixture("project_pause_preview");
        const auto reads = trackingHandler(trackingState(false));
        bool archived = false;
        qint64 revision = 100;
        daemon.setHandler([&](const QJsonObject &request, QLocalSocket *socket, FakeDaemon *server) {
            const auto method = request.value("method").toString();
            const auto params = request.value("params").toObject();
            if (method == "project.pause_preview") server->respond(socket, request, preview);
            else if (method == "project.edit") {
                archived = params.value("archived").toBool();
                project["archived"] = archived;
                project["version"] = project.value("version").toInt() + 1;
                auto changed = emptyChanged();
                changed["projects"] = QJsonArray{project};
                server->respond(socket, request, QJsonObject{{"op_id", params.value("op_id")},
                                                             {"revision", ++revision}, {"changed", changed}});
            } else if (method == "projects.list") server->respond(socket, request, QJsonArray{project});
            else if (method == "epics.list") server->respond(socket, request, epics);
            else if (method == "goals.list") server->respond(socket, request, goals);
            else if (method == "goals.history") server->respond(socket, request, history);
            else if (method == "items.list") {
                QJsonArray rows;
                if (!archived || params.value("include_paused").toBool()) {
                    for (const auto &value : items) {
                        auto row = value.toObject();
                        row["paused"] = archived;
                        rows.append(row);
                    }
                }
                server->respond(socket, request, rows);
            } else if (method == "routines.activity")
                server->respond(socket, request, fixture("routines_activity"));
            else
                reads(request, socket, server);
        });

        Backend backend(nullptr, fake(dir), 3000, daemon_path(dir));
        QSignalSpy reviewed(&backend, &Backend::reviewsInvalidated);
        QSignalSpy reports(&backend, &Backend::reportsInvalidated);
        QSignalSpy previewLoaded(&backend, &Backend::projectPausePreviewLoaded);
        QSignalSpy saved(&backend, &Backend::projectArchiveFinished);
        backend.loadProjectPausePreview(42, projectId);
        QTRY_COMPARE(previewLoaded.size(), 1);
        QCOMPARE(previewLoaded.first().at(0).toInt(), 42);
        QCOMPARE(previewLoaded.first().at(1).toMap(), preview.toVariantMap());
        QCOMPARE(lastRequest(daemon, "project.pause_preview").value("params").toObject(),
                 (QJsonObject{{"id", projectId}}));
        QVERIFY(lastRequest(daemon, "project.edit").isEmpty());

        backend.loadSettings();
        backend.setRoutinesOpen(true);
        QTRY_COMPARE(backend.routines()->rowCount(), 1);
        backend.setProjectArchived(projectId, true, 5);
        QTRY_COMPARE(saved.size(), 1);
        QVERIFY(saved.first().at(2).toBool());
        auto patch = lastRequest(daemon, "project.edit").value("params").toObject();
        QVERIFY(!patch.take("op_id").toString().isEmpty());
        QCOMPARE(patch, (QJsonObject{{"id", projectId}, {"archived", true}, {"expected_version", 5}}));
        QVERIFY(reviewed.size() > 0);
        QVERIFY(reports.size() > 0);
        QTRY_COMPARE(backend.pausedRoutines()->rowCount(), 1);
        QCOMPARE(backend.routines()->rowCount(), 0);
        QVERIFY(backend.trackingItems().isEmpty());

        backend.loadReportItems();
        QTRY_COMPARE(backend.reportItems().size(), items.size());
        QCOMPARE(lastRequest(daemon, "items.list").value("params").toObject(),
                 (QJsonObject{{"include_ended", true}, {"include_paused", true}}));
        QCOMPARE(lastRequest(daemon, "epics.list").value("params").toObject(),
                 (QJsonObject{{"include_paused", true}}));
        QVERIFY(backend.epics().first().toMap().value("paused").toBool());
        QCOMPARE(backend.goals(), goals.toVariantList());
        backend.loadGoalHistory("<id:4>");
        QTRY_COMPARE(backend.goalHistory(), history.toVariantList());
        backend.setProjectArchived(projectId, false, 6);
        QTRY_COMPARE(saved.size(), 2);
        QVERIFY(saved.last().at(2).toBool());
        QCOMPARE(lastRequest(daemon, "project.edit").value("params").toObject().value("archived"), QJsonValue(false));
        QTRY_COMPARE(backend.routines()->rowCount(), 1);
        QCOMPARE(backend.pausedRoutines()->rowCount(), 0);
        QVERIFY(!backend.projects().first().toMap().value("archived").toBool());
        QVERIFY2(backend.error().isEmpty(), qPrintable(backend.error()));
    }

    void projectPauseUiAndReportScreens() {
        QTemporaryDir dir;
        fake(dir);
        auto saveJson = [&](const QString &name, const auto &data) {
            write(dir.filePath(name + ".json"), QJsonDocument(data).toJson());
        };
        const QString program = dir.filePath("project-cli");
        write(program, R"SH(#!/bin/sh
cd "$(dirname "$0")"
case "$1 $2" in
  "project list") cat projects.json ;;
  "epic list") printf '%s\n' "$*" >> catalogue-args; cat epics.json ;;
  "project pause-preview") printf '%s\n' "$*" >> catalogue-args; cat preview.json ;;
  "item list")
    printf '%s\n' "$*" >> catalogue-args
    if [ "$4" = "--include-paused" ]; then cat items.json; else printf '[]\n'; fi ;;
  "routines activity") cat activity.json ;;
  "stats series") cat series.json ;;
  "rpc ")
    read -r hello && read -r request || exit 2
    printf '%s\n' "$request" >> frames
    printf '%s\n' "$request" | jq -c '{jsonrpc,id,result:{op_id:.params.op_id,revision:1,
        changed:{items:[],sessions:[],projects:[],tags:[],metrics:[],marks:[],deleted:[]}}}' ;;
  *) exec ./salah "$@" ;;
esac
)SH");
        QFile::setPermissions(program, QFile::ReadOwner | QFile::WriteOwner | QFile::ExeOwner);
        auto preview = fixture("project_pause_preview");
        preview["goals"] = 2;
        saveJson("preview", preview);
        saveJson("series", TrackingFixture::trendMonth({"minutes"}, false));
        const auto items = rpcFixture("items_list_paused").value("result").toArray();
        saveJson("items", items);
        auto activity = fixture("routines_activity");
        auto activityRows = activity.value("rows").toArray();
        for (qsizetype i = 0; i < activityRows.size(); ++i) {
            auto row = activityRows[i].toObject();
            row["item_id"] = "<id:3>";
            activityRows[i] = row;
        }
        activity["rows"] = activityRows;
        saveJson("activity", activity);

        ReportsPreviewBackend backend(program, daemon_path(dir), {}, {});
        auto project = TrackingFixture::projects().at(1).toObject().toVariantMap();
        project["id"] = "<id:1>";
        project["name"] = "Study";
        project["archived"] = false;
        project["version"] = 5;
        backend.projectCatalog = {project};
        saveJson("projects", QJsonArray{QJsonObject::fromVariantMap(project)});
        saveJson("epics", rpcFixture("epics_list_paused").value("result").toArray());
        backend.epicCatalog = rpcFixture("epics_list_paused").value("result").toArray().toVariantList();
        const auto pausedGoals = rpcFixture("goals_list_paused").value("result").toArray().toVariantList();
        auto activeGoals = pausedGoals;
        for (auto &value : activeGoals) {
            auto row = value.toMap();
            row["paused"] = false;
            row["paused_project"] = QVariant();
            value = row;
        }
        const QString fractionGoalId = activeGoals.first().toMap().value("id").toString();
        backend.goalRows = activeGoals;
        backend.history = rpcFixture("goals_history_paused").value("result").toArray().toVariantList();
        {
            // A period that counted something else: its own Counts text, no client fallback.
            auto row = backend.history.first().toMap();
            row["scope"] = QVariantMap{{"include", QVariantList{}}, {"exclude", QVariantList{}}, {"all_work", true}};
            row["counts_text"] = "Counts: Fajr then";
            backend.history[0] = row;
        }
        backend.historyId = "<id:4>";
        backend.report = fixture("insights").toVariantMap();
        auto plan = backend.report.value("on_plan").toList();
        auto partlyScored = plan.first().toMap();
        partlyScored["name"] = "Daily";
        partlyScored["scored_minutes"] = 20;
        partlyScored["planned_block"] = QVariant();
        partlyScored["planned_blocks"] = QVariantList{"fajr", "asr"};
        plan[0] = partlyScored;
        auto paused = partlyScored;
        paused["item_id"] = "<id:4>";
        paused["name"] = "Wednesday";
        paused["scored_minutes"] = 0;
        paused["on_plan_minutes"] = 0;
        plan.append(paused);
        backend.report["on_plan"] = plan;
        backend.reviewData = fixture("review_get").toVariantMap();
        auto summary = backend.reviewData.value("summary").toMap();
        summary["by_project"] = QVariantList{QVariantMap{{"id", "<id:1>"}, {"name", "Study"}, {"minutes", 30}}};
        summary["by_epic"] = QVariantList{QVariantMap{{"id", "<id:2>"}, {"name", "Course"}, {"minutes", 30}}};
        summary["sessions_with_notes_count"] = 48;
        backend.reviewData["summary"] = summary;
        backend.hasRemoteNoteSearch = true;
        QObject::connect(&backend, &Backend::projectArchiveFinished, &backend,
                         [&](const QString &, bool archived, bool ok, const QString &) {
            if (!ok) return;
            project["archived"] = archived;
            project["version"] = project.value("version").toInt() + 1;
            backend.projectCatalog = {project};
            saveJson("projects", QJsonArray{QJsonObject::fromVariantMap(project)});
            backend.goalRows = archived ? pausedGoals : activeGoals;
            emit backend.settingsChanged();
            emit backend.previewChanged();
            auto updated = items;
            for (qsizetype i = 0; i < updated.size(); ++i) {
                auto row = updated[i].toObject();
                row["paused"] = archived;
                updated[i] = row;
            }
            saveJson("items", updated);
        });
        backend.reload();
        waitForBackendIdle(backend);
        Theme theme(dir.path());
        QQmlEngine engine;
        engine.rootContext()->setContextProperty("backend", &backend);
        engine.rootContext()->setContextProperty("theme", &theme);
        QQmlComponent component(&engine, QUrl("qrc:/qml/Main.qml"));
        QScopedPointer<QObject> root(component.create());
        QVERIFY2(root, qPrintable(component.errorString()));
        auto *window = qobject_cast<QQuickWindow *>(root.data());
        QVERIFY(window);
        window->resize(1280, 960);
        auto click = [&](const QString &name) {
            QObject *control = firstShown(window, name);
            return control && control->property("enabled").toBool() && QMetaObject::invokeMethod(control, "clicked");
        };

        QVERIFY(QMetaObject::invokeMethod(window, "openSettings", Q_ARG(QVariant, QVariant("projects"))));
        auto *settings = firstShown(window, "projectsSettings");
        QVERIFY(settings);
        QVERIFY(QMetaObject::invokeMethod(settings, "startEdit", Q_ARG(QVariant, QVariant(project))));
        QVERIFY(click("projectArchiveAction"));
        auto *confirm = firstShown(window, "projectArchiveConfirm");
        QVERIFY(confirm);
        QVERIFY(!confirm->property("enabled").toBool());
        QTRY_VERIFY(confirm->property("enabled").toBool());
        QVERIFY(hasVisualText(window, "Pauses 2 goals, 1 routine and 3 open tasks."));
        QVERIFY(hasVisualText(window, "Past work stays in Statistics."));
        QVERIFY(offlineRequests(dir).isEmpty());
        shotWindow(window, "project-archive-confirm.png");
        QVERIFY(click("projectArchiveConfirm"));
        QTRY_COMPARE(firstShown(window, "projectArchiveAction")->property("text").toString(), QString("Resume"));
        QTRY_VERIFY(!firstShown(window, "projectArchiveConfirm"));
        QVERIFY(click("showArchivedProjects"));
        shotWindow(window, "project-resume.png");

        // The goals, now on their horizon's card (Edit lists them with history).
        QVERIFY(QMetaObject::invokeMethod(window, "showPage", Q_ARG(QVariant, QVariant("horizons"))));
        QTRY_VERIFY(firstShown(window, "horizonEdit_h1"));
        QVERIFY(click("horizonEdit_h1"));
        QTRY_VERIFY(hasVisualText(window, "Paused this period · Study"));
        QVERIFY(hasVisualText(window, "Met in 2 of 2 periods"));
        QVERIFY(hasVisualText(window, "Counts: Fajr then"));
        {
            auto *goalRow = firstShown(window, "goalRow_" + fractionGoalId);
            auto *bar = qobject_cast<QQuickItem *>(findChildShown(goalRow, "goalBar"));
            QVERIFY(bar);
            // The fill is whatever fraction the row received (the editor reads its own goal source).
            const qreal sent = goalRow->property("goal").toMap().value("progress_fraction").toDouble();
            QCOMPARE(bar->width() / bar->parentItem()->width(), qBound(0.0, sent, 1.0));
        }
        QVERIFY(hasVisualText(window, "3 paused periods  ·  2-period streak"));
        auto *history = firstShown(window, "goalHistory");
        QVERIFY(history);
        QCOMPARE(history->property("pausedCount").toInt(), 3);
        QCOMPARE(history->property("streak").toInt(), 2);
        window->setHeight(1240);
        shotWindow(window, "project-paused-goals.png");
        window->setHeight(960);

        window->setProperty("page", 1);
        QTRY_VERIFY(hasVisualText(window, "Paused — project archived"));
        QTRY_VERIFY(hasVisualText(window, "2 days done  ·  37 min"));
        QCOMPARE(backend.routines()->rowCount(), 0);
        QVERIFY(backend.trackingItems().isEmpty());
        QVERIFY(!firstShown(window, "routineEnd"));
        shotWindow(window, "project-paused-routines.png");
        QVERIFY(click("newRoutine"));
        QTRY_VERIFY(firstShown(window, "entryTitleField"));
        QVERIFY(!firstShown(window, "entryProject_<id:1>"));
        window->setProperty("entryVisible", false);

        window->setProperty("page", 2);
        QVERIFY(QMetaObject::invokeMethod(window, "loadStatistics"));
        QTRY_VERIFY(firstShown(window, "statsTask_<id:3>"));
        QCOMPARE(backend.epics().first().toMap().value("id").toString(), QString("<id:2>"));
        auto checkReportFilters = [&] {
            QVERIFY(click("statsProject_<id:1>"));
            QVERIFY(click("statsEpic_<id:2>"));
            QVERIFY(click("statsTask_<id:3>"));
            QCOMPARE(firstShown(window, "statsProject_<id:1>")->property("text").toString(), QString("Study (archived)"));
            QCOMPARE(firstShown(window, "statsEpic_<id:2>")->property("text").toString(), QString("Course (archived)"));
            QCOMPARE(firstShown(window, "statsTask_<id:3>")->property("text").toString(), QString("Daily (archived)"));
        };
        checkReportFilters();
        waitForBackendIdle(backend);
        backend.dismissError();
        window->setHeight(1130);
        shotWindow(window, "project-archived-statistics.png");
        window->setHeight(960);

        QVERIFY(QMetaObject::invokeMethod(window, "openEpic", Q_ARG(QVariant, QVariant("<id:2>"))));
        QTRY_VERIFY(hasVisualText(window, "Study  ·  Project archived"));
        QVERIFY(hasVisualText(window, "Daily"));
        auto *logButton = firstShown(window, "epicLogButton");
        QVERIFY(logButton && !logButton->property("enabled").toBool());
        shotWindow(window, "project-archived-epic.png");

        window->setProperty("page", 7);
        QTRY_VERIFY(firstShown(window, "insightsFilters"));
        QVERIFY(click("insightsFilters"));
        checkReportFilters();
        QVERIFY(click("insightsTab_plan"));
        QCOMPARE(firstShown(window, "onPlanRate_<id:3>")->property("text").toString(), QString("75%"));
        QCOMPARE(firstShown(window, "onPlanRate_<id:4>")->property("text").toString(), QString("—"));
        QVERIFY(hasVisualText(window, "15 / 20"));
        QVERIFY(hasVisualText(window, "Multiple"));
        shotWindow(window, "project-archived-insights.png");

        window->resize(1280, 1260);
        window->setProperty("page", 8);
        QTRY_VERIFY(firstShown(window, "reviewNotesFilterToggle"));
        QVERIFY(hasVisualText(window, "Study (archived)"));
        QVERIFY(click("reviewNotesFilterToggle"));
        checkReportFilters();
        QTRY_COMPARE(backend.noteSearches.size(), 1);
        const auto first = backend.noteSearches.last();
        QVERIFY(first.query.isEmpty());
        auto session = summary.value("sessions_with_notes").toList().first().toMap();
        session["project_id"] = "<id:1>";
        session["epic_id"] = "<id:2>";
        session["item_id"] = "<id:3>";
        session["item"] = QVariantMap{{"id", "<id:3>"}, {"title", "Daily"}};
        session["project"] = QVariantMap{{"id", "<id:1>"}, {"name", "Study"}, {"color", "#9b59b6"}};
        session["notes"] = QVariantList{QVariantMap{{"at", "2031-05-14T09:30:00Z"}, {"text", "Finished the chapter."}}};
        auto unrelated = session;
        unrelated["id"] = "outside-scope";
        unrelated["item_id"] = "another-task";
        emit backend.reviewNotesLoaded(first.request, {{"rows", QVariantList{unrelated}}, {"next", "page-two"}}, {}, false);
        QVERIFY(hasVisualText(window, "No matches on the pages loaded so far."));
        QVERIFY(click("reviewMoreNotes"));
        QCOMPARE(backend.noteSearches.last().after, QString("page-two"));
        emit backend.reviewNotesLoaded(backend.noteSearches.last().request,
                                       {{"rows", QVariantList{session}}}, {}, false);
        QCOMPARE(firstShown(window, "reviewPage")->property("matchingNotes").toList().size(), 1);
        QVERIFY(hasVisualText(window, "Sessions with notes  ·  1 matching shown"));
        shotWindow(window, "project-archived-review.png");

        window->setProperty("page", 1);
        QVERIFY(click("routineUnarchiveProject"));
        QTRY_COMPARE(offlineRequests(dir).size(), 2);
        auto params = offlineRequests(dir).last().value("params").toObject();
        QCOMPARE(params.take("archived"), QJsonValue(false));
        QCOMPARE(params.value("expected_version").toInt(), 6);
        QTRY_COMPARE(backend.routines()->rowCount(), 1);
        QCOMPARE(backend.pausedRoutines()->rowCount(), 0);
        QVERIFY(hasVisualText(window, "2 days done  ·  37 min"));

        QVERIFY(QMetaObject::invokeMethod(window, "openSettings", Q_ARG(QVariant, QVariant("projects"))));
        QVERIFY(click("projectArchiveAction"));
        QTRY_VERIFY(confirm->property("enabled").toBool());
        QVERIFY(click("projectArchiveConfirm"));
        QTRY_COMPARE(firstShown(window, "projectArchiveAction")->property("text").toString(), QString("Resume"));
        QTRY_VERIFY(!firstShown(window, "projectArchiveConfirm"));
        QVERIFY(click("projectArchiveAction"));
        QTRY_COMPARE(offlineRequests(dir).size(), 4);
        QCOMPARE(offlineRequests(dir).last().value("params").toObject().value("archived"), QJsonValue(false));
        QTRY_COMPARE(firstShown(window, "projectArchiveAction")->property("text").toString(), QString("Archive"));

        QFile args(dir.filePath("catalogue-args"));
        QVERIFY(args.open(QIODevice::ReadOnly));
        const auto calls = args.readAll();
        QVERIFY(calls.contains("project pause-preview <id:1> --json"));
        QVERIFY(calls.contains("item list --include-ended --include-paused --json"));
        QVERIFY(calls.contains("epic list --include-paused --json"));
    }

    void routinesCatalogActionsAndHistory() {
        QTemporaryDir dir;
        fake(dir);
        const QString program = dir.filePath("routine-cli");
        write(program, R"SH(#!/bin/sh
cd "$(dirname "$0")"
case "$1 $2" in
  "item list") cat catalog.json ;;
  "routines activity")
    case "$*" in
      *" --before "*) cat older.json ;;
      *) cat recent.json ;;
    esac ;;
  *) exec ./salah "$@" ;;
esac
)SH");
        QFile::setPermissions(program, QFile::ReadOwner | QFile::WriteOwner | QFile::ExeOwner);
        auto catalog = rpcFixture("items_list").value("result").toArray();
        QJsonObject weekly = catalog.first().toObject();
        weekly["id"] = "weekly";
        weekly["title"] = "Review grammar notes";
        weekly["block"] = "isha";
        weekly["repeat"] = "weekly";
        weekly["weekdays"] = QJsonArray{"mon", "fri"};
        weekly["schedule_text"] = "Mon, Fri";
        weekly["next_occurrence"] = "2031-05-16";
        weekly["project_id"] = "study";
        weekly["epic_id"] = "e-grammar";
        weekly["metric_ids"] = QJsonArray{"focus"};
        weekly["tag_ids"] = QJsonArray{"learning"};
        weekly["version"] = 7;
        catalog.append(weekly);
        write(dir.filePath("catalog.json"), QJsonDocument(catalog).toJson());
        write(dir.filePath("recent.json"), QJsonDocument(routineActivityPage(false)).toJson());
        write(dir.filePath("older.json"), QJsonDocument(routineActivityPage(true)).toJson());
        TrackingUiPreviewBackend backend(program, daemon_path(dir), catalog, {});
        backend.reload();
        waitForBackendIdle(backend);
        Theme theme(dir.path());
        QQmlEngine engine;
        engine.rootContext()->setContextProperty("backend", &backend);
        engine.rootContext()->setContextProperty("theme", &theme);
        QQmlComponent component(&engine, QUrl("qrc:/qml/Main.qml"));
        QScopedPointer<QObject> root(component.create());
        QVERIFY2(root, qPrintable(component.errorString()));
        auto *window = qobject_cast<QQuickWindow *>(root.data());
        window->resize(1080, 740);
        QSignalSpy calls(&backend, &Backend::requestFinished);
        window->setProperty("page", 1);
        QTRY_VERIFY(hasVisualText(window, "2 days done  ·  37 min"));
        QVERIFY(hasVisualText(window, "Done days · last 14 days"));
        QCOMPARE(backend.routines()->rowCount(), 2);
        QList<QStringList> pages;
        for (const auto &call : calls) {
            const auto args = call.at(0).toStringList();
            QVERIFY(args.value(0) != "sessions");
            if (args.value(0) == "routines") {
                QVERIFY(call.at(1).toBool());
                pages.append(args);
            }
        }
        const QStringList command{"routines", "activity", "--from", "2031-05-01", "--to", "2031-05-14",
                                  "--limit", "500"};
        QCOMPARE(pages, (QList<QStringList>{
            command + QStringList{"--json"},
            command + QStringList{"--before", routineActivityPage(false).value("next").toString(), "--json"}}));
        shotWindow(window, "routines.png");
        auto *row = qobject_cast<QQuickItem *>(firstShown(window, "routineRow_weekly"));
        QVERIFY(row);
        const auto strip = row->property("doneStrip").toList();
        QCOMPARE(strip.size(), 14);
        QVERIFY(!strip.at(11).toBool() && strip.at(12).toBool() && strip.at(13).toBool());
        QTest::mouseClick(window, Qt::LeftButton, {}, row->mapToScene(QPointF(40, 28)).toPoint());
        auto *form = findByName(window, "entryPopup");
        QTRY_VERIFY(form && form->property("opened").toBool());
        QCOMPARE(form->property("repeat").toString(), QString("weekly"));
        QCOMPARE(form->property("days").toStringList(), QStringList({"mon", "fri"}));
        QCOMPARE(form->property("epicId").toString(), QString("e-grammar"));
        QCOMPARE(form->property("tagIds").toStringList(), QStringList{"learning"});
        QCOMPARE(form->property("metricIds").toStringList(), QStringList{"focus"});
        shotWindow(window, "routine-editor.png");
        QVERIFY(QMetaObject::invokeMethod(firstShown(window, "routineResources"), "clicked"));
        auto *drawer = findByName(window, "resourceDrawer");
        QTRY_VERIFY(drawer && drawer->property("opened").toBool());
        QCOMPARE(drawer->property("targetId").toString(), QString("weekly"));
        QVERIFY(QMetaObject::invokeMethod(drawer, "close"));
        QTRY_VERIFY(!drawer->property("opened").toBool());
        QVERIFY(QMetaObject::invokeMethod(form, "submitTitle", Q_ARG(QVariant, false)));
        QTRY_VERIFY(!offlineRequests(dir).isEmpty());
        const auto edit = offlineRequests(dir).first();
        QCOMPARE(edit.value("method").toString(), QString("item.edit"));
        QCOMPARE(edit.value("params").toObject().value("expected_version").toInt(), 7);
        QCOMPARE(edit.value("params").toObject().value("id").toString(), QString("weekly"));
        QTRY_VERIFY(!form->property("opened").toBool());
        QVERIFY(QMetaObject::invokeMethod(findItemByName(row, "routineEdit"), "clicked"));
        QTRY_VERIFY(form->property("opened").toBool());
        window->setProperty("entryVisible", false);
        QTRY_VERIFY(!form->property("opened").toBool());
        QVERIFY(QMetaObject::invokeMethod(findItemByName(row, "routineDelete"), "clicked"));
        QVERIFY(hasVisualText(window, "Confirm delete"));
        QVERIFY(hasVisualText(window, "Choose End routine to stop future occurrences and keep the routine in Ended."));
        QCOMPARE(offlineRequests(dir).size(), 1);
        shotWindow(window, "routine-remove.png");
        write(dir.filePath("catalog.json"), "[]");
        QVERIFY(QMetaObject::invokeMethod(findItemByName(row, "routineDelete"), "clicked"));
        QTRY_COMPARE(offlineRequests(dir).size(), 2);
        const auto remove = offlineRequests(dir).last();
        QCOMPARE(remove.value("method").toString(), QString("item.remove"));
        QCOMPARE(remove.value("params").toObject().value("expected_version").toInt(), 7);
        QTRY_VERIFY(hasVisualText(window, "No routines yet"));
        shotWindow(window, "routines-empty.png");
        QVERIFY(QMetaObject::invokeMethod(firstShown(window, "newRoutineEmpty"), "clicked"));
        QTRY_VERIFY(form->property("opened").toBool());
        QCOMPARE(form->property("repeat").toString(), QString("daily"));
        auto *title = findByName(window, "entryTitleField");
        QVERIFY(title);
        title->setProperty("text", "Read after Fajr");
        QVERIFY(QMetaObject::invokeMethod(form, "submitTitle", Q_ARG(QVariant, false)));
        QTRY_COMPARE(offlineRequests(dir).size(), 3);
        const auto add = offlineRequests(dir).last();
        QCOMPARE(add.value("method").toString(), QString("item.add"));
        QCOMPARE(add.value("params").toObject().value("repeat").toString(), QString("daily"));
        QCOMPARE(add.value("params").toObject().value("title").toString(), QString("Read after Fajr"));
    }

    void routinesEndResumeAndConvert() {
        QTemporaryDir dir;
        fake(dir);
        const QString program = dir.filePath("routine-edit-cli");
        write(program, R"SH(#!/bin/sh
cd "$(dirname "$0")"
case "$1 $2" in
  "item list")
    printf '%s\n' "$*" >> catalogue-args
    if [ "$3" = "--include-ended" ]; then cat catalogue.json
    else jq -c 'map(select(.ended == false))' catalogue.json; fi ;;
  "routines activity") cat activity.json ;;
  "rpc ")
    read -r hello && read -r request || exit 2
    printf '%s\n' "$request" >> frames
    case "$request" in
      *'"date":"2031-05-17"'*)
        printf '%s\n' "$request" | jq -c '{jsonrpc,id,error:{code:-32602,message:"That date is already frozen",data:{kind:"validation"}}}'
        exit 0 ;;
    esac
    jq --argjson request "$request" '
        $request.params as $p | map(
          if .id != $p.id then . else
            .version += 1 |
            if ($p | has("end_day")) then
                .end_day = $p.end_day | .ended = (.end_day != null and .end_day < "2031-05-14")
            elif ($p | has("date")) then
                .repeat = $p.repeat | .day = $p.date | .end_day = null | .ended = false
            else . end
          end
        )' catalogue.json > changed.json && mv changed.json catalogue.json
    printf '%s\n' "$request" | jq -c '{jsonrpc,id,result:{op_id:.params.op_id,revision:1,changed:{items:[],sessions:[],projects:[],tags:[],metrics:[],marks:[],deleted:[]}}}' ;;
  *) exec ./salah "$@" ;;
esac
)SH");
        QFile::setPermissions(program, QFile::ReadOwner | QFile::WriteOwner | QFile::ExeOwner);
        auto weekly = rpcFixture("items_list").value("result").toArray().first().toObject();
        weekly["id"] = "weekly";
        weekly["title"] = "Review grammar notes";
        weekly["day"] = "2031-05-01";
        weekly["repeat"] = "weekly";
        weekly["weekdays"] = QJsonArray{"mon", "wed", "fri"};
        weekly["schedule_text"] = "Mon, Wed, Fri";
        weekly["version"] = 7;
        write(dir.filePath("catalogue.json"), QJsonDocument(QJsonArray{weekly}).toJson());
        auto activity = fixture("routines_activity");
        auto rows = activity.value("rows").toArray();
        for (qsizetype i = 0; i < rows.size(); ++i) {
            auto row = rows[i].toObject();
            row["item_id"] = "weekly";
            rows[i] = row;
        }
        activity["rows"] = rows;
        write(dir.filePath("activity.json"), QJsonDocument(activity).toJson());
        TrackingUiPreviewBackend backend(program, daemon_path(dir), {}, {});
        backend.reload();
        waitForBackendIdle(backend);
        Theme theme(dir.path());
        QQmlEngine engine;
        engine.rootContext()->setContextProperty("backend", &backend);
        engine.rootContext()->setContextProperty("theme", &theme);
        QQmlComponent component(&engine, QUrl("qrc:/qml/Main.qml"));
        QScopedPointer<QObject> root(component.create());
        QVERIFY2(root, qPrintable(component.errorString()));
        auto *window = qobject_cast<QQuickWindow *>(root.data());
        QVERIFY(window);
        window->resize(1200, 960);
        window->setProperty("page", 1);
        QTRY_VERIFY(hasVisualText(window, "2 days done  ·  37 min"));
        QFile catalogueArgs(dir.filePath("catalogue-args"));
        QVERIFY(catalogueArgs.open(QIODevice::ReadOnly));
        QVERIFY(catalogueArgs.readAll().contains("item list --include-ended --include-paused --json"));
        const auto click = [window](const QString &name) {
            auto *control = firstShown(window, name);
            return control && QMetaObject::invokeMethod(control, "clicked");
        };
        auto *chooser = findByName(window, "routineEndDialog");
        auto *form = findByName(window, "entryPopup");
        QVERIFY(chooser && form);
        QVERIFY(click("routineEnd"));
        QTRY_VERIFY(chooser->property("opened").toBool());
        QCOMPARE(chooser->property("endDay").toString(), QString("2031-05-14"));
        shotWindow(window, "routine-end-today.png");
        QVERIFY(click("routineEndConfirm"));
        QTRY_VERIFY(!chooser->property("opened").toBool());
        QTRY_VERIFY(hasVisualText(window, QString::fromUtf8("Last day · Wed 14 May")));
        QCOMPARE(backend.endedRoutines()->rowCount(), 0);

        QVERIFY(click("routineEnd"));
        QTRY_VERIFY(chooser->property("opened").toBool());
        QVERIFY(click("routineEndPickDate"));
        auto *endField = firstShown(window, "routineEndDate");
        QVERIFY(endField);
        endField->setProperty("text", "2031-04-30");
        QVERIFY(!firstShown(window, "routineEndConfirm")->property("enabled").toBool());
        endField->setProperty("text", "2031-05-11");
        QVERIFY(firstShown(window, "routineEndConfirm")->property("enabled").toBool());
        shotWindow(window, "routine-end-date.png");
        QVERIFY(click("routineEndConfirm"));
        QTRY_COMPARE(backend.endedRoutines()->rowCount(), 1);
        QCOMPARE(backend.routines()->rowCount(), 0);
        QVERIFY(firstShown(window, "routineDelete"));
        QTRY_VERIFY(hasVisualText(window, "Ended"));
        QVERIFY(hasVisualText(window, "2 days done  ·  37 min"));
        shotWindow(window, "routines-ended.png");

        QVERIFY(click("routineResume"));
        QTRY_COMPARE(backend.endedRoutines()->rowCount(), 0);
        QCOMPARE(backend.routines()->rowCount(), 1);
        QVERIFY(click("routineEdit"));
        QTRY_VERIFY(form->property("opened").toBool());
        QVERIFY(click("editorEndRoutine"));
        QTRY_VERIFY(chooser->property("opened").toBool());
        QVERIFY(click("routineEndConfirm"));
        QTRY_VERIFY(!chooser->property("opened").toBool());
        QCOMPARE(offlineRequests(dir).size(), 3);
        QCOMPARE(form->property("endDay").toString(), QString("2031-05-14"));
        shotWindow(window, "routine-editor-end.png");
        const auto submit = [form] { return QMetaObject::invokeMethod(form, "submitTitle", Q_ARG(QVariant, false)); };
        QVERIFY(submit());
        QTRY_VERIFY(!form->property("opened").toBool());
        QTRY_VERIFY(hasVisualText(window, QString::fromUtf8("Last day · Wed 14 May")));

        QVERIFY(click("routineEdit"));
        QTRY_VERIFY(form->property("opened").toBool());
        QVERIFY(click("entryRepeat_none"));
        auto *oneTimeDate = firstShown(window, "routineConversionDate");
        QVERIFY(oneTimeDate);
        QCOMPARE(oneTimeDate->property("text").toString(), QString("2031-05-14"));
        QVERIFY(hasVisualText(window, "Ends the routine; past days keep it."));
        oneTimeDate->setProperty("text", "2031-05-13");
        QVERIFY(!form->property("canSubmit").toBool());
        oneTimeDate->setProperty("text", "2031-05-17");
        QVERIFY(form->property("canSubmit").toBool());
        auto *dateItem = qobject_cast<QQuickItem *>(oneTimeDate);
        auto *editor = form->property("contentItem").value<QQuickItem *>();
        QVERIFY(dateItem && editor);
        QTRY_VERIFY(dateItem->mapToItem(editor, QPointF(0, dateItem->height())).y() < editor->height() - 20);
        shotWindow(window, "routine-convert-one-time.png");
        QVERIFY(submit());
        QTRY_COMPARE(form->property("saveError").toString(), QString("That date is already frozen"));
        QVERIFY(form->property("opened").toBool());
        oneTimeDate->setProperty("text", "2031-05-18");
        QVERIFY(submit());
        QTRY_VERIFY(!form->property("opened").toBool());
        QTRY_COMPARE(backend.routines()->rowCount(), 0);
        QCOMPARE(backend.endedRoutines()->rowCount(), 0);

        const auto frames = offlineRequests(dir);
        QCOMPARE(frames.size(), 6);
        QList<QJsonObject> patches;
        for (const auto &frame : frames) {
            QCOMPARE(frame.value("method").toString(), QString("item.edit"));
            const auto patch = frame.value("params").toObject();
            QVERIFY(!patch.value("op_id").toString().isEmpty());
            QCOMPARE(patch.value("id").toString(), QString("weekly"));
            patches.append(patch);
        }
        QCOMPARE(patches[0].value("end_day").toString(), QString("2031-05-14"));
        QCOMPARE(patches[0].value("expected_version").toInt(), 7);
        QVERIFY(!patches[0].contains("title") && !patches[0].contains("repeat"));
        QCOMPARE(patches[1].value("end_day").toString(), QString("2031-05-11"));
        QCOMPARE(patches[1].value("expected_version").toInt(), 8);
        QVERIFY(patches[2].value("end_day").isNull());
        QCOMPARE(patches[2].value("expected_version").toInt(), 9);
        QCOMPARE(patches[3].value("repeat").toString(), QString("weekly"));
        QCOMPARE(patches[3].value("end_day").toString(), QString("2031-05-14"));
        QCOMPARE(patches[3].value("expected_version").toInt(), 10);
        QCOMPARE(patches[4].value("date").toString(), QString("2031-05-17"));
        QCOMPARE(patches[5].value("date").toString(), QString("2031-05-18"));
        QCOMPARE(patches[5].value("repeat").toString(), QString("none"));
        QCOMPARE(patches[5].value("expected_version").toInt(), 11);
        QVERIFY(!patches[5].contains("end_day"));
    }

    void historicalEditorReadsLiveTaskBeforeOpening() {
        QTemporaryDir dir;
        fake(dir);
        const QString program = dir.filePath("historical-cli");
        write(program, R"SH(#!/bin/sh
cd "$(dirname "$0")"
if [ "$1 $2" = "item list" ]; then
    if [ "$3" = "--include-ended" ]; then cat items.json
    else jq -c 'map(select(.ended == false))' items.json; fi
    exit 0
fi
for arg in "$@"; do
    if [ "$1" = day ] && [ "$arg" = "2031-05-13" ]; then cat yesterday.json; exit 0; fi
done
exec ./salah "$@"
)SH");
        QFile::setPermissions(program, QFile::ReadOwner | QFile::WriteOwner | QFile::ExeOwner);
        auto day = fixture("day_tracking");
        day["day"] = "2031-05-13";
        day["is_today"] = false;
        write(dir.filePath("yesterday.json"), QJsonDocument(day).toJson());
        const auto canonical = rpcFixture("items_list").value("result").toArray();
        write(dir.filePath("items.json"), QJsonDocument(canonical).toJson());
        TrackingUiPreviewBackend backend(program, daemon_path(dir), canonical, {});
        backend.reload();
        waitForBackendIdle(backend);
        backend.selectDay("2031-05-13");
        waitForBackendIdle(backend);
        QCOMPARE(backend.selectedDay(), QString("2031-05-13"));
        QCOMPARE(backend.todayDay(), QString("2031-05-14"));

        auto live = canonical.first().toObject();
        QCOMPARE(live.value("id").toString(), QString("<id:4>"));
        live["title"] = "Live routine";
        live["version"] = 19;
        live["day"] = "2031-05-01";
        live["end_day"] = "2031-05-13";
        live["ended"] = true;
        live["block"] = "asr";
        live["project_id"] = "study";
        live["epic_id"] = "e-grammar";
        live["metric_ids"] = QJsonArray{"focus"};
        live["tag_ids"] = QJsonArray{"learning"};
        write(dir.filePath("items.json"), QJsonDocument(QJsonArray{live}).toJson());

        Theme theme(dir.path());
        QQmlEngine engine;
        engine.rootContext()->setContextProperty("backend", &backend);
        engine.rootContext()->setContextProperty("theme", &theme);
        QQmlComponent component(&engine, QUrl("qrc:/qml/Main.qml"));
        QScopedPointer<QObject> root(component.create());
        QVERIFY2(root, qPrintable(component.errorString()));
        auto *window = qobject_cast<QQuickWindow *>(root.data());
        window->resize(1280, 920);
        auto *form = findByName(window, "entryPopup");
        QVERIFY(QMetaObject::invokeMethod(window, "openEntry", Q_ARG(QVariant, "<id:4>")));
        QVERIFY(!window->property("entryVisible").toBool());
        QTRY_VERIFY(form->property("opened").toBool());
        auto *title = firstShown(window, "entryTitleField");
        QCOMPARE(title->property("text").toString(), QString("Live routine"));
        QCOMPARE(form->property("block").toString(), QString("asr"));
        QCOMPARE(form->property("projectId").toString(), QString("study"));
        QCOMPARE(form->property("epicId").toString(), QString("e-grammar"));
        QCOMPARE(form->property("openedVersion").toInt(), 19);
        QCOMPARE(form->property("endDay").toString(), QString("2031-05-13"));
        QCOMPARE(form->property("tagIds").toStringList(), QStringList{"learning"});
        QCOMPARE(form->property("metricIds").toStringList(), QStringList{"focus"});
        shotWindow(window, "historical-current-task-editor.png");
        title->setProperty("text", "Rename the live routine");
        QVERIFY(QMetaObject::invokeMethod(form, "submitTitle", Q_ARG(QVariant, false)));
        QTRY_COMPARE(offlineRequests(dir).size(), 1);
        const auto params = offlineRequests(dir).first().value("params").toObject();
        QCOMPARE(params.value("expected_version").toInt(), 19);
        QCOMPARE(params.value("project_id"), live.value("project_id"));
        QCOMPARE(params.value("epic_id"), live.value("epic_id"));
        QCOMPARE(params.value("block"), live.value("block"));
        QVERIFY(!params.contains("tag_ids") && !params.contains("end_day"));
        QVERIFY(!params.contains("metric_ids"));
        QTRY_VERIFY(!form->property("opened").toBool());
        write(dir.filePath("items.json"), "[]");
        QVERIFY(QMetaObject::invokeMethod(window, "openEntry", Q_ARG(QVariant, "<id:4>")));
        QTRY_VERIFY(backend.error().contains("no longer"));
        QVERIFY(!window->property("entryVisible").toBool());
    }

    void resourcesAtTaskCreation() {
        QTemporaryDir dir;
        fake(dir);
        const QString program = dir.filePath("attachment-cli");
        write(program, R"SH(#!/bin/sh
cd "$(dirname "$0")"
if [ "$1" != rpc ]; then exec ./salah "$@"; fi
read -r hello && read -r request || exit 2
printf '%s\n' "$request" >> frames
case "$request" in
 *'resource.add'*'https://example.org/read'*)
    if [ ! -f failed ]; then
        touch failed
        printf '%s\n' "$request" | jq -c '{jsonrpc,id,error:{code:-32001,message:"Temporary write failure",data:{kind:"storage"}}}'
        exit 0
    fi ;;
esac
printf '%s\n' "$request" | jq -c '{jsonrpc,id,result:{op_id:.params.op_id,revision:1,changed:{items:(if .method=="item.add" then [{id:"new-owner"}] else [] end),sessions:[],projects:[],tags:[],metrics:[],marks:[],deleted:[]}}}'
)SH");
        QFile::setPermissions(program, QFile::ReadOwner|QFile::WriteOwner|QFile::ExeOwner);
        TrackingUiPreviewBackend backend(program, daemon_path(dir), {}, {});
        Theme theme(dir.path()); QQmlEngine engine;
        engine.rootContext()->setContextProperty("backend", &backend);
        engine.rootContext()->setContextProperty("theme", &theme);
        QQmlComponent component(&engine, QUrl("qrc:/qml/Main.qml"));
        QScopedPointer<QObject> root(component.create()); QVERIFY2(root, qPrintable(component.errorString()));
        auto *window = qobject_cast<QQuickWindow *>(root.data());
        window->resize(1440, 1020);
        auto click = [&](const QString &name) {
            QObject *button = firstShown(window, name);
            return button && QMetaObject::invokeMethod(button, "clicked");
        };
        for (bool backlog : {false, true}) {
            window->setProperty("page", backlog ? 5 : 0);
            QVERIFY(QMetaObject::invokeMethod(root.data(), "openEntry", Q_ARG(QVariant, (QVariantMap{{"backlog", backlog}}))));
            auto *form = findByName(window, "entryPopup");
            QTRY_VERIFY(form->property("opened").toBool());
            firstShown(window, "entryTitleField")->setProperty("text", "Read chapter 3");
            QVERIFY(click("composeAttachment"));
            firstShown(window, "resourceBody")->setProperty("text", "Read before class");
            QVERIFY(click("resourceSave"));
            QVERIFY(click("composeAttachment"));
            QVERIFY(click("resourceKind_link"));
            auto *url = firstShown(window, "resourceUrl");
            url->setProperty("text", "not an address");
            QVERIFY(!firstShown(window, "resourceSave")->property("enabled").toBool());
            QVERIFY(hasVisualText(window, "Enter a web address, e.g. example.com"));
            if (backlog) shotWindow(window, "new-task-link-hint.png");
            url->setProperty("text", "example.org/read");
            QVERIFY(firstShown(window, "resourceSave")->property("enabled").toBool());
            QVERIFY(click("resourceSave"));
            QVERIFY(click("composeAttachment"));
            QVERIFY(click("resourceKind_reminder"));
            firstShown(window, "resourceTitle")->setProperty("text", "Bring the book");
            QVERIFY(click("resourceSave"));
            QVERIFY(hasVisualText(window, "https://example.org/read"));
            shotWindow(window, backlog ? "new-backlog-resources.png" : "new-today-resources.png");
            const int start = offlineRequests(dir).size();
            QVERIFY(QMetaObject::invokeMethod(form, "submitTitle", Q_ARG(QVariant, false)));
            if (!backlog) {
                QTRY_VERIFY(form->property("saveError").toString().contains("Task saved"));
                shotWindow(window, "new-task-resource-retry.png");
                QVERIFY(QMetaObject::invokeMethod(form, "submitTitle", Q_ARG(QVariant, false)));
            }
            QTRY_VERIFY(!form->property("opened").toBool());
            const auto writes = offlineRequests(dir).mid(start);
            QCOMPARE(writes.size(), backlog ? 4 : 5);
            QCOMPARE(writes.first().value("method").toString(), QString("item.add"));
            QCOMPARE(writes.first().value("params").toObject().value("backlog").toBool(), backlog);
            for (int i = 1; i < writes.size(); ++i) {
                QCOMPARE(writes[i].value("method").toString(), QString("resource.add"));
                QCOMPARE(writes[i].value("params").toObject().value("item_id").toString(), QString("new-owner"));
            }
            if (!backlog) QCOMPARE(writes[2].value("params"), writes[3].value("params"));
            QCOMPARE(writes.last().value("params").toObject().value("kind").toString(), QString("reminder"));
        }
    }

    void taskCreationRejectionsAllowCorrectionAndSkipping() {
        QTemporaryDir dir;
        fake(dir);
        const QString program = dir.filePath("rejections-cli");
        write(program, R"SH(#!/bin/sh
cd "$(dirname "$0")"
if [ "$1" != rpc ]; then exec ./salah "$@"; fi
read -r hello && read -r request || exit 2
printf '%s\n' "$request" >> frames
reject() {
    printf '%s\n' "$request" | jq -c --arg kind "$1" --arg msg "$2" '{jsonrpc,id,error:{code:-32000,message:$msg,data:{kind:$kind}}}'
    exit 0
}
case "$request" in
  *'"title":"Original task"'*) reject not_found 'Chosen tag was removed' ;;
  *'"title":"Corrected task"'*) if [ ! -f dropped ]; then touch dropped; exit 0; fi ;;
  *'"body":"Correct this note"'*) reject validation 'Note was rejected' ;;
  *'"url":"https://example.org/obsolete"'*) reject not_found 'Link was rejected' ;;
esac
printf '%s\n' "$request" | jq -c '{jsonrpc,id,result:{op_id:.params.op_id,revision:1,changed:{items:(if .method=="item.add" then [{id:"task-one"}] else [] end),sessions:[],projects:[],tags:[],metrics:[],marks:[],deleted:[]}}}'
)SH");
        QFile::setPermissions(program, QFile::ReadOwner | QFile::WriteOwner | QFile::ExeOwner);
        TrackingUiPreviewBackend backend(program, daemon_path(dir), {}, {});
        Theme theme(dir.path());
        QQmlEngine engine;
        engine.rootContext()->setContextProperty("backend", &backend);
        engine.rootContext()->setContextProperty("theme", &theme);
        QQmlComponent component(&engine, QUrl("qrc:/qml/Main.qml"));
        QScopedPointer<QObject> root(component.create());
        QVERIFY2(root, qPrintable(component.errorString()));
        auto *window = qobject_cast<QQuickWindow *>(root.data());
        window->resize(1440, 1020);
        const auto click = [window](const QString &name) {
            auto *control = firstShown(window, name);
            return control && QMetaObject::invokeMethod(control, "clicked");
        };
        QVERIFY(QMetaObject::invokeMethod(window, "openEntry", Q_ARG(QVariant, QVariantMap{})));
        auto *form = findByName(window, "entryPopup");
        QTRY_VERIFY(form->property("opened").toBool());
        const auto submit = [form] { return QMetaObject::invokeMethod(form, "submitTitle", Q_ARG(QVariant, false)); };
        auto *title = firstShown(window, "entryTitleField");
        title->setProperty("text", "Original task");
        QVERIFY(click("entryTag_learning"));
        QVERIFY(click("composeAttachment"));
        auto *body = firstShown(window, "resourceBody");
        body->setProperty("text", " \n  ");
        QVERIFY(!firstShown(window, "resourceSave")->property("enabled").toBool());
        QVERIFY(click("resourceSave"));
        QVERIFY(firstShown(window, "resourceBody"));
        shotWindow(window, "new-task-blank-note.png");
        body->setProperty("text", "Correct this note");
        QVERIFY(click("resourceSave"));
        QVERIFY(click("composeAttachment"));
        QVERIFY(click("resourceKind_link"));
        firstShown(window, "resourceUrl")->setProperty("text", "example.org/obsolete");
        QVERIFY(click("resourceSave"));
        QVERIFY(click("composeAttachment"));
        QVERIFY(click("resourceKind_reminder"));
        firstShown(window, "resourceTitle")->setProperty("text", "Keep this reminder");
        QVERIFY(click("resourceSave"));
        QVERIFY(submit());
        QTRY_COMPARE(form->property("saveError").toString(), QString("Chosen tag was removed"));
        QVERIFY(title->property("enabled").toBool());
        QVERIFY(hasVisualText(window, "Correct this note"));
        QVERIFY(hasVisualText(window, "Keep this reminder"));
        backend.tagCatalog.clear();
        emit backend.tagsLoaded();
        QVERIFY(form->property("tagIds").toStringList().isEmpty());
        shotWindow(window, "new-task-rejected-unlocked.png");

        title->setProperty("text", "Corrected task");
        QVERIFY(submit());
        QTRY_VERIFY(form->property("saveError").toString().contains("matching RPC response"));
        QVERIFY(!title->property("enabled").toBool());
        QVERIFY(submit());
        QTRY_VERIFY(firstShown(window, "rejectedAttachment"));
        QCOMPARE(form->property("createdId").toString(), QString("task-one"));
        QCOMPARE(firstShown(window, "resourceBody")->property("text").toString(), QString("Correct this note"));
        shotWindow(window, "new-task-correct-attachment.png");
        firstShown(window, "resourceBody")->setProperty("text", "Corrected note");
        QVERIFY(click("resourceSave"));
        QTRY_VERIFY(firstShown(window, "resourceUrl"));
        QCOMPARE(firstShown(window, "resourceUrl")->property("text").toString(), QString("https://example.org/obsolete"));
        QVERIFY(click("resourceCancel"));
        QTRY_VERIFY(!form->property("opened").toBool());

        const auto frames = offlineRequests(dir);
        QCOMPARE(frames.size(), 7);
        const auto first = frames.at(0).value("params").toObject();
        const auto corrected = frames.at(1).value("params").toObject();
        QVERIFY(first.value("op_id") != corrected.value("op_id"));
        QCOMPARE(corrected.value("tag_ids"), QJsonValue(QJsonArray{}));
        QCOMPARE(corrected, frames.at(2).value("params").toObject());
        const auto note = frames.at(3).value("params").toObject();
        const auto correctedNote = frames.at(4).value("params").toObject();
        QVERIFY(note.value("op_id") != correctedNote.value("op_id"));
        QCOMPARE(correctedNote.value("body").toString(), QString("Corrected note"));
        QCOMPARE(correctedNote.value("kind").toString(), QString("note"));
        QCOMPARE(frames.at(5).value("params").toObject().value("kind").toString(), QString("link"));
        QCOMPARE(frames.at(6).value("params").toObject().value("title").toString(), QString("Keep this reminder"));
        for (const auto &request : frames.mid(3))
            QCOMPARE(request.value("params").toObject().value("item_id").toString(), QString("task-one"));
    }

    void statisticsIncludesSessionsBeforeEpicAssignment() {
        QTemporaryDir dir;
        fake(dir);
        const QJsonObject report = fixture("stats_epic_reassigned");
        auto epic = report.value("epics").toArray().first().toObject();
        const auto id = epic.value("id").toString();
        epic["project_id"] = "study";
        write(dir.filePath("reassigned.json"), QJsonDocument(report).toJson());
        const QString cli = dir.filePath("epic-cli");
        write(cli, R"SH(#!/bin/sh
cd "$(dirname "$0")"
case "$1 $*" in
  "stats stats --days 28 --epic <id:1> --json") cat reassigned.json ;;
  *) exec ./salah "$@" ;;
esac
)SH");
        QFile::setPermissions(cli, QFile::ReadOwner|QFile::WriteOwner|QFile::ExeOwner);
        TrackingUiPreviewBackend backend(cli, daemon_path(dir), {}, {});
        backend.epicCatalog = {epic.toVariantMap()};
        Theme theme(dir.path()); QQmlEngine engine;
        engine.rootContext()->setContextProperty("backend", &backend);
        engine.rootContext()->setContextProperty("theme", &theme);
        QQmlComponent component(&engine, QUrl("qrc:/qml/Main.qml"));
        QScopedPointer<QObject> root(component.create()); QVERIFY2(root, qPrintable(component.errorString()));
        auto *window = qobject_cast<QQuickWindow *>(root.data());
        window->resize(1280, 900); window->setProperty("page", 2);
        auto *stats = findByName(window, "statsScroll");
        QVERIFY(QMetaObject::invokeMethod(stats, "setTab", Q_ARG(QVariant, "charts")));
        auto *chip = firstShown(window, "statsEpic_" + id); QVERIFY(chip);
        QVERIFY(QMetaObject::invokeMethod(chip, "clicked"));
        QTRY_COMPARE(backend.statsData().value("filter").toMap().value("epic_id").toString(), id);
        QCOMPARE(backend.statsData().value("totals").toMap().value("minutes").toInt(), 30);
        QVERIFY(hasVisualText(window, "10 sessions"));
        shotWindow(window, "stats-reassigned-epic.png");
        auto *bar = stats->property("filterBar").value<QObject *>();
        QVERIFY(bar);
        QVERIFY(QMetaObject::invokeMethod(bar, "setFilter", Q_ARG(QVariant, "tag"), Q_ARG(QVariant, "learning")));
        QCOMPARE(bar->property("tagId").toString(), QString("learning"));
        waitForBackendIdle(backend);
        backend.tagCatalog.clear();
        QSignalSpy requests(&backend, &Backend::requestFinished);
        emit backend.tagsLoaded();
        QCOMPARE(bar->property("tagId").toString(), QString());
        QCOMPARE(bar->property("epicId").toString(), id);
        QTRY_VERIFY(!requests.isEmpty());
        QCOMPARE(backend.statsData().value("filter").toMap().value("epic_id").toString(), id);
        shotWindow(window, "stats-removed-tag.png");
    }

    void asyncQueueAndModels() {
        QTemporaryDir dir; Backend b(nullptr,fake(dir)); QSignalSpy spy(&b,&Backend::requestFinished);
        b.reload(); QTRY_COMPARE_WITH_TIMEOUT(spy.size(),4,3000);
        QCOMPARE(b.todayDay(),QString("2031-05-14")); QCOMPARE(b.prayers()->rowCount(),5);
        QVERIFY(b.routines()->rowCount() > 0);
        QCOMPARE(b.unplannedMinutes(), 20);
        // day.get carries the planned and plan-line sums; the app derives the ratio.
        QVERIFY(qAbs(b.fulfilmentRatio().toDouble() - 25.0 / 45.0) < 0.001);
        bool sawCapacity = false;
        for (int row = 0; row < b.dayTimeline()->rowCount(); ++row) {
            const QModelIndex index = b.dayTimeline()->index(row, 0);
            if (b.dayTimeline()->data(index, DayTimelineModel::RowKindRole).toString() == "header"
                && b.dayTimeline()->data(index, DayTimelineModel::CapacityMinutesRole).toInt() > 0)
                sawCapacity = true;
        }
        QVERIFY(sawCapacity);
        QCOMPARE(b.config()->location(),QString("Tashkent"));
        QCOMPARE(logLines(dir).mid(0,3),QStringList({"day --json","item list --json","config show"}));
    }
    void timeoutReportsAndQueueContinues() {
        QTemporaryDir dir; Backend b(nullptr,fake(dir),100); QSignalSpy spy(&b,&Backend::requestFinished);
        b.parseQuick("slow"); b.reload(); QTRY_VERIFY_WITH_TIMEOUT(spy.size()>=4,3000); QVERIFY(b.error().contains("timed out"));
    }
    void exactWriteArguments() {
        QTemporaryDir dir; Backend b(nullptr,fake(dir)); QSignalSpy spy(&b,&Backend::requestFinished);
        b.reload(); QTRY_COMPARE(spy.size(),4); b.addQuick("Read Quran after Isha","asr");
        b.moveItem("a1", "isha"); b.togglePrayer("fajr", false);
        QTRY_COMPARE_WITH_TIMEOUT(offlineRequests(dir).size(), 3, 3000);
        const auto requests = offlineRequests(dir);
        const auto add = requests[0].value("params").toObject();
        QCOMPARE(add.value("quick_text"), "Read Quran after Isha");
        QCOMPARE(add.value("block"), "asr");
        QCOMPARE(requests[1].value("params").toObject().value("index"), 0);
        QCOMPARE(requests[2].value("params").toObject().value("date"), "2031-05-14");
    }
    void socketMoveSendsNeighbourAnchors() {
        QTemporaryDir dir; FakeDaemon daemon(dir.filePath("salah.sock")); if (!daemon.ok()) QSKIP("AF_UNIX unavailable in sandbox");
        auto reads = readHandler(fixture("day"));
        daemon.setHandler([reads](const QJsonObject &request, QLocalSocket *socket, FakeDaemon *server) {
            if (request.value("method").toString() == "item.move") {
                server->respond(socket, request, QJsonObject{{"revision", 101},
                    {"op_id", request.value("params").toObject().value("op_id")},
                    {"changed", QJsonObject{{"items", QJsonArray{}}, {"sessions", QJsonArray{}},
                                            {"projects", QJsonArray{}}, {"tags", QJsonArray{}},
                                            {"metrics", QJsonArray{}}, {"marks", QJsonArray{}},
                                            {"deleted", QJsonArray{}}}}});
                return;
            }
            reads(request, socket, server);
        });
        Backend backend(nullptr, QString(), 3000, daemon_path(dir));
        QSignalSpy spy(&backend, &Backend::requestFinished);
        backend.reload(); QTRY_COMPARE_WITH_TIMEOUT(spy.size(), 4, 3000);
        backend.moveItem("<id:4>", "fajr", "<id:5>", {});
        auto moveSent = [&] {
            for (const QJsonObject &request : std::as_const(daemon.requests))
                if (request.value("method").toString() == "item.move") return true;
            return false;
        };
        QTRY_VERIFY_WITH_TIMEOUT(moveSent(), 3000);
        QJsonObject moveParams;
        for (const QJsonObject &request : std::as_const(daemon.requests))
            if (request.value("method").toString() == "item.move") moveParams = request.value("params").toObject();
        QCOMPARE(moveParams.value("block").toString(), QString("fajr"));
        QCOMPARE(moveParams.value("after_id").toString(), QString("<id:5>"));
        QVERIFY(!moveParams.contains("before_id"));
        QVERIFY(!moveParams.contains("index"));
    }
    void unchangedJsonDoesNotResetDayModel() {
        QTemporaryDir dir; Backend b(nullptr,fake(dir)); QSignalSpy spy(&b,&Backend::requestFinished);
        b.reload(); QTRY_COMPARE(spy.size(),4);
        auto *model = b.dayTimeline();
        QSignalSpy changed(model, &QAbstractItemModel::dataChanged);
        QSignalSpy inserted(model, &QAbstractItemModel::rowsInserted);
        QSignalSpy removed(model, &QAbstractItemModel::rowsRemoved);
        QSignalSpy moved(model, &QAbstractItemModel::rowsMoved);
        QSignalSpy reset(model, &QAbstractItemModel::modelReset);
        b.reload(); QTRY_COMPARE(spy.size(),8); QTest::qWait(50);
        QCOMPARE(changed.size(), 0); QCOMPARE(inserted.size(), 0);
        QCOMPARE(removed.size(), 0); QCOMPARE(moved.size(), 0); QCOMPARE(reset.size(), 0);
    }
    void pendingTickWaitsForCanonicalResponse() {
        QTemporaryDir dir; Backend b(nullptr,fake(dir)); QSignalSpy spy(&b,&Backend::requestFinished);
        // <id:5> has only a tick today: done again removes that tick, and the
        // row stays pending (and done) until the canonical refetch.
        b.reload(); QTRY_COMPARE(spy.size(),4); QVERIFY(b.toggleDone("<id:5>","done"));
        const int row = timelineItem(b.dayTimeline(), "<id:5>");
        QVERIFY(row >= 0);
        QCOMPARE(b.dayTimeline()->data(b.dayTimeline()->index(row, 0), DayTimelineModel::StateRole).toString(),QString("done"));
        QVERIFY(b.dayTimeline()->data(b.dayTimeline()->index(row, 0), DayTimelineModel::PendingRole).toBool());
        QVERIFY(b.busy());
    }
    void sessionStartMarksOnlyTheTouchedRowPending() {
        QTemporaryDir dir; Backend b(nullptr,fake(dir)); QSignalSpy spy(&b,&Backend::requestFinished);
        b.reload(); QTRY_COMPARE(spy.size(),4); b.toggleTimer("<id:4>",false);
        const int untouched = timelineItem(b.dayTimeline(), "<id:5>");
        const int touched = timelineItem(b.dayTimeline(), "<id:4>");
        QVERIFY(untouched >= 0); QVERIFY(touched >= 0);
        QVERIFY(!b.dayTimeline()->data(b.dayTimeline()->index(untouched, 0), DayTimelineModel::PendingRole).toBool());
        QVERIFY(b.dayTimeline()->data(b.dayTimeline()->index(touched, 0), DayTimelineModel::PendingRole).toBool());
        QTRY_COMPARE_WITH_TIMEOUT(offlineRequests(dir).size(), 1, 3000);
        QCOMPARE(offlineRequests(dir).first().value("params").toObject().value("item_id"), "<id:4>");
    }
    void escapeFunctionClosesTopOverlay() {
        QTemporaryDir dir; Backend backend(nullptr,fake(dir)); Theme theme(dir.path());
        QQmlEngine engine; engine.rootContext()->setContextProperty("backend",&backend); engine.rootContext()->setContextProperty("theme",&theme);
        QQmlComponent component(&engine,QUrl::fromLocalFile(QStringLiteral(TEST_SOURCE_DIR "/../src/qml/Main.qml")));
        QScopedPointer<QObject> root(component.create());
        QVERIFY2(root, qPrintable(component.errorString())); root->setProperty("visible",false);
        root->setProperty("quickVisible",true); root->setProperty("helpVisible",true);
        QVariant result; QVERIFY(QMetaObject::invokeMethod(root.data(),"closeTopOverlay",Q_RETURN_ARG(QVariant,result))); QVERIFY(result.toBool());
        QCOMPARE(root->property("helpVisible").toBool(),false); QCOMPARE(root->property("quickVisible").toBool(),true);
        QVERIFY(QMetaObject::invokeMethod(root.data(),"closeTopOverlay",Q_RETURN_ARG(QVariant,result)));
        QCOMPARE(root->property("quickVisible").toBool(),false);
        QVERIFY(QMetaObject::invokeMethod(root.data(),"closeTopOverlay",Q_RETURN_ARG(QVariant,result))); QVERIFY(!result.toBool());
    }
    void weeklyGuardAndDefaultDay() {
        QTemporaryDir dir; Backend backend(nullptr,fake(dir)); Theme theme(dir.path());
        backend.reload(); QSignalSpy spy(&backend,&Backend::requestFinished); QTRY_VERIFY_WITH_TIMEOUT(spy.size()>=3,3000);
        QQmlEngine engine; engine.rootContext()->setContextProperty("backend",&backend); engine.rootContext()->setContextProperty("theme",&theme);
        QQmlComponent component(&engine,QUrl::fromLocalFile(QStringLiteral(TEST_SOURCE_DIR "/../src/qml/Main.qml")));
        QScopedPointer<QObject> root(component.create()); QVERIFY2(root,qPrintable(component.errorString())); root->setProperty("visible",false);
        QObject *entry=root->findChild<QObject *>("entryPopup"); QVERIFY(entry);
        entry->setProperty("days",QVariantList{});
        QVERIFY(QMetaObject::invokeMethod(entry,"selectRepeat",Q_ARG(QVariant,QVariant("weekly"))));
        QCOMPARE(entry->property("days").toList().size(), 1); QVERIFY(entry->property("weeklyValid").toBool());
        entry->setProperty("days",QVariantList{}); QVERIFY(!entry->property("weeklyValid").toBool());
    }
    void hijriHeaderFormatting() {
        QTemporaryDir dir; Backend b(nullptr,fake(dir)); const QString h=b.hijriHeader("2026-11-22");
        QVERIFY(h.startsWith("Sunday ")); QVERIFY(h.contains("Jumada")); QCOMPARE(b.gregorianHeader("2026-11-22"),QString("November 22, 2026"));
    }
    void statsRangeQueryAndModels() {
        QTemporaryDir dir; Backend b(nullptr,fake(dir)); QSignalSpy spy(&b,&Backend::requestFinished);
        b.loadStatsRange("2026-11-01","2026-11-30"); QTRY_COMPARE(spy.size(),1);
        QCOMPARE(logLines(dir).last(),QString("stats --from 2026-11-01 --to 2026-11-30 --json"));
        QCOMPARE(b.statsDaily()->data(b.statsDaily()->index(0, 0), StatsDailyModel::MinutesRole).toInt(),0);
        QCOMPARE(b.statsTotals()->activeDays(),1);
    }
    void statsRangeMathAndTooltip() {
        QTemporaryDir dir; Backend backend(nullptr,fake(dir)); Theme theme(dir.path());
        backend.loadStatsRange("2026-11-01","2026-11-30"); QSignalSpy statsSpy(&backend,&Backend::requestFinished); QTRY_VERIFY_WITH_TIMEOUT(statsSpy.size()>=1,3000);
        QQmlEngine engine; engine.rootContext()->setContextProperty("backend",&backend); engine.rootContext()->setContextProperty("theme",&theme);
        QQmlComponent component(&engine,QUrl::fromLocalFile(QStringLiteral(TEST_SOURCE_DIR "/../src/qml/Main.qml")));
        QScopedPointer<QObject> root(component.create()); QVERIFY2(root,qPrintable(component.errorString())); root->setProperty("visible",false);
        QVariant bounds; QVERIFY(QMetaObject::invokeMethod(root.data(),"statsBounds",Q_RETURN_ARG(QVariant,bounds),Q_ARG(QVariant,"week"),Q_ARG(QVariant,QDateTime(QDate(2026,11,22),QTime())),Q_ARG(QVariant,QDateTime()),Q_ARG(QVariant,QDateTime())));
        QCOMPARE(bounds.toMap().value("from").toString(),QString("2026-11-16")); QCOMPARE(bounds.toMap().value("to").toString(),QString("2026-11-22"));
        QVERIFY(QMetaObject::invokeMethod(root.data(),"statsBounds",Q_RETURN_ARG(QVariant,bounds),Q_ARG(QVariant,"month"),Q_ARG(QVariant,QDateTime(QDate(2026,2,15),QTime())),Q_ARG(QVariant,QDateTime()),Q_ARG(QVariant,QDateTime())));
        QCOMPARE(bounds.toMap().value("from").toString(),QString("2026-02-01")); QCOMPARE(bounds.toMap().value("to").toString(),QString("2026-02-28"));
        QVERIFY(QMetaObject::invokeMethod(root.data(),"statsBounds",Q_RETURN_ARG(QVariant,bounds),Q_ARG(QVariant,"custom"),Q_ARG(QVariant,QDateTime()),Q_ARG(QVariant,QDateTime(QDate(2026,12,2),QTime())),Q_ARG(QVariant,QDateTime(QDate(2026,11,29),QTime()))));
        QCOMPARE(bounds.toMap().value("from").toString(),QString("2026-11-29")); QCOMPARE(bounds.toMap().value("to").toString(),QString("2026-12-02"));
        QObject *bar = findByName(root.data(), "statsScroll")->property("filterBar").value<QObject *>();
        QVERIFY(bar);
        QVERIFY(QMetaObject::invokeMethod(bar, "setCustom", Q_ARG(QVariant, "2026-11-29"), Q_ARG(QVariant, "2026-12-02")));
        QVERIFY(QMetaObject::invokeMethod(root.data(), "stepStats", Q_ARG(QVariant, 1)));
        QCOMPARE(bar->property("customFrom").toString(), "2026-12-03");
        QCOMPARE(bar->property("customTo").toString(), "2026-12-06");
        QVERIFY(QMetaObject::invokeMethod(root.data(), "stepStats", Q_ARG(QVariant, -1)));
        QCOMPARE(bar->property("customTo").toString(), "2026-12-02");
        QSignalSpy edited(bar, SIGNAL(edited()));
        for (const auto &end : {"2026-02-30", "2026-04-30", "2028-11-29"}) {
            QVERIFY(QMetaObject::invokeMethod(bar, "setCustom", Q_ARG(QVariant, "2026-11-29"), Q_ARG(QVariant, end)));
            QVERIFY(!bar->property("rangeError").toString().isEmpty());
        }
        QCOMPARE(edited.size(), 0);
        QCOMPARE(bar->property("customFrom").toString(), "2026-11-29");
        QVariant stepped;
        QVERIFY(QMetaObject::invokeMethod(root.data(),"monthStep",Q_RETURN_ARG(QVariant,stepped),Q_ARG(QVariant,QDateTime(QDate(2024,1,31),QTime())),Q_ARG(QVariant,1)));
        QCOMPARE(stepped.toDateTime().date(),QDate(2024,2,29));
        QVERIFY(QMetaObject::invokeMethod(root.data(),"monthStep",Q_RETURN_ARG(QVariant,stepped),Q_ARG(QVariant,QDateTime(QDate(2026,3,31),QTime())),Q_ARG(QVariant,-1)));
        QCOMPARE(stepped.toDateTime().date(),QDate(2026,2,28));
        QVERIFY(QMetaObject::invokeMethod(root.data(),"monthStep",Q_RETURN_ARG(QVariant,stepped),Q_ARG(QVariant,QDateTime(QDate(2026,12,15),QTime())),Q_ARG(QVariant,1)));
        QCOMPARE(stepped.toDateTime().date(),QDate(2027,1,15));
        QVERIFY(QMetaObject::invokeMethod(root.data(),"monthStep",Q_RETURN_ARG(QVariant,stepped),Q_ARG(QVariant,QDateTime(QDate(2026,1,15),QTime())),Q_ARG(QVariant,-1)));
        QCOMPARE(stepped.toDateTime().date(),QDate(2025,12,15));
    }
    void coreProjectionTextDrivesApp() {
        QTemporaryDir dir; FakeDaemon daemon(dir.filePath("salah.sock")); if (!daemon.ok()) QSKIP("AF_UNIX unavailable in sandbox");
        QJsonObject day = fixture("day");
        QJsonObject stats = fixture("stats");
        const QJsonObject preview = fixture("item_preview");
        daemon.setHandler([day, stats](const QJsonObject &request, QLocalSocket *socket, FakeDaemon *server) {
            const QString method = request.value("method").toString();
            if (method == "day.get") server->respond(socket, request, day);
            else if (method == "stats.get") server->respond(socket, request, stats);
            else if (method == "config.get") server->respond(socket, request, QJsonObject{{"sleep_time", "23:00"}, {"location", "Tashkent"}, {"latitude", 41.2}, {"longitude", 69.2}, {"timezone_offset", 5}, {"method", "uzbekistan"}, {"asr", "hanafi"}, {"auto_location", true}, {"last_location_provider", QJsonValue::Null}, {"last_location_sync", QJsonValue::Null}});
            else if (method == "item.preview") server->respond(socket, request, fixture("item_preview"));
            else server->respond(socket, request, QJsonObject{});
        });
        Backend backend(nullptr, QString(), 3000, daemon_path(dir));
        QSignalSpy spy(&backend, &Backend::requestFinished);
        backend.reload(); QTRY_COMPARE_WITH_TIMEOUT(spy.size(), 4, 3000);
        const int row = timelineItem(backend.dayTimeline(), "<id:4>");
        QVERIFY(row >= 0);
        auto role = [&](int r) { return backend.dayTimeline()->data(backend.dayTimeline()->index(row, 0), r); };
        QCOMPARE(role(DayTimelineModel::PlannedMinutesRole).toInt(), 30);
        QCOMPARE(role(DayTimelineModel::ActualMinutesRole).toInt(), 25);
        QCOMPARE(role(DayTimelineModel::SessionsRole).toInt(), 1);
        QVERIFY(!role(DayTimelineModel::ProjectColorRole).toString().isEmpty());
        backend.loadStatsRange("2031-05-08", "2031-05-14");
        QTRY_COMPARE_WITH_TIMEOUT(spy.size(), 5, 3000);
        const QVariantList series = backend.statsData().value("series").toList();
        QVERIFY(!series.isEmpty());
        QCOMPARE(series.first().toMap().value("metric_id").toString(), QString("minutes"));

        auto decodedDay = Dto::decode<Dto::DayPlan>(day);
        QVERIFY(decodedDay);
        QVERIFY(!decodedDay.value->blocks.empty());
        auto decodedStats = Dto::decode<Dto::Stats>(stats);
        QVERIFY(decodedStats);
        QVERIFY(!decodedStats.value->json.value("series").toArray().isEmpty());
        auto decodedPreview = Dto::decode<Dto::Preview>(preview);
        QVERIFY(decodedPreview);
        QCOMPARE(decodedPreview.value->occurrences_this_month, 8);

        Theme theme(dir.path());
        QQmlEngine engine; engine.rootContext()->setContextProperty("backend", &backend);
        engine.rootContext()->setContextProperty("theme", &theme);
        QQmlComponent component(&engine, QUrl::fromLocalFile(QStringLiteral(TEST_SOURCE_DIR "/../src/qml/Main.qml")));
        QScopedPointer<QObject> root(component.create()); QVERIFY2(root, qPrintable(component.errorString()));
        root->setProperty("visible", true);
        QVERIFY(QMetaObject::invokeMethod(root.data(), "syncTimeline"));
        QTest::qWait(150);
        QStringList labels;
        for (QObject *object : root->findChildren<QObject *>())
            if (object->property("text").isValid()) labels << object->property("text").toString();
        QTRY_VERIFY_WITH_TIMEOUT(!backend.busy(), 3000);
        QTest::qWait(100);
        const int beforeReload = spy.size();
        backend.reload();
        QTRY_VERIFY_WITH_TIMEOUT(spy.size() >= beforeReload + 4, 3000);
        QTest::qWait(200);

        QQmlComponent cardComponent(&engine, QUrl::fromLocalFile(QStringLiteral(TEST_SOURCE_DIR "/../src/qml/today/ItemCard.qml")));
        QScopedPointer<QObject> card(cardComponent.createWithInitialProperties(
            {{"win", QVariant::fromValue(root.data())},
             {"itemId", role(DayTimelineModel::ItemIdRole)},
             {"title", role(DayTimelineModel::TitleRole)},
             {"state", role(DayTimelineModel::StateRole)},
             {"detailText", role(DayTimelineModel::DetailTextRole)},
             {"pending", role(DayTimelineModel::PendingRole)},
             {"projectColor", role(DayTimelineModel::ProjectColorRole)},
             {"plannedMinutes", role(DayTimelineModel::PlannedMinutesRole)},
             {"actualMinutes", role(DayTimelineModel::ActualMinutesRole)},
             {"sessions", role(DayTimelineModel::SessionsRole)}}));
        QVERIFY2(card, qPrintable(cardComponent.errorString()));
        QTest::qWait(50);
        QVERIFY(hasLabelText(card.data(), "1 session"));
        QVERIFY(hasLabelText(card.data(), "25 / 30 min · Daily"));

        backend.previewItem(QVariantMap{{"block", "asr"}, {"repeat", "weekly"},
            {"weekdays", QVariantList{"mon", "wed", "fri"}}, {"planned_minutes", 30}});
        QTRY_COMPARE_WITH_TIMEOUT(backend.preview()->scheduleText(), QString("Mon, Wed, Fri"), 3000);
        QObject *entry = root->findChild<QObject *>("entryPopup"); QVERIFY(entry);
        root->setProperty("entryVisible", true); entry->setProperty("visible", true);
        QTRY_VERIFY_WITH_TIMEOUT(hasLabelText(root.data(), "Mon, Wed, Fri"), 3000);
        QVERIFY(hasLabelText(root.data(), "May 14, 2031"));
        root->setProperty("visible", false);
    }

    void timelineDragIntoEmptyBlockShowsGapAndSendsAnchors() {
        QTemporaryDir dir; FakeDaemon daemon(dir.filePath("salah.sock")); if (!daemon.ok()) QSKIP("AF_UNIX unavailable in sandbox");
        QJsonObject day = dragDay();
        daemon.setHandler([day](const QJsonObject &request, QLocalSocket *socket, FakeDaemon *server) mutable {
            if (request.value("method").toString() == "item.move") {
                const QJsonObject params = request.value("params").toObject();
                day = movedDay(day, params);
                server->respond(socket, request, QJsonObject{
                    {"revision", 101}, {"op_id", params.value("op_id")},
                    {"changed", QJsonObject{{"items", QJsonArray{}}, {"sessions", QJsonArray{}},
                                            {"projects", QJsonArray{}}, {"tags", QJsonArray{}},
                                            {"metrics", QJsonArray{}}, {"marks", QJsonArray{}},
                                            {"deleted", QJsonArray{}}}}});
                return;
            }
            const QString method = request.value("method").toString();
            if (method == "day.get") server->respond(socket, request, day);
            else if (method == "stats.get") server->respond(socket, request, fixture("stats"));
            else if (method == "config.get") server->respond(socket, request, QJsonObject{{"sleep_time", "23:00"}, {"location", "Tashkent"}, {"latitude", 41.2}, {"longitude", 69.2}, {"timezone_offset", 5}, {"method", "uzbekistan"}, {"asr", "hanafi"}, {"auto_location", true}, {"last_location_provider", QJsonValue::Null}, {"last_location_sync", QJsonValue::Null}});
            else server->respond(socket, request, QJsonObject{});
        });
        Backend backend(nullptr, QString(), 3000, daemon_path(dir));
        QSignalSpy spy(&backend, &Backend::requestFinished);
        backend.reload(); QTRY_COMPARE_WITH_TIMEOUT(spy.size(), 4, 3000);

        Theme theme(dir.path());
        QQmlEngine engine; engine.rootContext()->setContextProperty("backend", &backend);
        engine.rootContext()->setContextProperty("theme", &theme);
        QQmlComponent component(&engine, QUrl(QStringLiteral("qrc:/qml/Main.qml")));
        QScopedPointer<QObject> root(component.create());
        QVERIFY2(root, qPrintable(component.errorString()));
        auto *window = qobject_cast<QQuickWindow *>(root.data()); QVERIFY(window);
        window->show(); window->setWidth(1440); window->setHeight(1600);
        waitForBackendIdle(backend);
        auto *list = timelineView(root.data()); QVERIFY(list);
QTRY_VERIFY_WITH_TIMEOUT(itemDelegate(list, "<id:4>") != nullptr, 3000);
        auto *model = backend.dayTimeline();
        const QStringList before = timelineKeys(model);
const int original = model->indexOfItem("<id:4>");
        const int secondOriginal = model->indexOfItem("fajr-2");
        const int dhuhrBefore = rowForKey(model, "header:dhuhr");
        QVERIFY(original >= 0); QVERIFY(secondOriginal > original); QVERIFY(dhuhrBefore > secondOriginal);
auto *card = itemDelegate(list, "<id:4>"); QVERIFY(card);
        auto *handle = dragHandle(card); QVERIFY(handle);
        auto *target = rowDelegate(list, dhuhrBefore); QVERIFY(target);
        const QPoint targetPoint = sceneCenter(target);

        QTest::mousePress(window, Qt::LeftButton, Qt::NoModifier, sceneCenter(handle));
        QTRY_VERIFY_WITH_TIMEOUT(root->property("dragging").toBool(), 1000);
        QTest::mouseMove(window, targetPoint);
        QTRY_VERIFY_WITH_TIMEOUT(model->indexOfItem("<id:4>") != original, 1000);
        QTest::qWait(200);

        const int moved = model->indexOfItem("<id:4>");
        QCOMPARE(moved, rowForKey(model, "header:dhuhr") + 1);
        QCOMPARE(model->kindAt(moved), QString("item"));
        QCOMPARE(model->keyAt(moved + 1), QString("add:dhuhr"));
        QCOMPARE(model->rowCount(), before.size());
        int occurrences = 0;
        for (int row = 0; row < model->rowCount(); ++row)
            if (model->itemIdAt(row) == "<id:4>") ++occurrences;
        QCOMPARE(occurrences, 1);
        QCOMPARE(model->indexOfItem("fajr-2"), secondOriginal - 1);

        QTest::mouseRelease(window, Qt::LeftButton, Qt::NoModifier,
                            sceneCenter(rowDelegate(list, rowForKey(model, "header:dhuhr"))));
        QTRY_COMPARE_WITH_TIMEOUT(requestCount(daemon, "item.move"), 1, 3000);
        const QJsonObject params = lastRequest(daemon, "item.move").value("params").toObject();
        QCOMPARE(params.value("id").toString(), QString("<id:4>"));
        QCOMPARE(params.value("block").toString(), QString("dhuhr"));
        QCOMPARE(params.value("index").toInt(), 0);
        QVERIFY(!params.contains("after_id"));
        QVERIFY(!params.contains("before_id"));
        QTRY_COMPARE_WITH_TIMEOUT(model->blockAt(model->indexOfItem("<id:4>")), QString("dhuhr"), 3000);
    }

    void timelineDragWithinBlockSendsAfterAndBeforeAnchors() {
        QTemporaryDir dir; FakeDaemon daemon(dir.filePath("salah.sock")); if (!daemon.ok()) QSKIP("AF_UNIX unavailable in sandbox");
        QJsonObject day = dragDay();
        daemon.setHandler([day](const QJsonObject &request, QLocalSocket *socket, FakeDaemon *server) mutable {
            if (request.value("method").toString() == "item.move") {
                const QJsonObject params = request.value("params").toObject();
                day = movedDay(day, params);
                server->respond(socket, request, QJsonObject{
                    {"revision", 101}, {"op_id", params.value("op_id")},
                    {"changed", QJsonObject{{"items", QJsonArray{}}, {"sessions", QJsonArray{}},
                                            {"projects", QJsonArray{}}, {"tags", QJsonArray{}},
                                            {"metrics", QJsonArray{}}, {"marks", QJsonArray{}},
                                            {"deleted", QJsonArray{}}}}});
                return;
            }
            const QString method = request.value("method").toString();
            if (method == "day.get") server->respond(socket, request, day);
            else if (method == "stats.get") server->respond(socket, request, fixture("stats"));
            else if (method == "config.get") server->respond(socket, request, QJsonObject{{"sleep_time", "23:00"}, {"location", "Tashkent"}, {"latitude", 41.2}, {"longitude", 69.2}, {"timezone_offset", 5}, {"method", "uzbekistan"}, {"asr", "hanafi"}, {"auto_location", true}, {"last_location_provider", QJsonValue::Null}, {"last_location_sync", QJsonValue::Null}});
            else server->respond(socket, request, QJsonObject{});
        });
        Backend backend(nullptr, QString(), 3000, daemon_path(dir));
        QSignalSpy spy(&backend, &Backend::requestFinished);
        backend.reload(); QTRY_COMPARE_WITH_TIMEOUT(spy.size(), 4, 3000);

        Theme theme(dir.path());
        QQmlEngine engine; engine.rootContext()->setContextProperty("backend", &backend);
        engine.rootContext()->setContextProperty("theme", &theme);
        QQmlComponent component(&engine, QUrl(QStringLiteral("qrc:/qml/Main.qml")));
        QScopedPointer<QObject> root(component.create());
        QVERIFY2(root, qPrintable(component.errorString()));
        auto *window = qobject_cast<QQuickWindow *>(root.data()); QVERIFY(window);
        window->show(); window->setWidth(1440); window->setHeight(1600);
        waitForBackendIdle(backend);
        auto *list = timelineView(root.data()); QVERIFY(list);
QTRY_VERIFY_WITH_TIMEOUT(itemDelegate(list, "<id:4>") != nullptr, 3000);
        auto *model = backend.dayTimeline();
        const int id1Before = model->indexOfItem("<id:4>");
        const int id2Before = model->indexOfItem("fajr-2");
        QVERIFY(id1Before >= 0); QVERIFY(id2Before > id1Before);

auto *card = itemDelegate(list, "<id:4>"); QVERIFY(card);
        auto *handle = dragHandle(card); QVERIFY(handle);
        auto *target = rowDelegate(list, id2Before); QVERIFY(target);
        QTest::mousePress(window, Qt::LeftButton, Qt::NoModifier, sceneCenter(handle));
        QTRY_VERIFY_WITH_TIMEOUT(root->property("dragging").toBool(), 1000);
        QTest::mouseMove(window, sceneCenter(target, 0.8));
        QTRY_VERIFY_WITH_TIMEOUT(model->indexOfItem("<id:4>") > rowForKey(model, "item:fajr-2"), 1000);
        QCOMPARE(model->indexOfItem("<id:4>"), rowForKey(model, "item:fajr-2") + 1);
        QTest::qWait(200);
        QTest::mouseRelease(window, Qt::LeftButton, Qt::NoModifier,
                            sceneCenter(rowDelegate(list, model->indexOfItem("<id:4>"))));
        QTRY_COMPARE_WITH_TIMEOUT(requestCount(daemon, "item.move"), 1, 3000);
        QJsonObject params = lastRequest(daemon, "item.move").value("params").toObject();
        QCOMPARE(params.value("id").toString(), QString("<id:4>"));
        QCOMPARE(params.value("block").toString(), QString("fajr"));
        QCOMPARE(params.value("after_id").toString(), QString("fajr-2"));
        QVERIFY(!params.contains("before_id"));
        QTest::qWait(100);

        card = itemDelegate(list, "<id:4>"); QVERIFY(card);
        handle = dragHandle(card); QVERIFY(handle);
        const int id1Now = model->indexOfItem("<id:4>");
        const int id2Now = model->indexOfItem("fajr-2");
        QCOMPARE(id2Now, id1Now - 1);
        QTest::mousePress(window, Qt::LeftButton, Qt::NoModifier, sceneCenter(handle));
        QTRY_VERIFY_WITH_TIMEOUT(root->property("dragging").toBool(), 1000);
        QTest::mouseMove(window, sceneCenter(rowDelegate(list, id2Now), 0.2));
        QTRY_VERIFY_WITH_TIMEOUT(model->indexOfItem("<id:4>") < rowForKey(model, "item:fajr-2"), 1000);
        QTest::qWait(200);
        QTest::mouseRelease(window, Qt::LeftButton, Qt::NoModifier,
                            sceneCenter(rowDelegate(list, model->indexOfItem("<id:4>"))));
        QTRY_COMPARE_WITH_TIMEOUT(requestCount(daemon, "item.move"), 2, 3000);
        params = lastRequest(daemon, "item.move").value("params").toObject();
        QCOMPARE(params.value("id").toString(), QString("<id:4>"));
        QCOMPARE(params.value("block").toString(), QString("fajr"));
        QCOMPARE(params.value("before_id").toString(), QString("fajr-2"));
        QVERIFY(!params.contains("after_id"));
    }

    void timelineDragEscapeCancelsAndRestoresOrder() {
        QTemporaryDir dir; FakeDaemon daemon(dir.filePath("salah.sock")); if (!daemon.ok()) QSKIP("AF_UNIX unavailable in sandbox");
        daemon.setHandler(readHandler(dragDay()));
        Backend backend(nullptr, QString(), 3000, daemon_path(dir));
        QSignalSpy spy(&backend, &Backend::requestFinished);
        backend.reload(); QTRY_COMPARE_WITH_TIMEOUT(spy.size(), 4, 3000);

        Theme theme(dir.path());
        QQmlEngine engine; engine.rootContext()->setContextProperty("backend", &backend);
        engine.rootContext()->setContextProperty("theme", &theme);
        QQmlComponent component(&engine, QUrl(QStringLiteral("qrc:/qml/Main.qml")));
        QScopedPointer<QObject> root(component.create());
        QVERIFY2(root, qPrintable(component.errorString()));
        auto *window = qobject_cast<QQuickWindow *>(root.data()); QVERIFY(window);
        window->show(); window->setWidth(1440); window->setHeight(1600);
        window->requestActivate();
        waitForBackendIdle(backend);
        auto *list = timelineView(root.data()); QVERIFY(list);
QTRY_VERIFY_WITH_TIMEOUT(itemDelegate(list, "<id:5>") != nullptr, 3000);
        auto *model = backend.dayTimeline();
        const QStringList before = timelineKeys(model);
const int original = model->indexOfItem("<id:5>");
const int targetRow = model->indexOfItem("<id:4>");
        QVERIFY(original > targetRow);

auto *card = itemDelegate(list, "<id:5>"); QVERIFY(card);
        auto *handle = dragHandle(card); QVERIFY(handle);
        QTest::mousePress(window, Qt::LeftButton, Qt::NoModifier, sceneCenter(handle));
        QTRY_VERIFY_WITH_TIMEOUT(root->property("dragging").toBool(), 1000);
        QTest::mouseMove(window, sceneCenter(rowDelegate(list, targetRow)));
        QTRY_VERIFY_WITH_TIMEOUT(model->indexOfItem("<id:5>") != original, 1000);
        QTest::qWait(200);

        QTest::keyClick(window, Qt::Key_Escape);
        QTRY_VERIFY_WITH_TIMEOUT(!root->property("dragging").toBool(), 3000);
        QCOMPARE(timelineKeys(model), before);
        QTest::mouseRelease(window, Qt::LeftButton, Qt::NoModifier,
                            sceneCenter(rowDelegate(list, targetRow)));
        QTest::qWait(100);
        QCOMPARE(requestCount(daemon, "item.move"), 0);
    }

    void timelineDragFailedMoveRestoresServerOrder() {
        QTemporaryDir dir; FakeDaemon daemon(dir.filePath("salah.sock")); if (!daemon.ok()) QSKIP("AF_UNIX unavailable in sandbox");
        const QJsonObject day = dragDay();
        auto reads = readHandler(day);
        daemon.setHandler([reads](const QJsonObject &request, QLocalSocket *socket, FakeDaemon *server) {
            if (request.value("method").toString() == "item.move") {
                server->respondError(socket, request, -32000, "test", "move rejected");
                return;
            }
            reads(request, socket, server);
        });
        Backend backend(nullptr, QString(), 3000, daemon_path(dir));
        QSignalSpy spy(&backend, &Backend::requestFinished);
        backend.reload(); QTRY_COMPARE_WITH_TIMEOUT(spy.size(), 4, 3000);

        Theme theme(dir.path());
        QQmlEngine engine; engine.rootContext()->setContextProperty("backend", &backend);
        engine.rootContext()->setContextProperty("theme", &theme);
        QQmlComponent component(&engine, QUrl(QStringLiteral("qrc:/qml/Main.qml")));
        QScopedPointer<QObject> root(component.create());
        QVERIFY2(root, qPrintable(component.errorString()));
        auto *window = qobject_cast<QQuickWindow *>(root.data()); QVERIFY(window);
        window->show(); window->setWidth(1440); window->setHeight(1600);
        waitForBackendIdle(backend);
        auto *list = timelineView(root.data()); QVERIFY(list);
QTRY_VERIFY_WITH_TIMEOUT(itemDelegate(list, "<id:4>") != nullptr, 3000);
        auto *model = backend.dayTimeline();
        const QStringList before = timelineKeys(model);
const int original = model->indexOfItem("<id:4>");
        const int dhuhrRow = rowForKey(model, "header:dhuhr");
        QVERIFY(original >= 0); QVERIFY(dhuhrRow > original);

auto *card = itemDelegate(list, "<id:4>"); QVERIFY(card);
        auto *handle = dragHandle(card); QVERIFY(handle);
        QTest::mousePress(window, Qt::LeftButton, Qt::NoModifier, sceneCenter(handle));
        QTRY_VERIFY_WITH_TIMEOUT(root->property("dragging").toBool(), 1000);
        QTest::mouseMove(window, sceneCenter(rowDelegate(list, dhuhrRow)));
        QTRY_VERIFY_WITH_TIMEOUT(model->indexOfItem("<id:4>") != original, 1000);
        QTest::qWait(200);
        QTest::mouseRelease(window, Qt::LeftButton, Qt::NoModifier,
                            sceneCenter(rowDelegate(list, rowForKey(model, "header:dhuhr"))));
        QTRY_COMPARE_WITH_TIMEOUT(requestCount(daemon, "item.move"), 1, 3000);
        QTRY_VERIFY_WITH_TIMEOUT(backend.error().contains("move rejected"), 3000);
        QTRY_COMPARE_WITH_TIMEOUT(timelineKeys(model), before, 3000);
QCOMPARE(model->indexOfItem("<id:4>"), original);
    }

    void timelineDragClampsAboveAndBelowTheBlocks() {
        QTemporaryDir dir; FakeDaemon daemon(dir.filePath("salah.sock")); if (!daemon.ok()) QSKIP("AF_UNIX unavailable in sandbox");
        daemon.setHandler(readHandler(dragDay()));
        Backend backend(nullptr, QString(), 3000, daemon_path(dir));
        QSignalSpy spy(&backend, &Backend::requestFinished);
        backend.reload(); QTRY_COMPARE_WITH_TIMEOUT(spy.size(), 4, 3000);

        Theme theme(dir.path());
        QQmlEngine engine; engine.rootContext()->setContextProperty("backend", &backend);
        engine.rootContext()->setContextProperty("theme", &theme);
        QQmlComponent component(&engine, QUrl(QStringLiteral("qrc:/qml/Main.qml")));
        QScopedPointer<QObject> root(component.create());
        QVERIFY2(root, qPrintable(component.errorString()));
        auto *window = qobject_cast<QQuickWindow *>(root.data()); QVERIFY(window);
        window->show(); window->setWidth(1440); window->setHeight(1600);
        window->requestActivate();
        waitForBackendIdle(backend);
        auto *list = timelineView(root.data()); QVERIFY(list);
QTRY_VERIFY_WITH_TIMEOUT(itemDelegate(list, "<id:4>") != nullptr, 3000);
        auto *model = backend.dayTimeline();
        const QStringList before = timelineKeys(model);
const int original = model->indexOfItem("<id:4>");
        QVERIFY(original >= 0);

        auto *card = itemDelegate(list, "<id:4>"); QVERIFY(card);
        auto *handle = dragHandle(card); QVERIFY(handle);
        QTest::mousePress(window, Qt::LeftButton, Qt::NoModifier, sceneCenter(handle));
        QTRY_VERIFY_WITH_TIMEOUT(root->property("dragging").toBool(), 1000);

        QTest::mouseMove(window, list->mapToScene(QPointF(10, -20)).toPoint());
        QTest::qWait(200);
        QTRY_COMPARE_WITH_TIMEOUT(model->indexOfItem("<id:4>"),
                                  rowForKey(model, "header:night") + 1, 1000);
        const int clampedAbove = model->indexOfItem("<id:4>");
        QCOMPARE(model->kindAt(clampedAbove), QString("item"));

        const int sunrise = rowForKey(model, "marker:sunrise");
        QVERIFY(sunrise >= 0);
        QTest::mouseMove(window, sceneCenter(rowDelegate(list, sunrise)));
        QTest::qWait(200);
        QCOMPARE(model->indexOfItem("<id:4>"), clampedAbove);
        QVERIFY(model->kindAt(clampedAbove) != QString("marker"));

        QTest::mouseMove(window, list->mapToScene(QPointF(10, list->height() - 1)).toPoint());
        QTest::qWait(200);
        QTRY_COMPARE_WITH_TIMEOUT(model->indexOfItem("<id:4>"),
                                  rowForKey(model, "add:isha") - 1, 1000);
        const int clampedBelow = model->indexOfItem("<id:4>");
        const int addIsha = rowForKey(model, "add:isha");
        QVERIFY(addIsha >= 0);
        QCOMPARE(clampedBelow, addIsha - 1);
        QCOMPARE(model->keyAt(clampedBelow + 1), QString("add:isha"));
        const int sleep = rowForKey(model, "marker:sleep");
        QVERIFY(sleep > addIsha);
        QTest::mouseMove(window, sceneCenter(rowDelegate(list, sleep)));
        QTest::qWait(200);
        QCOMPARE(model->indexOfItem("<id:4>"), clampedBelow);
        QCOMPARE(model->keyAt(clampedBelow + 1), QString("add:isha"));

        QTest::keyClick(window, Qt::Key_Escape);
        QTRY_VERIFY_WITH_TIMEOUT(!root->property("dragging").toBool(), 3000);
        QCOMPARE(timelineKeys(model), before);
        QTest::mouseRelease(window, Qt::LeftButton, Qt::NoModifier,
                            sceneCenter(rowDelegate(list, original)));
        QTest::qWait(100);
        QCOMPARE(requestCount(daemon, "item.move"), 0);
    }

    void dayTimelineModelDiffsRowsInPlace() {
        DayTimelineModel model;
        QAbstractItemModelTester tester(&model, QAbstractItemModelTester::FailureReportingMode::QtTest);
        auto make = [](DayTimelineModel::Kind kind, const QString &key, const QString &title) {
            DayTimelineModel::Row row;
            row.kind = kind;
            row.key = key;
            row.block = "fajr";
            row.itemId = key;
            row.title = title;
            row.state = "open";
            row.measure = "check";
            row.repeat = "daily";
            return row;
        };
        QVector<DayTimelineModel::Row> rows{
            make(DayTimelineModel::Kind::Header, "header:fajr", ""),
            make(DayTimelineModel::Kind::Item, "item:a", "A"),
            make(DayTimelineModel::Kind::Item, "item:b", "B"),
            make(DayTimelineModel::Kind::Add, "add:fajr", "")};
        model.setRows(rows);
        QCOMPARE(model.rowCount(), 4);

        QSignalSpy changed(&model, &QAbstractItemModel::dataChanged);
        QSignalSpy inserted(&model, &QAbstractItemModel::rowsInserted);
        QSignalSpy removed(&model, &QAbstractItemModel::rowsRemoved);
        QSignalSpy moved(&model, &QAbstractItemModel::rowsMoved);
        QSignalSpy reset(&model, &QAbstractItemModel::modelReset);

        rows[1].title = "A changed";
        model.setRows(rows);
        QCOMPARE(changed.size(), 1);
        const QList<QVariant> change = changed.takeFirst();
        QCOMPARE(change.at(0).toModelIndex().row(), 1);
        QCOMPARE(change.at(1).toModelIndex().row(), 1);
        QVERIFY(change.at(2).value<QList<int>>().contains(DayTimelineModel::TitleRole));

        rows.insert(3, make(DayTimelineModel::Kind::Item, "item:c", "C"));
        model.setRows(rows);
        QCOMPARE(inserted.size(), 1);
        QCOMPARE(inserted.takeFirst().at(1).toInt(), 3);

        rows.move(3, 1);
        model.setRows(rows);
        QCOMPARE(moved.size(), 1);

        rows.removeAt(1);
        model.setRows(rows);
        QCOMPARE(removed.size(), 1);
        QCOMPARE(reset.size(), 0);
        QCOMPARE(model.indexOfItem("b") >= 0, true);
    }

    void prayerSeriesDailyAndStatsModelsReportDiffs() {
        PrayerModel prayers;
        QAbstractItemModelTester prayerTester(&prayers, QAbstractItemModelTester::FailureReportingMode::QtTest);
        QVector<PrayerModel::Row> prayerRows;
        for (const QString &id : {"fajr", "dhuhr", "asr", "maghrib", "isha"}) {
            PrayerModel::Row row;
            row.prayerId = id;
            row.name = id;
            row.time = "05:00";
            prayerRows.append(row);
        }
        prayers.setRows(prayerRows);
        QSignalSpy prayerChanged(&prayers, &QAbstractItemModel::dataChanged);
        prayerRows[0].marked = true;
        prayers.setRows(prayerRows);
        QCOMPARE(prayerChanged.size(), 1);
        QCOMPARE(prayerChanged.takeFirst().at(0).toModelIndex().row(), 0);

        StatsSeriesModel series;
        QAbstractItemModelTester seriesTester(&series, QAbstractItemModelTester::FailureReportingMode::QtTest);
        series.setRows({{"2031-05-14", true, true, 25, 0}, {"2031-05-15", true, false, 0, 0}});
        QCOMPARE(series.rowCount(), 2);

        const auto stats = Dto::decode<Dto::Stats>(fixture("stats_days"));
        QVERIFY(stats);
        StatsDailyModel daily;
        QAbstractItemModelTester dailyTester(&daily, QAbstractItemModelTester::FailureReportingMode::QtTest);
        daily.setStats(*stats.value, "9999-12-31", "");
        QVERIFY(daily.rowCount() > 0);
        QSignalSpy dailyChanged(&daily, &QAbstractItemModel::dataChanged);
        QSignalSpy dailyReset(&daily, &QAbstractItemModel::modelReset);
        Dto::Stats changedStats = *stats.value;
        changedStats.daily[0].json["minutes"] = changedStats.daily[0].json.value("minutes").toInt() + 7;
        daily.setStats(changedStats, "9999-12-31", "");
        QCOMPARE(dailyChanged.size(), 1);
        QCOMPARE(dailyChanged.takeFirst().at(0).toModelIndex().row(), 0);
        QCOMPARE(dailyReset.size(), 0);

        StatsItemsModel items;
        QAbstractItemModelTester itemsTester(&items, QAbstractItemModelTester::FailureReportingMode::QtTest);
        items.setItems(stats.value->items);
        QVERIFY(items.rowCount() > 0);
        QVERIFY(!items.data(items.index(0, 0), StatsItemsModel::TitleRole).toString().isEmpty());

        RoutinesModel routines;
        QAbstractItemModelTester routinesTester(&routines, QAbstractItemModelTester::FailureReportingMode::QtTest);
        routines.setItems(rpcFixture("items_list").value("result").toArray().toVariantList());
        QCOMPARE(routines.rowCount(), 1);
        QCOMPARE(routines.data(routines.index(0, 0), RoutinesModel::RoutineRole).toMap().value("repeat"), "daily");

        QCOMPARE(stats.value->json.value("series").toArray().first().toObject().value("metric_id").toString(), QString("minutes"));
    }

    void timelineOrdersItemsByBlockAndPosition() {
        QTemporaryDir dir; FakeDaemon daemon(dir.filePath("salah.sock")); if (!daemon.ok()) QSKIP("AF_UNIX unavailable in sandbox");
        QJsonObject day = fixture("day");
        QJsonArray blocks = day.value("blocks").toArray();
        for (int b = 0; b < blocks.size(); ++b) {
            QJsonObject block = blocks[b].toObject();
            if (block.value("start").toString() != "fajr") continue;
            QJsonObject base = fixture("day").value("blocks").toArray().at(b).toObject()
                .value("items").toArray().first().toObject();
            QJsonArray ordered;
            for (int i = 0; i < 3; ++i) {
                QJsonObject item = base;
                item["id"] = QStringLiteral("fajr-%1").arg(i);
                item["title"] = QStringLiteral("Fajr %1").arg(i);
                item["position"] = i == 0 ? 2 : i == 1 ? 0 : 1;
                ordered.append(item);
            }
            block["items"] = ordered;
            blocks[b] = block;
            break;
        }
        day["blocks"] = blocks;
        daemon.setHandler(readHandler(day));
        Backend backend(nullptr, QString(), 3000, daemon_path(dir));
        QSignalSpy spy(&backend, &Backend::requestFinished);
        backend.reload(); QTRY_COMPARE_WITH_TIMEOUT(spy.size(), 4, 3000);
        QStringList ids;
        for (int row = 0; row < backend.dayTimeline()->rowCount(); ++row) {
            if (backend.dayTimeline()->data(backend.dayTimeline()->index(row, 0),
                                            DayTimelineModel::BlockRole).toString() != "fajr")
                continue;
            if (backend.dayTimeline()->data(backend.dayTimeline()->index(row, 0),
                                            DayTimelineModel::RowKindRole).toString() != "item")
                continue;
            ids << backend.dayTimeline()->data(backend.dayTimeline()->index(row, 0),
                                               DayTimelineModel::ItemIdRole).toString();
        }
        QCOMPARE(ids, QStringList({"fajr-1", "fajr-2", "fajr-0"}));
    }

    void singleRowMutationChangesOnlyThatRow() {
        QTemporaryDir dir; FakeDaemon daemon(dir.filePath("salah.sock")); if (!daemon.ok()) QSKIP("AF_UNIX unavailable in sandbox");
        QJsonObject day = fixture("day");
        QJsonObject edited;
        for (const QJsonValue &blockValue : day.value("blocks").toArray()) {
            for (const QJsonValue &itemValue : blockValue.toObject().value("items").toArray()) {
                if (itemValue.toObject().value("id").toString() == "<id:4>") edited = itemValue.toObject();
            }
        }
        QVERIFY(!edited.isEmpty());
        daemon.setHandler([day, edited](const QJsonObject &request, QLocalSocket *socket, FakeDaemon *server) mutable {
            if (request.value("method").toString() == "item.edit") {
                QJsonObject row = edited;
                row["title"] = "Mutated";
                row["version"] = 8;
                QJsonArray blocks = day.value("blocks").toArray();
                for (int b = 0; b < blocks.size(); ++b) {
                    QJsonObject block = blocks[b].toObject();
                    QJsonArray rows = block.value("items").toArray();
                    for (int i = 0; i < rows.size(); ++i) {
                        if (rows[i].toObject().value("id").toString() != "<id:4>") continue;
                        rows[i] = row; block["items"] = rows; blocks[b] = block;
                    }
                }
                day["blocks"] = blocks;
                QJsonObject itemView = fixture("item_edit").value("changed").toObject().value("items").toArray().first().toObject();
                itemView["id"] = "<id:4>"; itemView["title"] = "Mutated"; itemView["version"] = 8;
                const QJsonObject changed{{"items", QJsonArray{itemView}}, {"sessions", QJsonArray{}},
                                          {"projects", QJsonArray{}}, {"tags", QJsonArray{}},
                                          {"metrics", QJsonArray{}}, {"marks", QJsonArray{}},
                                          {"deleted", QJsonArray{}}};
                server->respond(socket, request, QJsonObject{
                    {"revision", 101}, {"op_id", request.value("params").toObject().value("op_id")},
                    {"changed", changed}});
                return;
            }
            const QString method = request.value("method").toString();
            if (method == "day.get") server->respond(socket, request, day);
            else if (method == "stats.get") server->respond(socket, request, fixture("stats"));
            else if (method == "config.get") server->respond(socket, request, QJsonObject{{"sleep_time", "23:00"}, {"location", "Tashkent"}, {"latitude", 41.2}, {"longitude", 69.2}, {"timezone_offset", 5}, {"method", "uzbekistan"}, {"asr", "hanafi"}, {"auto_location", true}, {"last_location_provider", QJsonValue::Null}, {"last_location_sync", QJsonValue::Null}});
            else server->respond(socket, request, QJsonObject{});
        });
        Backend backend(nullptr, QString(), 3000, daemon_path(dir));
        QSignalSpy spy(&backend, &Backend::requestFinished);
        backend.reload(); QTRY_COMPARE_WITH_TIMEOUT(spy.size(), 4, 3000);
        QSignalSpy changed(backend.dayTimeline(), &QAbstractItemModel::dataChanged);
        QSignalSpy reset(backend.dayTimeline(), &QAbstractItemModel::modelReset);
        QVariantMap item = itemEditMap(backend, "<id:4>");
        item["title"] = "Mutated";
        backend.saveItem(item);
        QTRY_VERIFY_WITH_TIMEOUT(timelineItem(backend.dayTimeline(), "<id:4>") >= 0, 3000);
        QTRY_VERIFY_WITH_TIMEOUT(backend.dayTimeline()->data(
            backend.dayTimeline()->index(timelineItem(backend.dayTimeline(), "<id:4>"), 0),
            DayTimelineModel::TitleRole).toString() == "Mutated", 3000);
        QVERIFY(changed.size() >= 1);
        for (const QList<QVariant> &args : changed) {
            QCOMPARE(args.at(0).toModelIndex().row(), args.at(1).toModelIndex().row());
        }
        QCOMPARE(reset.size(), 0);
    }

    void settingsListsAreSeparateAndEntitySavesSendFullFields() {
        QTemporaryDir dir; FakeDaemon daemon(dir.filePath("salah.sock")); if (!daemon.ok()) QSKIP("AF_UNIX unavailable in sandbox");
        daemon.setHandler(trackingHandler(trackingState()));
        Backend backend(nullptr, QString(), 3000, daemon_path(dir));
        QSignalSpy settings(&backend, &Backend::settingsChanged);
        backend.loadSettings();
        // The three lists used to share one coalescing key and all received
        // the projects list.
        QTRY_COMPARE_WITH_TIMEOUT(settings.size(), 4, 3000);
        QCOMPARE(backend.projects().size(), 4);
        QCOMPARE(backend.epics().size(), 5);
        QCOMPARE(backend.tags().size(), 3);
        QCOMPARE(backend.metrics().size(), 7);
        QCOMPARE(backend.tags().first().toMap().value("name").toString(), QString("Faith"));
        QCOMPARE(backend.metrics().first().toMap().value("id").toString(), QString("focus"));

        QSignalSpy saved(&backend, &Backend::entitySaved);
        backend.saveEntity("project", QVariantMap{
            {"name", "Reading"}, {"color", "#26a69a"}, {"note", ""},
            {"tag_ids", QVariantList{"learning"}},
            {"metrics", QVariantList{QVariantMap{{"metric_id", "focus"}, {"required", true}},
                                     QVariantMap{{"metric_id", "pages"}, {"required", false}}}}});
        QTRY_COMPARE_WITH_TIMEOUT(saved.size(), 1, 3000);
        QCOMPARE(saved.first().at(0).toString(), QString("project"));
        QCOMPARE(saved.first().at(1).toString(), QString("new-project"));
        const QJsonObject add = lastRequest(daemon, "project.add").value("params").toObject();
        QCOMPARE(add.value("name").toString(), QString("Reading"));
        QCOMPARE(add.value("tag_ids").toArray(), QJsonArray{"learning"});
        const QJsonArray metrics = add.value("metrics").toArray();
        QCOMPARE(metrics.size(), 2);
        QCOMPARE(metrics.at(0).toObject().value("metric_id").toString(), QString("focus"));
        QCOMPARE(metrics.at(0).toObject().value("required").toBool(), true);
        QCOMPARE(metrics.at(1).toObject().value("required").toBool(), false);
        QVERIFY(!add.value("op_id").toString().isEmpty());

        backend.saveEntity("project", QVariantMap{{"id", "quran"}, {"archived", true}});
        QTRY_COMPARE_WITH_TIMEOUT(saved.size(), 2, 3000);
        const QJsonObject archive = lastRequest(daemon, "project.edit").value("params").toObject();
        QCOMPARE(archive.value("id").toString(), QString("quran"));
        QCOMPARE(archive.value("archived").toBool(), true);

        backend.saveEntity("metric", QVariantMap{{"name", "Verses"}, {"unit", "verses"}, {"kind", "count"}, {"rollup", "sum"}});
        QTRY_COMPARE_WITH_TIMEOUT(saved.size(), 3, 3000);
        QCOMPARE(lastRequest(daemon, "metric.add").value("params").toObject().value("kind").toString(), QString("count"));

        backend.removeTag("health");
        QTRY_COMPARE_WITH_TIMEOUT(saved.size(), 4, 3000);
        QCOMPARE(lastRequest(daemon, "tag.remove").value("params").toObject().value("id").toString(), QString("health"));
        QCOMPARE(saved.last().at(1).toString(), QString());
        QVERIFY(backend.error().isEmpty());
    }
    void itemEditorPicksAndCreatesProjects() {
        QTemporaryDir dir; FakeDaemon daemon(dir.filePath("salah.sock")); if (!daemon.ok()) QSKIP("AF_UNIX unavailable in sandbox");
        daemon.setHandler(trackingHandler(trackingState()));
        Backend backend(nullptr, QString(), 3000, daemon_path(dir));
        QSignalSpy spy(&backend, &Backend::requestFinished);
        backend.reload(); QTRY_VERIFY_WITH_TIMEOUT(spy.size() >= 3, 3000);
        ItemDraft *draft = backend.itemForId("quran");
        QCOMPARE(draft->projectId(), QString("quran"));
        QCOMPARE(draft->plannedMinutes(), 30);
        Theme theme(dir.path());
        QQmlEngine engine; engine.rootContext()->setContextProperty("backend", &backend);
        engine.rootContext()->setContextProperty("theme", &theme);
        QQmlComponent component(&engine, QUrl::fromLocalFile(QStringLiteral(TEST_SOURCE_DIR "/../src/qml/Main.qml")));
        QScopedPointer<QObject> root(component.create()); QVERIFY2(root, qPrintable(component.errorString()));
        root->setProperty("visible", false);
        QTRY_COMPARE_WITH_TIMEOUT(backend.projects().size(), 4, 3000);
        QVERIFY(QMetaObject::invokeMethod(root.data(), "openEntry", Q_ARG(QVariant, QVariant("quran"))));
        QObject *entry = root->findChild<QObject *>("entryPopup"); QVERIFY(entry);
        QTRY_COMPARE_WITH_TIMEOUT(entry->property("projectId").toString(), QString("quran"), 3000);
        // Archived projects are not offered.
        auto *entryContent = entry->property("contentItem").value<QQuickItem *>(); QVERIFY(entryContent);
        auto entryHasText = [&](const QString &text) {
            for (QQuickItem *item : quickDescendants(entryContent))
                if (item->property("text").toString() == text) return true;
            return false;
        };
        QTRY_VERIFY_WITH_TIMEOUT(entryHasText("Study"), 3000);
        QVERIFY(entryHasText("No project"));
        QVERIFY(!entryHasText("Garden"));
        QObject *field = findByName(root.data(), "newProjectField"); QVERIFY(field);
        field->setProperty("text", "Reading");
        // Enter reaches the focused field's submitForm() through the window shortcut.
        QVERIFY(QMetaObject::invokeMethod(field, "submitForm"));
        QTRY_COMPARE_WITH_TIMEOUT(entry->property("projectId").toString(), QString("new-project"), 3000);
        QCOMPARE(lastRequest(daemon, "project.add").value("params").toObject().value("name").toString(), QString("Reading"));
        QVariant draftMap; QVERIFY(QMetaObject::invokeMethod(entry, "draft", Q_RETURN_ARG(QVariant, draftMap)));
        QCOMPARE(draftMap.toMap().value("project_id").toString(), QString("new-project"));
    }
    void tickUntickNeverLogsASecondTick() {
        QTemporaryDir dir; FakeDaemon daemon(dir.filePath("salah.sock")); if (!daemon.ok()) QSKIP("AF_UNIX unavailable in sandbox");
        daemon.setHandler(trackingHandler(trackingState()));
        Backend backend(nullptr, QString(), 3000, daemon_path(dir));
        QSignalSpy spy(&backend, &Backend::requestFinished);
        backend.reload(); QTRY_COMPARE_WITH_TIMEOUT(spy.size(), 4, 3000);
        auto row = [&](const QString &id) { return timelineItem(backend.dayTimeline(), id); };
        auto role = [&](const QString &id, int r) { return backend.dayTimeline()->data(backend.dayTimeline()->index(row(id), 0), r); };
        QVERIFY(role("walk", DayTimelineModel::TickedRole).toBool());
        QVERIFY(role("quran", DayTimelineModel::TickedRole).toBool());
        // Timed sessions alone never make an item done.
        QVERIFY(!role("deep", DayTimelineModel::TickedRole).toBool());
        QCOMPARE(role("deep", DayTimelineModel::StateRole).toString(), QString("open"));
        QCOMPARE(role("quran", DayTimelineModel::SessionListRole).toList().size(), 3);
        QCOMPARE(role("quran", DayTimelineModel::ProjectNameRole).toString(), QString("Quran"));

        // Untick removes only the tick, never the timed sessions.
        QVERIFY(backend.toggleDone("quran"));
        QTRY_COMPARE_WITH_TIMEOUT(requestCount(daemon, "session.remove"), 1, 3000);
        QCOMPARE(lastRequest(daemon, "session.remove").value("params").toObject().value("id").toString(), QString("s-q3"));
        QVERIFY(backend.toggleDone("walk"));
        QTRY_COMPARE_WITH_TIMEOUT(requestCount(daemon, "session.remove"), 2, 3000);
        QCOMPARE(lastRequest(daemon, "session.remove").value("params").toObject().value("id").toString(), QString("s-w1"));
        QCOMPARE(requestCount(daemon, "session.log"), 0);

        // Not done: one tick without minutes, carrying the panel's values.
        backend.tickItem("dhikr", QVariantMap{{"focus", 5}}, "After salah");
        QTRY_COMPARE_WITH_TIMEOUT(requestCount(daemon, "session.log"), 1, 3000);
        const QJsonObject tick = lastRequest(daemon, "session.log").value("params").toObject();
        QCOMPARE(tick.value("item_id").toString(), QString("dhikr"));
        QVERIFY(!tick.contains("minutes"));
        QCOMPARE(tick.value("values").toObject().value("focus").toDouble(), 5.0);
        QCOMPARE(tick.value("note").toString(), QString("After salah"));

        // session.log stops a matching timer in the same write as the tick.
        backend.tickItem("deep", QVariantMap{{"focus", 4}});
        QTRY_COMPARE_WITH_TIMEOUT(requestCount(daemon, "session.log"), 2, 3000);
        QCOMPARE(requestCount(daemon, "session.stop"), 0);
        QCOMPARE(lastRequest(daemon, "session.log").value("params").toObject().value("item_id"), "deep");

        // Already done: tickItem never adds a second tick.
        waitForBackendIdle(backend);
        const int writes = daemon.requests.size();
        backend.tickItem("quran");
        backend.tickItem("walk");
        QTest::qWait(150);
        int laterWrites = 0;
        for (int i = writes; i < daemon.requests.size(); ++i)
            if (daemon.requests.at(i).value("params").toObject().contains("op_id")) ++laterWrites;
        QCOMPARE(laterWrites, 0);
    }
    void sessionWritesSendMinutesValuesAndNotes() {
        QTemporaryDir dir; FakeDaemon daemon(dir.filePath("salah.sock")); if (!daemon.ok()) QSKIP("AF_UNIX unavailable in sandbox");
        auto state = trackingState();
        daemon.setHandler(trackingHandler(state));
        Backend backend(nullptr, QString(), 3000, daemon_path(dir));
        QSignalSpy spy(&backend, &Backend::requestFinished);
        QSignalSpy finished(&backend, &Backend::sessionWriteFinished);
        backend.reload(); QTRY_COMPARE_WITH_TIMEOUT(spy.size(), 4, 3000);

        backend.logSession("gym", {}, 30, QVariantMap{{"reps", 20}}, "Felt strong");
        QTRY_COMPARE_WITH_TIMEOUT(finished.size(), 1, 3000);
        QVERIFY(finished.last().at(0).toBool());
        const QJsonObject log = lastRequest(daemon, "session.log").value("params").toObject();
        QCOMPARE(log.value("item_id").toString(), QString("gym"));
        QCOMPARE(log.value("minutes").toInt(), 30);
        QCOMPARE(log.value("values").toObject().value("reps").toDouble(), 20.0);
        QCOMPARE(log.value("note").toString(), QString("Felt strong"));

        backend.logSession({}, "fitness", 15);
        QTRY_COMPARE_WITH_TIMEOUT(finished.size(), 2, 3000);
        const QJsonObject projectLog = lastRequest(daemon, "session.log").value("params").toObject();
        QVERIFY(!projectLog.contains("item_id"));
        QCOMPARE(projectLog.value("project_id").toString(), QString("fitness"));

        backend.editSession("s-q1", 40, QVariantMap{{"focus", 3}, {"quality", 4}}, "");
        QTRY_COMPARE_WITH_TIMEOUT(finished.size(), 3, 3000);
        const QJsonObject edit = lastRequest(daemon, "session.edit").value("params").toObject();
        QCOMPARE(edit.value("id").toString(), QString("s-q1"));
        QCOMPARE(edit.value("minutes").toInt(), 40);
        QCOMPARE(edit.value("values").toObject().value("quality").toDouble(), 4.0);
        QVERIFY(edit.value("note").isNull());

        backend.removeSession("s-q2");
        QTRY_COMPARE_WITH_TIMEOUT(finished.size(), 4, 3000);
        QCOMPARE(lastRequest(daemon, "session.remove").value("params").toObject().value("id").toString(), QString("s-q2"));

        // Saving a pause without edits keeps these fields optional.
        backend.stopSession("s-run");
        QTRY_COMPARE_WITH_TIMEOUT(finished.size(), 5, 3000);
        QVERIFY(finished.last().at(0).toBool());
        const QJsonObject stop = lastRequest(daemon, "session.stop").value("params").toObject();
        QCOMPARE(stop.value("id").toString(), QString("s-run"));
        QVERIFY(!stop.contains("values"));
        QVERIFY(!stop.contains("note"));
        QVERIFY(!stop.contains("minutes"));
        QVERIFY(!stop.contains("done"));
        QVERIFY(backend.error().isEmpty());
    }
    void pausePanelSendsOnlyChanges() {
        QTemporaryDir dir;
        FakeDaemon daemon(dir.filePath("salah.sock"));
        if (!daemon.ok()) QSKIP("AF_UNIX unavailable in sandbox");
        auto state = trackingState();
        QJsonObject running = state->status.value("running").toObject();
        running["values"] = QJsonObject{{"quality", 4}};
        state->status["running"] = running;
        daemon.setHandler(trackingHandler(state));

        Backend backend(nullptr, QString(), 3000, daemon_path(dir));
        Theme theme(dir.path());
        QQmlEngine engine;
        engine.rootContext()->setContextProperty("backend", &backend);
        engine.rootContext()->setContextProperty("theme", &theme);
        QQmlComponent component(&engine, QUrl::fromLocalFile(QStringLiteral(TEST_SOURCE_DIR "/../src/qml/Main.qml")));
        QScopedPointer<QObject> root(component.create());
        QVERIFY2(root, qPrintable(component.errorString()));
        backend.reload();
        QTRY_COMPARE_WITH_TIMEOUT(backend.running().value("id").toString(), QString("s-run"), 3000);

        QObject *pause = findByName(root.data(), "runningStopButton");
        QObject *prompt = findByName(root.data(), "sessionPrompt");
        QObject *save = findByName(root.data(), "sessionSaveButton");
        QObject *saveDone = findByName(root.data(), "sessionSaveDoneButton");
        QObject *worked = findByName(root.data(), "sessionMinutesField");
        QObject *note = findByName(root.data(), "sessionNoteField");
        QVERIFY(pause && prompt && save && saveDone && worked && note);
        QVERIFY(QMetaObject::invokeMethod(pause, "clicked"));
        QTRY_VERIFY(prompt->property("visible").toBool());
        QCOMPARE(requestCount(daemon, "session.stop"), 0);
        QVERIFY(save->property("enabled").toBool());
        QVERIFY(saveDone->property("visible").toBool());

        QVERIFY(QMetaObject::invokeMethod(save, "clicked"));
        QTRY_VERIFY(!prompt->property("visible").toBool());
        QJsonObject params = lastRequest(daemon, "session.stop").value("params").toObject();
        QCOMPARE(params.value("id").toString(), QString("s-run"));
        QVERIFY(!params.value("op_id").toString().isEmpty());
        QVERIFY(!params.contains("minutes"));
        QVERIFY(!params.contains("values"));
        QVERIFY(!params.contains("note"));
        QVERIFY(!params.contains("done"));

        QVERIFY(QMetaObject::invokeMethod(pause, "clicked"));
        QTRY_VERIFY(prompt->property("visible").toBool());
        worked->setProperty("text", "26");
        QVERIFY(QMetaObject::invokeMethod(save, "clicked"));
        QTRY_VERIFY(!prompt->property("visible").toBool());
        params = lastRequest(daemon, "session.stop").value("params").toObject();
        QCOMPARE(params.value("minutes").toInt(), 26);
        QVERIFY(!params.contains("done"));

        QVERIFY(QMetaObject::invokeMethod(pause, "clicked"));
        QTRY_VERIFY(prompt->property("visible").toBool());
        worked->setProperty("text", "32");
        note->setProperty("text", "  Finished chapter  ");
        QVERIFY(QMetaObject::invokeMethod(prompt, "setValue", Q_ARG(QVariant, QVariant("focus")),
                                          Q_ARG(QVariant, QVariant(5))));
        QVERIFY(QMetaObject::invokeMethod(saveDone, "clicked"));
        QTRY_VERIFY(!prompt->property("visible").toBool());
        params = lastRequest(daemon, "session.stop").value("params").toObject();
        QCOMPARE(params.value("id").toString(), QString("s-run"));
        QCOMPARE(params.value("minutes").toInt(), 32);
        QCOMPARE(params.value("values").toObject(), (QJsonObject{{"focus", 5}}));
        QCOMPARE(params.value("note").toString(), QString("Finished chapter"));
        QCOMPARE(params.value("done"), QJsonValue(true));
        QCOMPARE(requestCount(daemon, "session.stop"), 3);
        QCOMPARE(requestCount(daemon, "session.log"), 0);
    }
    void pausePanelWorkedChipsAndProjectOnlyActions() {
        QTemporaryDir dir;
        Backend backend(nullptr, fake(dir), 3000, daemon_path(dir));
        Theme theme(dir.path());
        QQmlEngine engine;
        engine.rootContext()->setContextProperty("backend", &backend);
        engine.rootContext()->setContextProperty("theme", &theme);
        QQmlComponent component(&engine, QUrl::fromLocalFile(QStringLiteral(TEST_SOURCE_DIR "/../src/qml/Main.qml")));
        QScopedPointer<QObject> root(component.create());
        QVERIFY2(root, qPrintable(component.errorString()));
        QObject *prompt = findByName(root.data(), "sessionPrompt");
        QObject *save = findByName(root.data(), "sessionSaveButton");
        QObject *saveDone = findByName(root.data(), "sessionSaveDoneButton");
        QObject *worked = findByName(root.data(), "sessionMinutesField");
        QVERIFY(prompt && save && saveDone && worked);

        QVariantMap options{{"mode", "pause"}, {"sessionId", "s-run"}, {"itemId", "deep"},
                            {"title", "Deep work: grammar"}, {"color", "#9b59b6"}, {"minutes", 47},
                            {"metrics", TrackingFixture::promptFor("study").toVariantList()}};
        QVERIFY(QMetaObject::invokeMethod(prompt, "show", Q_ARG(QVariant, QVariant(options))));
        QTRY_VERIFY(prompt->property("visible").toBool());
        QCOMPARE(worked->property("text").toString(), QString("47"));
        QVERIFY(hasLabelText(prompt, "Worked"));
        QVERIFY(save->property("enabled").toBool());
        QVERIFY(saveDone->property("enabled").toBool());
        QVERIFY(saveDone->property("visible").toBool());
        auto *window = qobject_cast<QQuickWindow *>(root.data());
        QVERIFY(window);
        if (!qEnvironmentVariableIsEmpty("SALAH_UI_SHOT_DIR"))
            shotWindow(window, "prompt-pause-preview.png");
        auto *content = prompt->property("contentItem").value<QQuickItem *>();
        QVERIFY(content);
        int remaining = 47;
        for (int amount : {5, 15, 30}) {
            QQuickItem *chip = nullptr;
            for (QQuickItem *item : quickDescendants(content)) {
                if (item->objectName() == QStringLiteral("subtractWorked%1").arg(amount)) {
                    chip = item;
                    break;
                }
            }
            QVERIFY(chip);
            QVERIFY(QMetaObject::invokeMethod(chip, "clicked"));
            remaining = qMax(1, remaining - amount);
            QCOMPARE(worked->property("text").toInt(), remaining);
        }
        worked->setProperty("text", "");
        QVERIFY(save->property("enabled").toBool());
        QVERIFY(saveDone->property("enabled").toBool());

        options.remove("itemId");
        options["title"] = "Study";
        QVERIFY(QMetaObject::invokeMethod(prompt, "show", Q_ARG(QVariant, QVariant(options))));
        QVERIFY(!saveDone->property("visible").toBool());
        QVERIFY(save->property("enabled").toBool());
    }
    void runningSessionComesFromStatus() {
        QTemporaryDir dir; FakeDaemon daemon(dir.filePath("salah.sock")); if (!daemon.ok()) QSKIP("AF_UNIX unavailable in sandbox");
        auto state = trackingState();
        daemon.setHandler(trackingHandler(state));
        Backend backend(nullptr, QString(), 3000, daemon_path(dir));
        QSignalSpy spy(&backend, &Backend::requestFinished);
        backend.reload(); QTRY_COMPARE_WITH_TIMEOUT(spy.size(), 4, 3000);
        QCOMPARE(backend.running().value("id").toString(), QString("s-run"));
        QCOMPARE(backend.runningTitle(), QString("Deep work: grammar"));
        QCOMPARE(backend.runningColor(), QString("#9b59b6"));
        const int deep = timelineItem(backend.dayTimeline(), "deep");
        QVERIFY(backend.dayTimeline()->data(backend.dayTimeline()->index(deep, 0), DayTimelineModel::TimerRunningRole).toBool());
        QCOMPARE(backend.dayTimeline()->data(backend.dayTimeline()->index(deep, 0), DayTimelineModel::RunningSessionIdRole).toString(), QString("s-run"));
        QVERIFY(qAbs(backend.fulfilmentRatio().toDouble() - 75.0 / 195.0) < 0.001);
        QCOMPARE(backend.doneItems(), 2);

        // Another surface stops it: the change notification refreshes status.
        state->status = TrackingFixture::status(fixture("status_running"), false);
        state->day = TrackingFixture::day(fixture("day"), false);
        QSignalSpy running(&backend, &Backend::runningChanged);
        daemon.notifyChanged(150, {"sessions"});
        QTRY_VERIFY_WITH_TIMEOUT(backend.running().isEmpty(), 3000);
        QVERIFY(backend.runningTitle().isEmpty());
        QVERIFY(running.size() >= 1);
    }
    void statsFilterAndRangeReachTheDaemon() {
        QTemporaryDir dir; FakeDaemon daemon(dir.filePath("salah.sock")); if (!daemon.ok()) QSKIP("AF_UNIX unavailable in sandbox");
        daemon.setHandler(trackingHandler(trackingState()));
        Backend backend(nullptr, QString(), 3000, daemon_path(dir));
        QSignalSpy stats(&backend, &Backend::statsDataChanged);
        backend.loadStatsFiltered(7, "faith", {});
        QTRY_COMPARE_WITH_TIMEOUT(stats.size(), 1, 3000);
        QJsonObject params = lastRequest(daemon, "stats.get").value("params").toObject();
        QCOMPARE(params.value("days").toInt(), 7);
        QCOMPARE(params.value("tag_id").toString(), QString("faith"));
        QVERIFY(!params.contains("project_id"));
        QCOMPARE(backend.statsData().value("filter").toMap().value("tag_id").toString(), QString("faith"));
        QCOMPARE(backend.statsData().value("days").toList().size(), 7);
        backend.loadStatsFiltered(90, {}, "study");
        QTRY_COMPARE_WITH_TIMEOUT(stats.size(), 2, 3000);
        params = lastRequest(daemon, "stats.get").value("params").toObject();
        QCOMPARE(params.value("days").toInt(), 90);
        QCOMPARE(params.value("project_id").toString(), QString("study"));
        QVERIFY(!params.contains("tag_id"));
        // An unfiltered read after a filtered one is not coalesced into it.
        backend.loadStatsFiltered(90, {}, {});
        QTRY_COMPARE_WITH_TIMEOUT(stats.size(), 3, 3000);
        QVERIFY(!lastRequest(daemon, "stats.get").value("params").toObject().contains("project_id"));
        QCOMPARE(backend.statsData().value("days").toList().size(), 90);
    }
    void bumpNoteAndAsksReachTheDaemon() {
        QTemporaryDir dir; FakeDaemon daemon(dir.filePath("salah.sock")); if (!daemon.ok()) QSKIP("AF_UNIX unavailable in sandbox");
        daemon.setHandler(trackingHandler(trackingState()));
        Backend backend(nullptr, QString(), 3000, daemon_path(dir));
        QSignalSpy spy(&backend, &Backend::requestFinished);
        QSignalSpy noted(&backend, &Backend::runningNoteFinished);
        backend.reload(); QTRY_COMPARE_WITH_TIMEOUT(spy.size(), 4, 3000);
        backend.bumpDistractions("s-run", 1);
        QTRY_VERIFY_WITH_TIMEOUT(!lastRequest(daemon, "session.bump").isEmpty(), 3000);
        QJsonObject params = lastRequest(daemon, "session.bump").value("params").toObject();
        QCOMPARE(params.value("id").toString(), QString("s-run"));
        QCOMPARE(params.value("metric_id").toString(), QString("distractions"));
        QCOMPARE(params.value("delta").toInt(), 1);
        backend.bumpDistractions("s-run", -1);
        QTRY_COMPARE_WITH_TIMEOUT(lastRequest(daemon, "session.bump").value("params").toObject().value("delta").toInt(), -1, 3000);
        backend.addRunningNote("s-run", "  Back on track  ");
        QTRY_COMPARE_WITH_TIMEOUT(noted.size(), 1, 3000);
        params = lastRequest(daemon, "session.note").value("params").toObject();
        QCOMPARE(params.value("id").toString(), QString("s-run"));
        QCOMPARE(params.value("text").toString(), QString("Back on track"));
        // Asks: a customised list is sent, "Reset to project" sends null, untouched sends nothing.
        backend.saveItem(QVariantMap{{"id", "quran"}, {"title", "Read Quran"}, {"block", "fajr"}, {"repeat", "daily"},
                                     {"project_id", "quran"}, {"metric_ids", QVariantList{"focus", "pages"}}});
        QTRY_VERIFY_WITH_TIMEOUT(!lastRequest(daemon, "item.edit").isEmpty(), 3000);
        QJsonArray ids = lastRequest(daemon, "item.edit").value("params").toObject().value("metric_ids").toArray();
        QCOMPARE(ids.size(), 2);
        QCOMPARE(ids.at(1).toString(), QString("pages"));
        backend.saveItem(QVariantMap{{"id", "quran"}, {"title", "Read Quran"}, {"block", "fajr"}, {"repeat", "daily"},
                                     {"project_id", "quran"}, {"metric_ids", QVariant()}});
        QTRY_VERIFY_WITH_TIMEOUT(lastRequest(daemon, "item.edit").value("params").toObject().value("metric_ids").isNull(), 3000);
        QVERIFY(lastRequest(daemon, "item.edit").value("params").toObject().contains("metric_ids"));
        backend.saveItem(QVariantMap{{"id", "quran"}, {"title", "Read Quran II"}, {"block", "fajr"}, {"repeat", "daily"}});
        QTRY_COMPARE_WITH_TIMEOUT(lastRequest(daemon, "item.edit").value("params").toObject().value("title").toString(), QString("Read Quran II"), 3000);
        QVERIFY(!lastRequest(daemon, "item.edit").value("params").toObject().contains("metric_ids"));
    }
    void statsTaskAndCustomRangeFiltersReachTheDaemon() {
        QTemporaryDir dir; FakeDaemon daemon(dir.filePath("salah.sock")); if (!daemon.ok()) QSKIP("AF_UNIX unavailable in sandbox");
        daemon.setHandler(trackingHandler(trackingState()));
        Backend backend(nullptr, QString(), 3000, daemon_path(dir));
        QSignalSpy stats(&backend, &Backend::statsDataChanged);
        QSignalSpy items(&backend, &Backend::trackingItemsChanged);
        backend.loadTrackingItems();
        QTRY_COMPARE_WITH_TIMEOUT(items.size(), 1, 3000);
        QVERIFY(backend.trackingItems().size() >= 5);
        backend.loadStatsFiltered(28, "learning", "study", "deep");
        QTRY_COMPARE_WITH_TIMEOUT(stats.size(), 1, 3000);
        QJsonObject params = lastRequest(daemon, "stats.get").value("params").toObject();
        QCOMPARE(params.value("tag_id").toString(), QString("learning"));
        QCOMPARE(params.value("project_id").toString(), QString("study"));
        QCOMPARE(params.value("item_id").toString(), QString("deep"));
        backend.loadStatsRange("2031-04-01", "2031-05-14", {}, {}, "deep");
        QTRY_COMPARE_WITH_TIMEOUT(stats.size(), 2, 3000);
        params = lastRequest(daemon, "stats.get").value("params").toObject();
        QCOMPARE(params.value("from").toString(), QString("2031-04-01"));
        QCOMPARE(params.value("to").toString(), QString("2031-05-14"));
        QVERIFY(!params.contains("days"));
        QCOMPARE(params.value("item_id").toString(), QString("deep"));
        QCOMPARE(backend.statsData().value("days").toList().size(), 44);
    }
    void statsTableSessionsListAndMetricFiltersReachTheDaemon() {
        QTemporaryDir dir; FakeDaemon daemon(dir.filePath("salah.sock")); if (!daemon.ok()) QSKIP("AF_UNIX unavailable in sandbox");
        daemon.setHandler(trackingHandler(trackingState()));
        Backend backend(nullptr, QString(), 3000, daemon_path(dir));
        QSignalSpy table(&backend, &Backend::statsTableChanged);
        QSignalSpy list(&backend, &Backend::sessionsListChanged);
        QSignalSpy stats(&backend, &Backend::statsDataChanged);
        const QVariantMap focus{{"focus", QVariantMap{{"min", 4}}}, {"distractions", QVariantMap{{"max", 2}}}};
        backend.loadStatsTable(QVariantMap{{"days", 28}, {"project_id", "quran"}, {"minutes_min", 10}, {"values", focus},
                                           {"bogus", 1}}, "project");
        QTRY_COMPARE_WITH_TIMEOUT(table.size(), 1, 3000);
        QJsonObject params = lastRequest(daemon, "stats.table").value("params").toObject();
        QCOMPARE(params.value("group").toString(), QString("project"));
        QCOMPARE(params.value("days").toInt(), 28);
        QCOMPARE(params.value("project_id").toString(), QString("quran"));
        QCOMPARE(params.value("minutes_min").toInt(), 10);
        QVERIFY(!params.contains("minutes_max"));
        QVERIFY(!params.contains("bogus"));
        QCOMPARE(params.value("values").toObject().value("focus").toObject(), (QJsonObject{{"min", 4}}));
        QCOMPARE(params.value("values").toObject().value("distractions").toObject(), (QJsonObject{{"max", 2}}));
        QCOMPARE(backend.statsTable().value("rows").toList().size(), 4);
        QCOMPARE(backend.statsTable().value("rows").toList().last().toMap().value("key").toString(), QString("none"));
        // An unknown group falls back to week; a custom range is sent as from/to.
        backend.loadStatsTable(QVariantMap{{"from", "2031-04-01"}, {"to", "2031-05-14"}, {"days", 7}}, "nope");
        QTRY_COMPARE_WITH_TIMEOUT(table.size(), 2, 3000);
        params = lastRequest(daemon, "stats.table").value("params").toObject();
        QCOMPARE(params.value("group").toString(), QString("week"));
        QCOMPARE(params.value("from").toString(), QString("2031-04-01"));
        QVERIFY(!params.contains("days"));

        // stats.get carries the session filters too.
        backend.loadStatsQuery(QVariantMap{{"days", 90}, {"minutes_max", 45}, {"values", focus}});
        QTRY_COMPARE_WITH_TIMEOUT(stats.size(), 1, 3000);
        params = lastRequest(daemon, "stats.get").value("params").toObject();
        QCOMPARE(params.value("days").toInt(), 90);
        QCOMPARE(params.value("minutes_max").toInt(), 45);
        QCOMPARE(params.value("values").toObject().value("focus").toObject(), (QJsonObject{{"min", 4}}));
        backend.loadStatsQuery(QVariantMap{{"days", 7}, {"tag_id", "faith"}});
        QTRY_COMPARE_WITH_TIMEOUT(stats.size(), 2, 3000);
        params = lastRequest(daemon, "stats.get").value("params").toObject();
        QVERIFY(!params.contains("values"));
        QCOMPARE(params.value("tag_id").toString(), QString("faith"));

        // sessions.list: with_note, a trimmed q, a limit, then the cursor.
        backend.loadSessions(QVariantMap{{"days", 90}, {"with_note", false}});
        QTRY_COMPARE_WITH_TIMEOUT(list.size(), 1, 3000);
        params = lastRequest(daemon, "sessions.list").value("params").toObject();
        QCOMPARE(params.value("with_note"), QJsonValue(false));
        QCOMPARE(params.value("limit").toInt(), 100);
        QVERIFY(!params.contains("before"));
        QCOMPARE(backend.sessionsList().size(), 5);
        QVERIFY(backend.sessionsHasMore());
        backend.loadMoreSessions();
        QTRY_COMPARE_WITH_TIMEOUT(list.size(), 2, 3000);
        params = lastRequest(daemon, "sessions.list").value("params").toObject();
        QCOMPARE(params.value("before").toString(), QString("2031-05-11|2031-05-11T09:00:00Z|l-5"));
        QCOMPARE(params.value("with_note"), QJsonValue(false));
        QCOMPARE(backend.sessionsList().size(), 6);
        QVERIFY(!backend.sessionsHasMore());
        backend.loadSessions(QVariantMap{{"days", 28}, {"with_note", true}, {"q", "  dative "}, {"values", focus}});
        QTRY_COMPARE_WITH_TIMEOUT(list.size(), 3, 3000);
        params = lastRequest(daemon, "sessions.list").value("params").toObject();
        QCOMPARE(params.value("q").toString(), QString("dative"));
        QCOMPARE(params.value("with_note"), QJsonValue(true));
        QCOMPARE(params.value("values").toObject().value("distractions").toObject(), (QJsonObject{{"max", 2}}));
        QCOMPARE(backend.sessionsList().size(), 3);
        QVERIFY(backend.error().isEmpty());
    }
    void canonicalTableAndListFixturesReachTheModels() {
        QTemporaryDir dir; FakeDaemon daemon(dir.filePath("salah.sock")); if (!daemon.ok()) QSKIP("AF_UNIX unavailable in sandbox");
        daemon.setHandler([](const QJsonObject &request, QLocalSocket *socket, FakeDaemon *server) {
            const QString method = request.value("method").toString();
            const QJsonObject params = request.value("params").toObject();
            if (method == "stats.table" && params.value("project_id") == "broken")
                server->respondError(socket, request, -32602, "invalid_params", "unknown project");
            else if (method == "stats.table" && params.contains("values"))
                server->respond(socket, request, fixture("stats_table_metric_filter"));
            else if (method == "stats.table" && params.value("group") == "tag")
                server->respond(socket, request, fixture("stats_table_tag_items"));
            else if (method == "stats.table")
                server->respond(socket, request, fixture(params.value("group").toString() == "project" ? "stats_table_project" : "stats_table_week"));
            else if (method == "stats.get")
                server->respond(socket, request, fixture("stats_metric_filter"));
            else if (method == "sessions.list")
                server->respond(socket, request, fixture(params.contains("values") ? "sessions_list_filtered" : "sessions_list"));
            else server->respond(socket, request, QJsonObject{});
        });
        Backend backend(nullptr, QString(), 3000, daemon_path(dir));
        QSignalSpy table(&backend, &Backend::statsTableChanged);
        QSignalSpy list(&backend, &Backend::sessionsListChanged);
        backend.loadStatsTable(QVariantMap{{"days", 14}}, "week");
        QTRY_COMPARE_WITH_TIMEOUT(table.size(), 1, 3000);
        QVariantList rows = backend.statsTable().value("rows").toList();
        QCOMPARE(rows.size(), 3);
        QCOMPARE(rows.first().toMap().value("sessions").toInt(), 0);
        QCOMPARE(backend.statsTable().value("columns").toList().last().toMap().value("derived_from").toString(), QString("distractions"));
        backend.loadStatsTable(QVariantMap{{"days", 14}}, "project");
        QTRY_COMPARE_WITH_TIMEOUT(table.size(), 2, 3000);
        rows = backend.statsTable().value("rows").toList();
        QCOMPARE(rows.last().toMap().value("key").toString(), QString("none"));
        QCOMPARE(rows.last().toMap().value("label").toString(), QString("No project"));
        QVERIFY(rows.last().toMap().value("color").isNull());
        backend.loadSessions(QVariantMap{{"days", 14}});
        QTRY_COMPARE_WITH_TIMEOUT(list.size(), 1, 3000);
        QCOMPARE(backend.sessionsList().size(), 3);
        QVERIFY(!backend.sessionsHasMore());
        QCOMPARE(backend.sessionsList().first().toMap().value("notes").toList().size(), 1);
        backend.loadSessions(QVariantMap{{"days", 14}, {"values", QVariantMap{{"focus", QVariantMap{{"min", 4}}}}}});
        QTRY_COMPARE_WITH_TIMEOUT(list.size(), 2, 3000);
        QCOMPARE(backend.sessionsList().size(), 1);
        // The metric-filter fixtures decode, and echo the filter that was sent.
        const QVariantMap focusRange{{"focus", QVariantMap{{"min", 3}, {"max", 4}}}};
        backend.loadStatsTable(QVariantMap{{"days", 14}, {"tag_id", "t"}, {"minutes_min", 10}, {"values", focusRange}}, "project");
        QTRY_COMPARE_WITH_TIMEOUT(table.size(), 3, 3000);
        QCOMPARE(backend.statsTable().value("filter").toMap().value("minutes_min").toInt(), 10);
        QCOMPARE(backend.statsTable().value("rows").toList().size(), 1);
        // A failed query clears the previous rows instead of showing them
        // under the new filter.
        backend.loadStatsTable(QVariantMap{{"days", 14}, {"project_id", "broken"}}, "project");
        QTRY_COMPARE_WITH_TIMEOUT(table.size(), 4, 3000);
        QVERIFY(backend.statsTable().isEmpty());
        QCOMPARE(backend.error(), QString("unknown project"));
        backend.dismissError();
        QSignalSpy stats(&backend, &Backend::statsDataChanged);
        backend.loadStatsQuery(QVariantMap{{"days", 14}, {"minutes_min", 10}, {"values", QVariantMap{{"focus", QVariantMap{{"min", 3}}}}}});
        QTRY_COMPARE_WITH_TIMEOUT(stats.size(), 1, 3000);
        QCOMPARE(backend.statsData().value("filter").toMap().value("values").toMap().value("focus").toMap().value("min").toDouble(), 3.0);
        QCOMPARE(backend.statsData().value("totals").toMap().value("sessions").toInt(), 2);
        backend.loadStatsTable(QVariantMap{{"days", 1}}, "tag");
        QTRY_COMPARE_WITH_TIMEOUT(table.size(), 5, 3000);
        rows = backend.statsTable().value("rows").toList();
        QCOMPARE(rows.size(), 2);
        QCOMPARE(rows.first().toMap().value("minutes").toInt(), 80);
        QCOMPARE(rows.last().toMap().value("key").toString(), QString("none"));
        QCOMPARE(rows.last().toMap().value("sessions").toInt(), 1);
        QCOMPARE(backend.statsTable().value("totals").toMap().value("minutes").toInt(), 100);
        QVERIFY(backend.error().isEmpty());
    }
    void epicsFollowCanonicalFixtures() {
        const QString rpc = QStringLiteral(TEST_SOURCE_DIR "/../../crates/salah-cli/tests/fixtures/rpc/");
        for (const char *name : {"epic_add", "epic_edit_finish", "session_log_epic", "item_add_quick_tomorrow"})
            QVERIFY2(Dto::decode<Dto::MutationResult>(fixture(name)), name);
        QVERIFY(Dto::decode<Dto::ParseDraft>(fixture("item_parse_tomorrow")));
        QCOMPARE(fixture("item_parse_tomorrow").value("start_day").toString(), QString("2031-05-15"));
        QTemporaryDir dir; FakeDaemon daemon(dir.filePath("salah.sock")); if (!daemon.ok()) QSKIP("AF_UNIX unavailable in sandbox");
        const QJsonValue epicsList = readJson(rpc + "epics_list.json").object().value("result");
        const auto base = trackingHandler(trackingState());
        daemon.setHandler([epicsList, base](const QJsonObject &request, QLocalSocket *socket, FakeDaemon *server) {
            const QString method = request.value("method").toString();
            if (method == "epics.list") server->respond(socket, request, epicsList);
            else if (method == "epic.add") server->respond(socket, request, fixture("epic_add"));
            else if (method == "epic.edit") server->respond(socket, request, fixture("epic_edit_finish"));
            else if (method == "epic.remove") server->respond(socket, request, fixture("epic_edit_finish"));
            else if (method == "session.log") server->respond(socket, request, fixture("session_log_epic"));
            else if (method == "stats.table") server->respond(socket, request, fixture("stats_table_epic"));
            else base(request, socket, server);
        });
        Backend backend(nullptr, QString(), 3000, daemon_path(dir));
        QSignalSpy settings(&backend, &Backend::settingsChanged);
        backend.loadSettings();
        QTRY_VERIFY_WITH_TIMEOUT(!backend.epics().isEmpty(), 3000);
        const QVariantMap read = backend.epics().first().toMap();
        QCOMPARE(read.value("name").toString(), QString("Read"));
        QCOMPARE(read.value("total_minutes").toInt(), 30);
        QCOMPARE(read.value("status").toString(), QString("active"));

        QSignalSpy saved(&backend, &Backend::entitySaved);
        backend.saveEntity("epic", QVariantMap{{"project_id", "p"}, {"name", "Read"}, {"note", "Spring"}});
        QTRY_COMPARE_WITH_TIMEOUT(saved.size(), 1, 3000);
        QCOMPARE(saved.first().at(0).toString(), QString("epic"));
        QCOMPARE(saved.first().at(1).toString(), QString("<id:1>"));
        QJsonObject params = lastRequest(daemon, "epic.add").value("params").toObject();
        QCOMPARE(params.value("project_id").toString(), QString("p"));
        QCOMPARE(params.value("note").toString(), QString("Spring"));
        QVERIFY(!params.value("op_id").toString().isEmpty());
        backend.saveEntity("epic", QVariantMap{{"id", "<id:1>"}, {"status", "finished"}});
        QTRY_COMPARE_WITH_TIMEOUT(saved.size(), 2, 3000);
        params = lastRequest(daemon, "epic.edit").value("params").toObject();
        QCOMPARE(params.value("status").toString(), QString("finished"));
        QVERIFY(!params.contains("name"));
        backend.removeEpic("<id:1>");
        QTRY_COMPARE_WITH_TIMEOUT(saved.size(), 3, 3000);
        QCOMPARE(lastRequest(daemon, "epic.remove").value("params").toObject().value("id").toString(), QString("<id:1>"));
        QVERIFY2(backend.error().isEmpty(), qPrintable(backend.error()));

        // Work logged against the epic alone: epic_id, no project_id, no item_id.
        QSignalSpy writes(&backend, &Backend::sessionWriteFinished);
        backend.logSession({}, "p", 30, QVariantMap{{"focus", 4}}, {}, "<id:1>");
        QTRY_COMPARE_WITH_TIMEOUT(writes.size(), 1, 3000);
        params = lastRequest(daemon, "session.log").value("params").toObject();
        QCOMPARE(params.value("epic_id").toString(), QString("<id:1>"));
        QVERIFY(!params.contains("project_id"));
        QVERIFY(!params.contains("item_id"));
        QCOMPARE(params.value("minutes").toInt(), 30);

        // The epic table keeps its unassigned row, drawn without a colour.
        QSignalSpy table(&backend, &Backend::statsTableChanged);
        backend.loadStatsTable(QVariantMap{{"days", 14}, {"epic_id", "none"}}, "epic");
        QTRY_COMPARE_WITH_TIMEOUT(table.size(), 1, 3000);
        params = lastRequest(daemon, "stats.table").value("params").toObject();
        QCOMPARE(params.value("group").toString(), QString("epic"));
        QCOMPARE(params.value("epic_id").toString(), QString("none"));
        const QVariantList rows = backend.statsTable().value("rows").toList();
        QCOMPARE(rows.last().toMap().value("label").toString(), QString("No epic"));
        QVERIFY(rows.last().toMap().value("color").isNull());
    }
    void epicFiltersAndEditorFieldsReachTheDaemon() {
        QTemporaryDir dir; FakeDaemon daemon(dir.filePath("salah.sock")); if (!daemon.ok()) QSKIP("AF_UNIX unavailable in sandbox");
        daemon.setHandler(trackingHandler(trackingState()));
        Backend backend(nullptr, QString(), 3000, daemon_path(dir));
        QSignalSpy stats(&backend, &Backend::statsDataChanged);
        backend.loadStatsQuery(QVariantMap{{"days", 28}, {"epic_id", "e-juz"}});
        QTRY_COMPARE_WITH_TIMEOUT(stats.size(), 1, 3000);
        QCOMPARE(lastRequest(daemon, "stats.get").value("params").toObject().value("epic_id").toString(), QString("e-juz"));
        QCOMPARE(backend.statsData().value("epics").toList().size(), 6);
        QSignalSpy table(&backend, &Backend::statsTableChanged);
        backend.loadStatsTable(QVariantMap{{"days", 28}, {"epic_id", "none"}}, "epic");
        QTRY_COMPARE_WITH_TIMEOUT(table.size(), 1, 3000);
        QCOMPARE(lastRequest(daemon, "stats.table").value("params").toObject().value("group").toString(), QString("epic"));
        QSignalSpy list(&backend, &Backend::sessionsListChanged);
        backend.loadSessions(QVariantMap{{"days", 28}, {"epic_id", "e-juz"}});
        QTRY_COMPARE_WITH_TIMEOUT(list.size(), 1, 3000);
        QCOMPARE(lastRequest(daemon, "sessions.list").value("params").toObject().value("epic_id").toString(), QString("e-juz"));
        QSignalSpy trends(&backend, &Backend::trendsChanged);
        backend.loadTrends(QVariantMap{{"days", 28}, {"epic_id", "e-juz"}}, {"minutes"}, "day", "epic");
        QTRY_COMPARE_WITH_TIMEOUT(trends.size(), 1, 3000);
        QJsonObject params = lastRequest(daemon, "stats.series").value("params").toObject();
        QCOMPARE(params.value("split").toString(), QString("epic"));
        QCOMPARE(params.value("epic_id").toString(), QString("e-juz"));
        QCOMPARE(backend.trends().value("split").toString(), QString("epic"));

        // The item editor sends epic_id only when it sets or clears one.
        backend.saveItem(QVariantMap{{"id", "quran"}, {"title", "Read Quran"}, {"block", "fajr"}, {"project_id", "quran"},
                                     {"epic_id", "e-tajweed"}});
        QTRY_VERIFY_WITH_TIMEOUT(!lastRequest(daemon, "item.edit").isEmpty(), 3000);
        QCOMPARE(lastRequest(daemon, "item.edit").value("params").toObject().value("epic_id").toString(), QString("e-tajweed"));
        backend.saveItem(QVariantMap{{"id", "quran"}, {"title", "Read Quran"}, {"block", "fajr"}, {"project_id", "quran"},
                                     {"epic_id", ""}});
        QTRY_VERIFY_WITH_TIMEOUT(lastRequest(daemon, "item.edit").value("params").toObject().value("epic_id").isNull()
                                 && lastRequest(daemon, "item.edit").value("params").toObject().contains("epic_id"), 3000);
        const int edits = requestCount(daemon, "item.edit");
        backend.saveItem(QVariantMap{{"id", "quran"}, {"title", "Read Quran II"}, {"block", "fajr"}, {"project_id", "quran"}});
        QTRY_COMPARE_WITH_TIMEOUT(requestCount(daemon, "item.edit"), edits + 1, 3000);
        QVERIFY(!lastRequest(daemon, "item.edit").value("params").toObject().contains("epic_id"));
        backend.saveItem(QVariantMap{{"title", "Hifz"}, {"block", "fajr"}, {"project_id", "quran"}, {"epic_id", "e-juz"}});
        QTRY_VERIFY_WITH_TIMEOUT(!lastRequest(daemon, "item.add").isEmpty(), 3000);
        QCOMPARE(lastRequest(daemon, "item.add").value("params").toObject().value("epic_id").toString(), QString("e-juz"));

        // The Epic page reads minutes per day and the epic's own sessions.
        QSignalSpy page(&backend, &Backend::epicPageChanged);
        backend.loadEpicPage("e-juz");
        QTRY_VERIFY_WITH_TIMEOUT(!backend.epicSessions().isEmpty() && !backend.epicSeries().isEmpty(), 3000);
        params = lastRequest(daemon, "stats.series").value("params").toObject();
        QCOMPARE(params.value("epic_id").toString(), QString("e-juz"));
        QCOMPARE(params.value("measures").toArray(), QJsonArray{"minutes"});
        QCOMPARE(lastRequest(daemon, "sessions.list").value("params").toObject().value("epic_id").toString(), QString("e-juz"));
        QCOMPARE(backend.epicSessions().size(), 1);
        QCOMPARE(backend.epicSessions().first().toMap().value("epic_id").toString(), QString("e-juz"));
        QVERIFY(backend.error().isEmpty());
    }
    void pausePanelCapsWorkedAtMaxMinutes() {
        QTemporaryDir dir;
        Backend backend(nullptr, fake(dir), 3000, daemon_path(dir));
        Theme theme(dir.path());
        QQmlEngine engine;
        engine.rootContext()->setContextProperty("backend", &backend);
        engine.rootContext()->setContextProperty("theme", &theme);
        QQmlComponent component(&engine, QUrl::fromLocalFile(QStringLiteral(TEST_SOURCE_DIR "/../src/qml/Main.qml")));
        QScopedPointer<QObject> root(component.create());
        QVERIFY2(root, qPrintable(component.errorString()));
        QObject *prompt = findByName(root.data(), "sessionPrompt");
        QObject *worked = findByName(root.data(), "sessionMinutesField");
        QVERIFY(prompt && worked);
        QVariantMap options{{"mode", "pause"}, {"sessionId", "s-run"}, {"itemId", "deep"}, {"title", "Deep work"},
                            {"minutes", 600}, {"maxMinutes", 120}, {"stale", true}};
        QVERIFY(QMetaObject::invokeMethod(prompt, "show", Q_ARG(QVariant, QVariant(options))));
        QTRY_VERIFY(prompt->property("visible").toBool());
        QCOMPARE(worked->property("text").toString(), QString("120"));
        auto *content = prompt->property("contentItem").value<QQuickItem *>();
        QVERIFY(content);
        QQuickItem *staleNote = nullptr;
        QQuickItem *chip30 = nullptr;
        for (QQuickItem *item : quickDescendants(content)) {
            if (item->objectName() == "sessionStaleNote") staleNote = item;
            if (item->objectName() == "subtractWorked30") chip30 = item;
        }
        QVERIFY(staleNote && chip30);
        QVERIFY(staleNote->isVisible());
        QVERIFY(staleNote->property("text").toString().contains("120"));
        // Above the cap is not acceptable input; a chip starts from the cap.
        worked->setProperty("text", "121");
        QVERIFY(!worked->property("acceptableInput").toBool());
        QVERIFY(QMetaObject::invokeMethod(chip30, "clicked"));
        QCOMPARE(worked->property("text").toString(), QString("90"));
        worked->setProperty("text", "20");
        QVERIFY(QMetaObject::invokeMethod(chip30, "clicked"));
        QCOMPARE(worked->property("text").toString(), QString("1"));
        // A fresh timer: no stale line, Worked is the elapsed time under the cap.
        options["minutes"] = 47;
        options["maxMinutes"] = 47;
        options["stale"] = false;
        QVERIFY(QMetaObject::invokeMethod(prompt, "show", Q_ARG(QVariant, QVariant(options))));
        QCOMPARE(worked->property("text").toString(), QString("47"));
        QVERIFY(!staleNote->isVisible());
    }
    void staleRunningCardFreezesAtSleepClamp() {
        QTemporaryDir dir;
        Backend backend(nullptr, fake(dir), 3000, daemon_path(dir));
        Theme theme(dir.path());
        QQmlEngine engine;
        engine.rootContext()->setContextProperty("backend", &backend);
        engine.rootContext()->setContextProperty("theme", &theme);
        QQmlComponent component(&engine, QUrl(QStringLiteral("qrc:/qml/Main.qml")));
        QScopedPointer<QObject> root(component.create());
        QVERIFY2(root, qPrintable(component.errorString()));
        auto *window = qobject_cast<QQuickWindow *>(root.data());
        QVERIFY(window);
        window->resize(1440, 900);
        auto *card = findByName(root.data(), "runningCard");
        QVERIFY(card);
        auto *elapsed = findByName(card, "runningElapsed");
        auto *note = findByName(card, "runningStaleNote");
        QVERIFY(elapsed && note);
        auto status = TrackingFixture::status(fixture("status_running"));
        auto reloadStatus = [&] {
            write(dir.filePath("status.json"), QJsonDocument(status).toJson(QJsonDocument::Compact));
            backend.reload();
            waitForBackendIdle(backend);
        };
        reloadStatus();
        QVERIFY(card->property("visible").toBool());
        QVERIFY(!note->property("visible").toBool());
        const auto started = QDateTime::fromString(backend.running().value("started_at").toString(), Qt::ISODate);
        QVERIFY(started.isValid());
        root->setProperty("timerNow", started.addSecs(47 * 60 + 5).toMSecsSinceEpoch());
        QCOMPARE(elapsed->property("text").toString(), QString("47:05"));
        root->setProperty("timerNow", started.addSecs(47 * 60 + 6).toMSecsSinceEpoch());
        QCOMPARE(elapsed->property("text").toString(), QString("47:06"));

        status["running"] = TrackingFixture::staleRunningSession();
        reloadStatus();
        QVERIFY(note->property("visible").toBool());
        QCOMPARE(note->property("text").toString(), QString("Ran past Sleep: stop it to save up to 120 min"));
        QCOMPARE(elapsed->property("text").toString(), QString("120:00"));
        root->setProperty("timerNow", QDateTime::currentMSecsSinceEpoch() + 60 * 60 * 1000);
        QCOMPARE(elapsed->property("text").toString(), QString("120:00"));
        shotWindow(window, "running-card-stale.png");
        for (const char *button : {"distractionPlus", "distractionMinus", "runningAddNoteButton"}) {
            auto *control = findByName(card, button);
            QVERIFY(control && !control->property("enabled").toBool());
        }
        // Pause stays available: it is the way to save a stale session.
        auto *stalePause = findByName(card, "runningStopButton");
        QVERIFY(stalePause && stalePause->property("enabled").toBool());
        QQmlComponent rowComponent(&engine, QUrl("qrc:/qml/today/ItemCard.qml"));
        QScopedPointer<QObject> row(rowComponent.createWithInitialProperties({
            {"win", QVariant::fromValue(root.data())}, {"timerRunning", true},
            {"runningSessionId", "s-run"}, {"itemId", "deep"}}));
        QVERIFY2(row, qPrintable(rowComponent.errorString()));
        auto *pause = findByName(row.data(), "timerButton");
        QVERIFY(pause);
        QVERIFY(pause->property("text").toString().contains("120:00"));
        row->setProperty("runningSessionId", "previous-session");
        QVERIFY(QMetaObject::invokeMethod(pause, "clicked"));
        QVERIFY(!root->property("sessionPromptVisible").toBool());
        waitForBackendIdle(backend);
        row->setProperty("runningSessionId", "s-run");
        QVERIFY(QMetaObject::invokeMethod(pause, "clicked"));
        QVERIFY(root->property("sessionPromptVisible").toBool());
        auto *prompt = findByName(root.data(), "sessionPrompt");
        auto *worked = findByName(root.data(), "sessionMinutesField");
        QVERIFY(prompt && worked);
        worked->setProperty("text", "90");
        auto updated = status.value("running").toObject();
        updated["max_minutes"] = 45;
        status["running"] = updated;
        reloadStatus();
        QCOMPARE(prompt->property("workedCap").toInt(), 45);
        QVERIFY(!worked->property("acceptableInput").toBool());
        QVERIFY(QMetaObject::invokeMethod(prompt, "save", Q_ARG(QVariant, false), Q_ARG(QVariant, false)));
        QVERIFY(!prompt->property("waiting").toBool());
        QVERIFY(prompt->property("serverError").toString().contains("45"));
        QVERIFY(offlineRequests(dir).isEmpty());
    }
    void filterBarTableAndTabsFollowTheUser() {
        QTemporaryDir dir; FakeDaemon daemon(dir.filePath("salah.sock")); if (!daemon.ok()) QSKIP("AF_UNIX unavailable in sandbox");
        daemon.setHandler(trackingHandler(trackingState()));
        Backend backend(nullptr, QString(), 3000, daemon_path(dir));
        Theme theme(dir.path());
        QQmlEngine engine; engine.rootContext()->setContextProperty("backend", &backend);
        engine.rootContext()->setContextProperty("theme", &theme);
        QQmlComponent component(&engine, QUrl::fromLocalFile(QStringLiteral(TEST_SOURCE_DIR "/../src/qml/Main.qml")));
        QScopedPointer<QObject> root(component.create()); QVERIFY2(root, qPrintable(component.errorString()));
        backend.reload();
        waitForBackendIdle(backend);
        QTRY_COMPARE_WITH_TIMEOUT(backend.metrics().size(), 7, 3000);
        root->setProperty("page", 2);
        QObject *stats = findByName(root.data(), "statsScroll"); QVERIFY(stats);
        QObject *bar = stats->property("filterBar").value<QObject *>(); QVERIFY(bar);
        QCOMPARE(stats->property("tab").toString(), QString("charts"));
        QVERIFY(QMetaObject::invokeMethod(root.data(), "loadStatistics"));
        waitForBackendIdle(backend);
        // Two metric ranges and a duration: chips, and the same filter on every tab.
        QVERIFY(QMetaObject::invokeMethod(bar, "setMetricRange", Q_ARG(QVariant, QVariant("focus")), Q_ARG(QVariant, QVariant(4)), Q_ARG(QVariant, QVariant(""))));
        QVERIFY(QMetaObject::invokeMethod(bar, "setMetricRange", Q_ARG(QVariant, QVariant("distractions")), Q_ARG(QVariant, QVariant("")), Q_ARG(QVariant, QVariant(2))));
        QVERIFY(QMetaObject::invokeMethod(bar, "setMetricRange", Q_ARG(QVariant, QVariant("minutes")), Q_ARG(QVariant, QVariant(60)), Q_ARG(QVariant, QVariant(10))));
        waitForBackendIdle(backend);
        QVariantList chips = bar->property("activeChips").toList();
        QJsonObject seriesParams = lastRequest(daemon, "stats.series").value("params").toObject();
        QCOMPARE(seriesParams.take("measures").toArray(), QJsonArray{"minutes"});
        QCOMPARE(seriesParams.take("interval").toString(), QString("day"));
        QCOMPARE(seriesParams, lastRequest(daemon, "stats.get").value("params").toObject());
        QCOMPARE(chips.size(), 3);
        QCOMPARE(chips.at(0).toMap().value("text").toString(), QString("Duration 10–60m"));
        QCOMPARE(chips.at(1).toMap().value("text").toString(), QString::fromUtf8("Focus ≥ 4"));
        QCOMPARE(chips.at(2).toMap().value("text").toString(), QString::fromUtf8("Distractions ≤ 2"));
        QJsonObject params = lastRequest(daemon, "stats.get").value("params").toObject();
        QCOMPARE(params.value("minutes_min").toInt(), 10);
        QCOMPARE(params.value("minutes_max").toInt(), 60);
        QCOMPARE(params.value("values").toObject().value("focus").toObject(), (QJsonObject{{"min", 4}}));
        QVERIFY(QMetaObject::invokeMethod(bar, "removeChip", Q_ARG(QVariant, QVariant("minutes"))));
        waitForBackendIdle(backend);
        QVERIFY(!lastRequest(daemon, "stats.get").value("params").toObject().contains("minutes_min"));

        QVERIFY(QMetaObject::invokeMethod(stats, "setTab", Q_ARG(QVariant, QVariant("table"))));
        waitForBackendIdle(backend);
        params = lastRequest(daemon, "stats.table").value("params").toObject();
        QCOMPARE(params.value("group").toString(), QString("week"));
        QCOMPARE(params.value("values").toObject().value("distractions").toObject(), (QJsonObject{{"max", 2}}));
        QObject *table = findByName(root.data(), "generalTable"); QVERIFY(table);
        QCOMPARE(table->property("rows").toList().size(), 5);
        QVERIFY(QMetaObject::invokeMethod(table, "setGroup", Q_ARG(QVariant, QVariant("project"))));
        waitForBackendIdle(backend);
        QCOMPARE(lastRequest(daemon, "stats.table").value("params").toObject().value("group").toString(), QString("project"));
        // Sort by focus: descending, ascending (nulls last both ways), then server order.
        QVERIFY(QMetaObject::invokeMethod(table, "sortBy", Q_ARG(QVariant, QVariant("focus"))));
        QVariantList rows = table->property("rows").toList();
        QCOMPARE(rows.first().toMap().value("key").toString(), QString("quran"));
        QCOMPARE(rows.last().toMap().value("key").toString(), QString("none"));
        QVERIFY(QMetaObject::invokeMethod(table, "sortBy", Q_ARG(QVariant, QVariant("focus"))));
        rows = table->property("rows").toList();
        QCOMPARE(rows.first().toMap().value("key").toString(), QString("fitness"));
        QCOMPARE(rows.last().toMap().value("key").toString(), QString("none"));
        QVERIFY(QMetaObject::invokeMethod(table, "sortBy", Q_ARG(QVariant, QVariant("focus"))));
        QCOMPARE(table->property("sortKey").toString(), QString());
        // Hidden columns are remembered.
        QVERIFY(QMetaObject::invokeMethod(table, "toggleColumn", Q_ARG(QVariant, QVariant("quality"))));
        QCOMPARE(backend.uiSetting("statistics/tableHidden").toString(), QString("quality"));
        QCOMPARE(table->property("shown").toList().size(), 6);

        QVERIFY(QMetaObject::invokeMethod(stats, "setTab", Q_ARG(QVariant, QVariant("notes"))));
        waitForBackendIdle(backend);
        params = lastRequest(daemon, "sessions.list").value("params").toObject();
        QCOMPARE(params.value("with_note"), QJsonValue(true));
        QCOMPARE(params.value("values").toObject().value("focus").toObject(), (QJsonObject{{"min", 4}}));
        QCOMPARE(backend.uiSetting("statistics/tab").toString(), QString("notes"));
        QCOMPARE(backend.sessionsList().size(), 3);
        // Clicking a note opens the session editor on that session.
        QObject *notes = findByName(root.data(), "notesList"); QVERIFY(notes);
        QVERIFY(QMetaObject::invokeMethod(notes, "openSession", Q_ARG(QVariant, backend.sessionsList().first())));
        QObject *prompt = findByName(root.data(), "sessionPrompt"); QVERIFY(prompt);
        QTRY_VERIFY(prompt->property("visible").toBool());
        QCOMPARE(prompt->property("mode").toString(), QString("edit"));
        QCOMPARE(prompt->property("sessionId").toString(), QString("l-1"));
        root->setProperty("sessionPromptVisible", false);
        QVERIFY(QMetaObject::invokeMethod(bar, "clearMetrics"));
        waitForBackendIdle(backend);
        QVERIFY(!lastRequest(daemon, "sessions.list").value("params").toObject().contains("values"));
        QVERIFY(backend.uiSetting("statistics/tab").isValid());

        // A new page instance comes back on the remembered tab.
        QScopedPointer<QObject> again(component.create()); QVERIFY(again);
        QCOMPARE(findByName(again.data(), "statsScroll")->property("tab").toString(), QString("notes"));
        QVERIFY2(backend.error().isEmpty(), qPrintable(backend.error()));
    }
    void trendsUiPreviews() {
        QTemporaryDir dir;
        fake(dir);
        const QString cli = dir.filePath("reports-cli");
        auto saveReport = [&](const QString &name, const QJsonObject &report) {
            write(dir.filePath(name + ".json"), QJsonDocument(report).toJson(QJsonDocument::Compact));
        };
        saveReport("tasks", TrackingFixture::trendMonth({"focus"}, true));
        saveReport("mixed", TrackingFixture::trendMonth({"focus", "minutes"}, false));
        saveReport("minutes", TrackingFixture::trendMonth({"minutes"}, false));
        // The CLI serves the same series as the socket screenshot test. Log
        // the arguments so range and metric filters are checked in both modes.
        write(cli, "#!/bin/sh\ncd '" + dir.path().toUtf8() + "'\n" + R"SH(
if [ "$1 $2" = "stats series" ]; then
    printf '%s\n' "$*" >> series-args
    case " $* " in
        *" --split item "*) cat tasks.json ;;
        *" --measure focus "*) cat mixed.json ;;
        *) cat minutes.json ;;
    esac
else
    exec ./salah "$@"
fi
)SH");
        QFile::setPermissions(cli, QFile::ReadOwner | QFile::WriteOwner | QFile::ExeOwner);
        Backend backend(nullptr, cli, 3000, daemon_path(dir));
        Theme theme(dir.path());
        QQmlEngine engine;
        engine.rootContext()->setContextProperty("backend", &backend);
        engine.rootContext()->setContextProperty("theme", &theme);
        QQmlComponent component(&engine, QUrl(QStringLiteral("qrc:/qml/Main.qml")));
        QScopedPointer<QObject> root(component.create());
        QVERIFY2(root, qPrintable(component.errorString()));
        auto *window = qobject_cast<QQuickWindow *>(root.data());
        QVERIFY(window);
        window->resize(1280, 820);
        root->setProperty("page", 2);
        QVERIFY(QMetaObject::invokeMethod(root.data(), "loadStatistics"));
        waitForBackendIdle(backend);
        backend.dismissError();
        auto *stats = findByName(root.data(), "statsScroll");
        QVERIFY(stats);
        trendsScreens(window, stats);
        waitForBackendIdle(backend);

        QFile args(dir.filePath("series-args"));
        QVERIFY(args.open(QIODevice::ReadOnly));
        QVERIFY(args.readAll().contains("stats series --days 28 --interval day --split item --measure focus\n"));
        auto *chart = findByName(stats, "trendsChart");
        QVERIFY(chart);
        chart->setProperty("report", fixture("stats_series_day").toVariantMap());
        QCOMPARE(chart->property("axes").toList().size(), 3);
        chart->setProperty("report", fixture("stats_series_split_item").toVariantMap());
        QCOMPARE(chart->property("axes").toList().size(), 1);
        // Two measures with identical domains still get separate axes.
        auto sameScale = TrackingFixture::trendMonth({"focus", "quality"}, false);
        auto ratings = sameScale.value("series").toArray();
        auto quality = ratings[1].toObject();
        quality["scale_max"] = 5;
        quality["points"] = ratings[0].toObject().value("points");
        ratings[1] = quality;
        sameScale["series"] = ratings;
        chart->setProperty("report", sameScale.toVariantMap());
        QCOMPARE(chart->property("axes").toList().size(), 2);
        auto overflow = fixture("stats_series_split_item");
        auto series = overflow.value("series").toArray();
        while (series.size() < 9) {
            auto line = series.first().toObject();
            line["key"] = QString::number(series.size());
            series.append(line);
        }
        overflow["series"] = series;
        chart->setProperty("report", overflow.toVariantMap());
        QCOMPARE(chart->property("shown").toList().size(), 8);
        auto *ninth = findItemByName(chart, "trendsLine_8");
        QVERIFY(ninth && !ninth->property("enabled").toBool());
        QVERIFY(QMetaObject::invokeMethod(findItemByName(chart, "trendsHide_0"), "clicked"));
        QVERIFY(ninth->property("enabled").toBool());
        QVERIFY(QMetaObject::invokeMethod(ninth, "clicked"));
        QCOMPARE(chart->property("shown").toList().size(), 8);
        const QVariant day31("2031-04-01");
        QVERIFY(QMetaObject::invokeMethod(stats, "setCustom", Q_ARG(QVariant, day31), Q_ARG(QVariant, QVariant("2031-05-01"))));
        QCOMPARE(chart->property("interval").toString(), QString("day"));
        QVERIFY(QMetaObject::invokeMethod(stats, "setCustom", Q_ARG(QVariant, day31), Q_ARG(QVariant, QVariant("2031-05-02"))));
        QCOMPARE(chart->property("interval").toString(), QString("week"));
        QVERIFY(QMetaObject::invokeMethod(findItemByName(chart, "trendsInterval_day"), "clicked"));
        QVERIFY(QMetaObject::invokeMethod(stats, "setFilter", Q_ARG(QVariant, QVariant("project")), Q_ARG(QVariant, QVariant("study"))));
        QCOMPARE(chart->property("interval").toString(), QString("day"));
        auto *bar = stats->property("filterBar").value<QObject *>();
        QVERIFY(bar);
        QVERIFY(QMetaObject::invokeMethod(bar, "setMetricRange", Q_ARG(QVariant, QVariant("minutes")),
                                          Q_ARG(QVariant, QVariant(10)), Q_ARG(QVariant, QVariant(60))));
        QVERIFY(QMetaObject::invokeMethod(bar, "setMetricRange", Q_ARG(QVariant, QVariant("focus")),
                                          Q_ARG(QVariant, QVariant(3.5)), Q_ARG(QVariant, QVariant(""))));
        waitForBackendIdle(backend);
        const auto filtered = args.readAll().trimmed().split('\n').last();
        QCOMPARE(filtered, QByteArray("stats series --from 2031-04-01 --to 2031-05-02 --project study "
                                      "--min-minutes 10 --max-minutes 60 --interval day --measure minutes --min focus=3.5"));
    }

    void trendsMeasureAxesAndHeaderFocus() {
        QTemporaryDir dir;
        fake(dir);
        const QStringList ids{"minutes", "focus", "quality", "distractions_per_hour", "sessions"};
        const QList<int> low{0, 1, 1, 0, 0}, high{100, 5, 10, 5, 5};
        QJsonArray measures;
        for (const QString &id : ids) {
            measures.append(id);
            write(dir.filePath(id + ".json"), QJsonDocument(TrackingFixture::trendMonth(measures, false)).toJson());
        }
        const QString cli = dir.filePath("chart-cli");
        write(cli, "#!/bin/sh\ncd '" + dir.path().toUtf8() + "'\n" + R"SH(
case "$1 $2" in
    "stats series")
        while [ -n "$1" ]; do
            if [ "$1" = "--measure" ]; then shift; measure=$1; fi
            shift
        done
        cat "$measure.json" ;;
    *) exec ./salah "$@" ;;
esac
)SH");
        QFile::setPermissions(cli, QFile::ReadOwner | QFile::WriteOwner | QFile::ExeOwner);
        TrackingUiPreviewBackend backend(cli, daemon_path(dir), {}, {}, TrackingFixture::statsTable("week"));
        Theme theme(dir.path());
        QQmlEngine engine;
        engine.rootContext()->setContextProperty("backend", &backend);
        engine.rootContext()->setContextProperty("theme", &theme);
        QQmlComponent component(&engine, QUrl(QStringLiteral("qrc:/qml/Main.qml")));
        QScopedPointer<QObject> root(component.create());
        QVERIFY2(root, qPrintable(component.errorString()));
        auto *window = qobject_cast<QQuickWindow *>(root.data());
        window->resize(1280, 820);
        window->requestActivate();
        root->setProperty("page", 2);
        QVERIFY(QMetaObject::invokeMethod(root.data(), "loadStatistics"));
        waitForBackendIdle(backend);
        backend.dismissError();
        auto *stats = findByName(window, "statsScroll");
        auto *chart = qobject_cast<QQuickItem *>(findByName(stats, "trendsChart"));
        auto *flick = stats->property("contentItem").value<QQuickItem *>();
        auto *tip = findByName(window, "statsTooltip");
        QVERIFY(chart && flick && tip);
        auto item = [&](const QString &name) { return qobject_cast<QQuickItem *>(findItemByName(chart, name)); };
        auto center = [](QQuickItem *target) {
            return target->mapToScene(target->boundingRect().center()).toPoint();
        };
        auto align = [&](QQuickItem *target) {
            flick->setProperty("contentY", flick->property("contentY").toReal() + target->mapToItem(flick, QPointF()).y() - 12);
        };
        for (int n = 1; n <= ids.size(); ++n) {
            if (n > 1)
                QVERIFY(QMetaObject::invokeMethod(item("trendsMeasure_" + ids[n - 1]), "clicked"));
            QTRY_COMPARE(chart->property("axes").toList().size(), n);
            QCoreApplication::processEvents();
            auto *plot = item("trendsPlot");
            auto *hover = item("trendsHover");
            QVERIFY(plot && hover);
            const bool relative = n > 4;
            QCOMPARE(chart->property("normalized").toBool(), relative);
            QCOMPARE(plot->property("axes").toList().size(), relative ? 1 : n);
            QCOMPARE(chart->property("extraAxes").toInt(), relative ? 1 : 0);
            const auto axes = chart->property("axes").toList();
            const auto series = backend.trends().value("series").toList();
            for (int j = 0; j < n; ++j) {
                const auto axis = axes[j].toMap();
                QCOMPARE(axis.value("measure").toString(), ids[j]);
                QCOMPARE(axis.value("low").toInt(), low[j]);
                QCOMPARE(axis.value("high").toInt(), high[j]);
            }
            QTest::mouseMove(window, QPoint(10, 10));
            align(chart);
            const QString prefix = QString("trends-%1-measure").arg(n);
            shotWindow(window, prefix + ".png");
            if (n == 4) continue;

            // Locate one isolated dot per stroke, independently scaled from the report.
            QVector<QVector<double>> heights;
            for (int j = 0; j < n; ++j) {
                const auto points = series[j].toMap().value("points").toList();
                double bottom = low[j], top = high[j];
                if (relative) {
                    bottom = std::numeric_limits<double>::infinity();
                    top = 0;
                    for (const auto &point : points) {
                        const auto v = point.toMap().value("value");
                        if (!v.isNull()) { bottom = std::min(bottom, v.toDouble()); top = std::max(top, v.toDouble()); }
                    }
                }
                QVector<double> offsets;
                for (const auto &point : points) {
                    const auto v = point.toMap().value("value");
                    offsets << (v.isNull() ? -1.0 : (top - v.toDouble()) / (top - bottom));
                }
                heights << offsets;
            }
            for (int j = 0; j < n; ++j) {
                int day = -1;
                for (int d = 1; d < heights[j].size() - 1 && day < 0; ++d) {
                    if (heights[j][d] < 0) continue;
                    bool separated = true;
                    for (int k = 0; k < n; ++k)
                        if (j != k && qAbs(heights[j][d] - heights[k][d]) < 0.09) separated = false;
                    if (separated) day = d;
                }
                QVERIFY(day >= 0);
                const QPoint dot = hover->mapToScene({4 + day * plot->property("plotWidth").toDouble() / 27,
                    4 + heights[j][day] * plot->property("graphHeight").toDouble()}).toPoint();
                QTest::mouseMove(window, dot);
                QTRY_COMPARE(chart->property("highlight").toString(), QString("line:%1").arg(j));
                QVERIFY(tip->property("visible").toBool());
                const auto tipRows = tip->property("text").toString().split('\n');
                QCOMPARE(tipRows.size(), n + 1);
                for (int k = 0; k < n; ++k) {
                    const auto line = series[k].toMap();
                    const auto point = line.value("points").toList()[day].toMap();
                    QString unit = line.value("unit").toString();
                    if (unit.isEmpty()) unit = "/" + line.value("scale_max").toString();
                    if (ids[k] == "sessions" && point.value("value").toInt() == 1) unit = "session";
                    QVERIFY(tipRows[k + 1].contains(line.value("label").toString()));
                    QVERIFY(tipRows[k + 1].contains(point.value("value").isNull() ? QString("—") : unit));
                    QVERIFY(tipRows[k + 1].contains(QString("%1 session").arg(point.value("sessions").toInt())));
                    if (!relative) QCOMPARE(item("trendsAxis_" + ids[k])->opacity(), j == k ? 1.0 : 0.35);
                }
                shotWindow(window, prefix + "-hover-" + ids[j] + ".png");
                if (n == 3 && j == 1) {
                    QTest::mouseClick(window, Qt::LeftButton, {}, dot);
                    QTest::mouseMove(window, center(item("trendsAxis_minutes")));
                    QCOMPARE(chart->property("highlight").toString(), QString("line:1"));
                    QVERIFY(hasVisualText(window, "Focus · pinned"));
                    shotWindow(window, "trends-pinned.png");
                    QTest::keyClick(window, Qt::Key_Escape);
                    QTRY_VERIFY(chart->property("highlight").toString().isEmpty());
                }
            }
            if (n == 3) {
                auto *axis = item("trendsAxis_quality");
                auto *chip = item("trendsLine_0");
                QTest::mouseMove(window, center(axis));
                QCOMPARE(chart->property("highlight").toString(), QString("line:2"));
                QTest::mouseClick(window, Qt::LeftButton, {}, center(axis));
                QCOMPARE(chart->property("pinned").toString(), QString("line:2"));
                QTest::mouseClick(window, Qt::LeftButton, {}, center(axis));
                QVERIFY(chart->property("highlight").toString().isEmpty());
                QTest::mouseMove(window, center(chip));
                QCOMPARE(chart->property("highlight").toString(), QString("line:0"));
                QTest::mouseClick(window, Qt::LeftButton, {}, center(chip));
                QCOMPARE(chart->property("pinned").toString(), QString("line:0"));
                QTest::mouseClick(window, Qt::LeftButton, {}, center(chip));
                QTest::mouseMove(window, QPoint(10, 10));
                chip->forceActiveFocus(Qt::TabFocusReason);
                QTest::keyClick(window, Qt::Key_Tab);
                QTRY_COMPARE(chart->property("highlight").toString(), QString("line:1"));
                QTest::keyClick(window, Qt::Key_Space);
                QCOMPARE(chart->property("pinned").toString(), QString("line:1"));
                QTest::keyClick(window, Qt::Key_Escape);
            }
        }
        QVERIFY(!item("trendsAxesView")->isEnabled());
        QVERIFY(hasVisualText(window, "+1 beyond the 4-axis limit"));
        QVERIFY(QMetaObject::invokeMethod(item("trendsMeasure_sessions"), "clicked"));
        QTRY_VERIFY(!chart->property("normalized").toBool());
        QVERIFY(QMetaObject::invokeMethod(stats, "setTab", Q_ARG(QVariant, QVariant("table"))));
        waitForBackendIdle(backend);
        auto *table = qobject_cast<QQuickItem *>(findByName(stats, "generalTable"));
        QVERIFY(table);
        auto *header = qobject_cast<QQuickItem *>(findItemByName(table, "tableHeader_focus"));
        auto *minutes = qobject_cast<QQuickItem *>(findItemByName(table, "tableHeader_minutes"));
        QVERIFY(header && minutes);
        align(table);
        QTest::mouseMove(window, center(header));
        QTRY_COMPARE(table->property("hoveredHeader").toString(), QString("focus"));
        QCOMPARE(header->opacity(), 1.0);
        QCOMPARE(minutes->opacity(), 0.35);
        QVERIFY(hasVisualText(window, "1–5"));
        QVERIFY(hasVisualText(window, "0–1000"));
        shotWindow(window, "table-header-focus.png");
        QTest::mouseClick(window, Qt::LeftButton, {}, center(header));
        QCOMPARE(table->property("sortKey").toString(), QString("focus"));
        QTest::mouseMove(window, QPoint(10, 10));
        QCOMPARE(minutes->opacity(), 1.0);
    }

    static QJsonArray backlogRows() {
        const QJsonObject base = readJson(QStringLiteral(TEST_SOURCE_DIR "/../../crates/salah-cli/tests/fixtures/rpc/backlog_list.json")).object().value("result").toArray().first().toObject();
        auto row = [&](const QString &id, const QString &title, const QString &project, const QString &name,
                       const QString &color, const QString &epic, int minutes, int notes, int links,
                       const QJsonArray &tags = {}, const QJsonArray &defaults = {}) {
            QJsonObject r = base;
            r["id"] = id; r["title"] = title; r["epic_id"] = epic.isEmpty() ? QJsonValue(QJsonValue::Null) : QJsonValue(epic);
            r["project_id"] = project.isEmpty() ? QJsonValue(QJsonValue::Null) : QJsonValue(project);
            r["tag_ids"] = tags;
            r["project"] = project.isEmpty() ? QJsonValue(QJsonValue::Null)
                : QJsonValue(QJsonObject{{"id", project}, {"name", name}, {"color", color}, {"tag_ids", defaults}});
            r["planned_minutes"] = minutes > 0 ? QJsonValue(minutes) : QJsonValue(QJsonValue::Null);
            r["resources"] = QJsonObject{{"notes", notes}, {"links", links}, {"reminders", 0}};
            return r;
        };
        return QJsonArray{
            row("b1", "Read chapter 4", "study", "Study", "#4f7a6a", "e-grammar", 40, 1, 2, {"faith"}, {"learning"}),
            row("b2", "Verb tables", "study", "Study", "#4f7a6a", "e-grammar", 25, 0, 0, {"learning"}, {"learning"}),
            row("b3", "Sort the reading list", "study", "Study", "#4f7a6a", "", 0, 0, 1, {}, {"learning"}),
            row("b4", "Review Juz 30", "quran", "Quran", "#7a6a4f", "e-juz", 30, 2, 0, {"faith"}, {"faith"}),
            row("b5", "Call the bank", "", "", "", "", 15, 0, 0, {"learning"})};
    }
    void taskTagFilterScreens() {
        QTemporaryDir dir;
        const QJsonArray tasks{
            QJsonObject{{"id", "read"}, {"title", "Read Quran"}, {"project_id", "quran"},
                        {"epic_id", "e-juz"}, {"tag_ids", QJsonArray{"learning"}}},
            QJsonObject{{"id", "review"}, {"title", "Review yesterday’s reading"}, {"project_id", "quran"},
                        {"epic_id", "e-tajweed"}, {"tag_ids", QJsonArray{}}},
            QJsonObject{{"id", "walk"}, {"title", "Morning walk"}, {"tag_ids", QJsonArray{"learning"}}}};
        TrackingUiPreviewBackend backend(fake(dir), daemon_path(dir), tasks, backlogRows(),
                                         fixture("stats_table_tag_items"));
        Theme theme(dir.path());
        QQmlEngine engine;
        engine.rootContext()->setContextProperty("backend", &backend);
        engine.rootContext()->setContextProperty("theme", &theme);
        QQmlComponent component(&engine, QUrl("qrc:/qml/Main.qml"));
        QScopedPointer<QObject> root(component.create());
        QVERIFY2(root, qPrintable(component.errorString()));
        auto *window = qobject_cast<QQuickWindow *>(root.data());
        QVERIFY(window);
        window->resize(1280, 820);
        window->setProperty("page", 2);

        auto *stats = findByName(window, "statsScroll");
        QVERIFY(stats);
        auto *bar = stats->property("filterBar").value<QQuickItem *>();
        QVERIFY(bar);
        qreal previousY = -1;
        for (const char *name : {"statsRangeList", "statsProjectList", "statsEpicList",
                                 "statsTaskList", "statsTagList", "statsMetricList"}) {
            auto *list = qobject_cast<QQuickItem *>(findItemByName(bar, name));
            QVERIFY2(list && list->isVisible(), name);
            const qreal y = list->mapToItem(bar, QPointF()).y();
            QVERIFY2(y > previousY, name);
            previousY = y;
        }
        auto *search = findItemByName(bar, "statsTaskSearch");
        auto *allTasks = findItemByName(bar, "statsTaskAll");
        QVERIFY(search && allTasks);
        QCOMPARE(search->property("height").toReal(), allTasks->property("height").toReal());
        auto *searchBackground = search->property("background").value<QQuickItem *>();
        auto *chipBackground = allTasks->property("background").value<QQuickItem *>();
        QVERIFY(searchBackground && chipBackground);
        QCOMPARE(searchBackground->height(), chipBackground->height());
        QCOMPARE(bar->property("projectChoices").toList().size(), 4);
        auto click = [bar](const QString &name) {
            auto *chip = findItemByName(bar, name);
            return chip && chip->property("visible").toBool() && QMetaObject::invokeMethod(chip, "clicked");
        };
        QVERIFY(QMetaObject::invokeMethod(bar, "setFilter", Q_ARG(QVariant, QVariant("project")),
                                          Q_ARG(QVariant, QVariant("quran"))));
        QCOMPARE(bar->property("tagChoices").toList().size(), 1);
        QVERIFY(!findItemByName(bar, "statsTag_faith"));
        QVERIFY(click("statsTask_review"));
        QVERIFY(click("statsTag_learning"));
        QCOMPARE(bar->property("projectId").toString(), QString("quran"));
        QCOMPARE(bar->property("projectChoices").toList().size(), 4);
        QVERIFY(bar->property("itemId").toString().isEmpty());
        QCOMPARE(bar->property("taskChoices").toList().value(0).toMap().value("id").toString(), QString("read"));
        waitForBackendIdle(backend);
        backend.dismissError();
        shotWindow(window, "stats-task-tag-filters.png");
        QVERIFY(click("statsProject_none"));
        QVariant query;
        QVERIFY(QMetaObject::invokeMethod(bar, "query", Q_RETURN_ARG(QVariant, query)));
        QCOMPARE(query.toMap().value("tag_id").toString(), QString("learning"));
        QCOMPARE(query.toMap().value("project_id").toString(), QString("none"));
        QCOMPARE(bar->property("taskChoices").toList().value(0).toMap().value("id").toString(), QString("walk"));
        QVERIFY(QMetaObject::invokeMethod(bar, "setFilter", Q_ARG(QVariant, QVariant("project")),
                                          Q_ARG(QVariant, QVariant("quran"))));
        QVERIFY(click("statsTag_none"));
        QCOMPARE(bar->property("taskChoices").toList().value(0).toMap().value("id").toString(), QString("review"));
        QVERIFY(QMetaObject::invokeMethod(bar, "query", Q_RETURN_ARG(QVariant, query)));
        QCOMPARE(query.toMap().value("tag_id").toString(), QString("none"));
        QVERIFY(QMetaObject::invokeMethod(bar, "setFilter", Q_ARG(QVariant, QVariant("")),
                                          Q_ARG(QVariant, QVariant(""))));
        QVERIFY(QMetaObject::invokeMethod(stats, "setTab", Q_ARG(QVariant, QVariant("table"))));
        auto *table = findByName(window, "generalTable");
        QVERIFY(table);
        QVERIFY(QMetaObject::invokeMethod(table, "setGroup", Q_ARG(QVariant, QVariant("tag"))));
        const auto reportRows = table->property("rows").toList();
        QCOMPARE(reportRows.size(), 2);
        QCOMPARE(reportRows.last().toMap().value("sessions").toInt(), 1);
        QTRY_VERIFY(hasVisualText(window, "No tag"));
        window->resize(1280, 920);
        shotWindow(window, "stats-task-tag-table.png");
        window->resize(1280, 820);

        window->setProperty("page", 3);
        auto *settings = findByName(window, "settingsPage");
        QVERIFY(settings);
        settings->setProperty("section", "projects");
        auto *projects = findByName(window, "projectsSettings");
        QVERIFY(projects);
        QVERIFY(hasVisualText(window, "Default tags for new tasks"));
        waitForBackendIdle(backend);
        backend.dismissError();
        shotWindow(window, "settings-project-default-tags.png");
        settings->setProperty("section", "tags");
        QTRY_COMPARE(visualNamed(window, "tagUsage_learning").size(), 1);
        QCOMPARE(visualNamed(window, "tagUsage_learning").first()->property("text").toString(), QString("2 tasks · 1 project"));
        auto *faithUsage = visualNamed(window, "tagUsage_faith").value(0);
        QVERIFY(faithUsage);
        QCOMPARE(faithUsage->property("text").toString(), QString("0 tasks · 1 project"));
        shotWindow(window, "settings-task-tag-counts.png");

        window->setProperty("page", 5);
        QTRY_COMPARE(visualNamed(window, "backlogProjectDot_quran").size(), 1);
        auto *dot = visualNamed(window, "backlogProjectDot_quran").first();
        QCOMPARE(dot->property("color").value<QColor>(), QColor("#4c8bf5"));
        QCOMPARE(dot->property("width").toReal(), 10.0);
        QCOMPARE(dot->property("height").toReal(), 10.0);
        auto *studyTags = visualNamed(window, "backlogTaskTags_b1").value(0);
        auto *unassignedTags = visualNamed(window, "backlogTaskTags_b5").value(0);
        QVERIFY(studyTags && unassignedTags);
        QCOMPARE(studyTags->property("text").toString(), QString("Faith"));
        QCOMPARE(unassignedTags->property("text").toString(), QString("Learning"));
        shotWindow(window, "backlog-project-dots.png");
        auto *tag = visualNamed(window, "backlogTag_learning").value(0);
        auto *unassigned = visualNamed(window, "backlogProject_none").value(0);
        QVERIFY(unassigned && QMetaObject::invokeMethod(unassigned, "clicked"));
        QVERIFY(tag && QMetaObject::invokeMethod(tag, "clicked"));
        QVERIFY(unassigned->property("visible").toBool());
        QVERIFY(unassigned->property("selected").toBool());
    }
    void taskTagEditorWrites() {
        const QJsonObject added = fixture("item_add_tags");
        QVERIFY(Dto::decode<Dto::MutationResult>(added));
        ItemDraft canonical;
        canonical.update(added.value("changed").toObject().value("items").toArray().first().toObject());
        QCOMPARE(canonical.tagIds().toList(), QVariantList{"<id:1>"});
        QVERIFY(canonical.backlog() && canonical.projectId().isEmpty());
        const auto listed = rpcFixture("items_list").value("result").toArray();
        canonical.update(listed.first().toObject());
        QCOMPARE(canonical.tagIds().toList(), QVariantList{"<id:2>"});
        canonical.update(listed.last().toObject());
        QVERIFY(canonical.tagIds().isValid() && canonical.tagIds().toList().isEmpty());
        canonical.clear();
        QVERIFY(!canonical.tagIds().isValid());

        QTemporaryDir dir;
        TrackingUiPreviewBackend backend(fake(dir), daemon_path(dir), {}, backlogRows());
        Theme theme(dir.path());
        QQmlEngine engine;
        engine.rootContext()->setContextProperty("backend", &backend);
        engine.rootContext()->setContextProperty("theme", &theme);
        ItemDraft backlogDraft;
        backlogDraft.update(backlogRows().first().toObject());
        QQmlComponent component(&engine, QUrl("qrc:/qml/Main.qml"));
        QScopedPointer<QObject> root(component.create());
        QVERIFY2(root, qPrintable(component.errorString()));
        auto *window = qobject_cast<QQuickWindow *>(root.data());
        QVERIFY(window);
        auto *entry = findByName(window, "entryPopup");
        QVERIFY(entry);
        auto *content = entry->property("contentItem").value<QQuickItem *>();
        QVERIFY(content);
        auto *title = findByName(window, "entryTitleField");
        QVERIFY(title);
        auto click = [content](const QString &name) {
            auto *chip = findItemByName(content, name);
            return chip && chip->property("visible").toBool() && QMetaObject::invokeMethod(chip, "clicked");
        };
        auto selected = [content](const QString &name) {
            auto *chip = findItemByName(content, "entryTag_" + name);
            return chip && chip->property("selected").toBool();
        };
        auto submit = [entry](bool keepOpen = false) {
            return QMetaObject::invokeMethod(entry, "submitTitle", Q_ARG(QVariant, QVariant(keepOpen)));
        };
        backend.reload();
        waitForBackendIdle(backend);
        QVERIFY(QMetaObject::invokeMethod(window, "openEntry", Q_ARG(QVariant, QVariant(QVariantMap{}))));
        QTRY_VERIFY(entry->property("opened").toBool());
        QVERIFY(click("entryProject_quran"));
        QVERIFY(selected("faith"));
        QVERIFY(click("entryTag_health") && selected("health"));
        QVERIFY(click("entryProject_study"));
        QVERIFY(selected("learning") && !selected("faith") && !selected("health"));
        title->setProperty("text", "Read chapter");
        shotWindow(window, "task-editor-default-tags.png");
        QVERIFY(submit());
        QTRY_COMPARE(offlineRequests(dir).size(), 1);
        auto params = offlineRequests(dir).last().value("params").toObject();
        QCOMPARE(params.value("project_id").toString(), QString("study"));
        QVERIFY(!params.contains("tag_ids"));

        window->setProperty("page", 5);
        QVERIFY(QMetaObject::invokeMethod(window, "openBacklogEntry"));
        QTRY_VERIFY(entry->property("opened").toBool());
        QVERIFY(click("entryProject_quran") && selected("faith"));
        QVERIFY(click("entryTag_faith") && !selected("faith"));
        title->setProperty("text", "Untagged backlog task");
        QVERIFY(submit(true));
        QTRY_COMPARE(offlineRequests(dir).size(), 2);
        params = offlineRequests(dir).last().value("params").toObject();
        QCOMPARE(params.value("tag_ids"), QJsonValue(QJsonArray{}));
        QVERIFY(params.value("backlog").toBool());
        QTRY_VERIFY(selected("faith"));
        QVERIFY(click("noProjectChip"));
        QVERIFY(click("entryTag_learning") && selected("learning"));
        title->setProperty("text", "Read without a project");
        QVERIFY(submit());
        QTRY_COMPARE(offlineRequests(dir).size(), 3);
        params = offlineRequests(dir).last().value("params").toObject();
        QCOMPARE(params.value("tag_ids"), QJsonValue(QJsonArray{"learning"}));
        QVERIFY(!params.contains("project_id"));

        window->setProperty("editItem", QVariant::fromValue(&backlogDraft));
        window->setProperty("entryVisible", true);
        QTRY_VERIFY(entry->property("opened").toBool());
        QVERIFY(selected("faith") && !selected("learning"));
        shotWindow(window, "backlog-editor-task-tags.png");
        QVERIFY(click("entryProject_fitness") && selected("faith") && !selected("health"));
        QVERIFY(click("entryTag_faith") && !selected("faith"));
        const auto openedVersion = backlogDraft.version();
        auto newer = backlogRows().first().toObject();
        newer["version"] = openedVersion + 1;
        newer["tag_ids"] = QJsonArray{"faith", "learning"};
        backlogDraft.update(newer);
        QVERIFY(submit());
        QTRY_COMPARE(offlineRequests(dir).size(), 4);
        QCOMPARE(offlineRequests(dir).last().value("method").toString(), QString("item.edit"));
        params = offlineRequests(dir).last().value("params").toObject();
        QCOMPARE(params.value("id").toString(), QString("b1"));
        QCOMPARE(params.value("expected_version").toInteger(), openedVersion);
        QCOMPARE(params.value("project_id").toString(), QString("fitness"));
        QCOMPARE(params.value("tag_ids"), QJsonValue(QJsonArray{}));
    }
    void backlogRequestsFollowCanonicalFixtures() {
        for (const char *name : {"item_add_backlog", "item_schedule", "item_backlog"})
            QVERIFY2(Dto::decode<Dto::MutationResult>(fixture(name)), name);
        QTemporaryDir dir; FakeDaemon daemon(dir.filePath("salah.sock")); if (!daemon.ok()) QSKIP("AF_UNIX unavailable in sandbox");
        auto state = trackingState();
        state->backlog = backlogRows();
        daemon.setHandler(trackingHandler(state));
        Backend backend(nullptr, QString(), 3000, daemon_path(dir));
        backend.reload();
        waitForBackendIdle(backend);
        backend.loadBacklog("", "study");
        QTRY_COMPARE_WITH_TIMEOUT(backend.backlogItems().size(), 3, 3000);
        QCOMPARE(lastRequest(daemon, "backlog.list").value("params").toObject().value("project_id").toString(), QString("study"));
        backend.loadBacklog("", "");
        QTRY_COMPARE_WITH_TIMEOUT(backend.backlogItems().size(), 5, 3000);

        backend.scheduleItem("b1", "2031-05-15", "asr");
        QTRY_VERIFY_WITH_TIMEOUT(!lastRequest(daemon, "item.schedule").isEmpty(), 3000);
        QJsonObject params = lastRequest(daemon, "item.schedule").value("params").toObject();
        QCOMPARE(params.value("id").toString(), QString("b1"));
        QCOMPARE(params.value("day").toString(), QString("2031-05-15"));
        QCOMPARE(params.value("block").toString(), QString("asr"));
        QVERIFY(params.contains("expected_version") && params.contains("op_id"));

        backend.moveBacklogItem("b2", "b1", true);
        QTRY_VERIFY_WITH_TIMEOUT(!lastRequest(daemon, "item.move").isEmpty(), 3000);
        params = lastRequest(daemon, "item.move").value("params").toObject();
        QVERIFY(params.value("block").isNull());
        QCOMPARE(params.value("before_id").toString(), QString("b1"));
        QVERIFY(!params.contains("after_id"));

        backend.sendToBacklog("deep");
        QTRY_VERIFY_WITH_TIMEOUT(!lastRequest(daemon, "item.backlog").isEmpty(), 3000);
        QCOMPARE(lastRequest(daemon, "item.backlog").value("params").toObject().value("id").toString(), QString("deep"));

        backend.saveItem(QVariantMap{{"title", "Plan trip"}, {"backlog", true}, {"repeat", "none"}});
        QTRY_VERIFY_WITH_TIMEOUT(!lastRequest(daemon, "item.add").isEmpty(), 3000);
        params = lastRequest(daemon, "item.add").value("params").toObject();
        QVERIFY(params.value("backlog").toBool());
        QVERIFY(!params.contains("block") && !params.contains("date"));
        QVERIFY2(backend.error().isEmpty(), qPrintable(backend.error()));
    }
    void backlogScreens() {
        QTemporaryDir dir; FakeDaemon daemon(dir.filePath("salah.sock")); if (!daemon.ok()) QSKIP("AF_UNIX unavailable in sandbox");
        auto state = trackingState();
        state->backlog = backlogRows();
        {
            // One one-time item in view: only those offer "-> Backlog".
            QJsonArray blocks = state->day.value("blocks").toArray();
            for (int b = 0; b < blocks.size(); ++b) {
                QJsonObject block = blocks.at(b).toObject();
                QJsonArray items = block.value("items").toArray();
                for (int i = 0; i < items.size(); ++i) {
                    QJsonObject item = items.at(i).toObject();
                    if (item.value("id").toString() == "dhikr") { item["repeat"] = "none"; items[i] = item; }
                }
                block["items"] = items; blocks[b] = block;
            }
            state->day["blocks"] = blocks;
        }
        daemon.setHandler(trackingHandler(state));
        Backend backend(nullptr, QString(), 3000, daemon_path(dir));
        Theme theme(dir.path());
        QQmlEngine engine; engine.rootContext()->setContextProperty("backend", &backend);
        engine.rootContext()->setContextProperty("theme", &theme);
        QQmlComponent component(&engine, QUrl::fromLocalFile(QStringLiteral(TEST_SOURCE_DIR "/../src/qml/Main.qml")));
        QScopedPointer<QObject> root(component.create()); QVERIFY2(root, qPrintable(component.errorString()));
        auto *window = qobject_cast<QQuickWindow *>(root.data()); QVERIFY(window);
        window->setWidth(1440); window->setHeight(900); window->show();
        backend.reload();
        waitForBackendIdle(backend);
        shotWindow(window, "today-to-backlog.png");
        bool anyToBacklog = false;
        for (QObject *button : visualNamed(window, "toBacklogButton"))
            anyToBacklog = anyToBacklog || button->property("visible").toBool();
        QVERIFY(anyToBacklog);

        root->setProperty("page", 5);
        QTRY_COMPARE_WITH_TIMEOUT(backend.backlogItems().size(), 5, 3000);
        shotWindow(window, "backlog-page.png");
        QObject *list = findByName(root.data(), "backlogTaskList"); QVERIFY(list);
        // 3 project headings + 2 epic headings + (study has one epic-less group) + 5 tasks.
        QVERIFY(list->property("count").toInt() >= 10);
        QVERIFY(!visualNamed(window, "backlogHandle_b1").isEmpty());
        QObject *project = visualNamed(window, "backlogProject_quran").value(0); QVERIFY(project);
        QVERIFY(QMetaObject::invokeMethod(project, "clicked"));
        QTRY_COMPARE_WITH_TIMEOUT(backend.backlogItems().size(), 1, 3000);
        QCOMPARE(lastRequest(daemon, "backlog.list").value("params").toObject().value("project_id").toString(), QString("quran"));
        shotWindow(window, "backlog-filtered.png");
        QVERIFY(QMetaObject::invokeMethod(visualNamed(window, "backlogProject_").value(0), "clicked"));
        QTRY_COMPARE_WITH_TIMEOUT(backend.backlogItems().size(), 5, 3000);
        QVERIFY(QMetaObject::invokeMethod(visualNamed(window, "backlogTag_learning").value(0), "clicked"));
        QTRY_COMPARE_WITH_TIMEOUT(backend.backlogItems().size(), 2, 3000);
        QCOMPARE(backend.backlogItems().first().toMap().value("id").toString(), QString("b2"));
        QCOMPARE(backend.backlogItems().last().toMap().value("id").toString(), QString("b5"));
        QVERIFY(QMetaObject::invokeMethod(visualNamed(window, "backlogProject_none").value(0), "clicked"));
        QTRY_COMPARE_WITH_TIMEOUT(backend.backlogItems().size(), 1, 3000);
        QCOMPARE(backend.backlogItems().first().toMap().value("id").toString(), QString("b5"));
        QCOMPARE(lastRequest(daemon, "backlog.list").value("params").toObject(),
                 (QJsonObject{{"project_id", "none"}, {"tag_id", "learning"}}));
        shotWindow(window, "backlog-filtered-task-tag.png");
        QVERIFY(QMetaObject::invokeMethod(visualNamed(window, "backlogProject_").value(0), "clicked"));
        QVERIFY(QMetaObject::invokeMethod(visualNamed(window, "backlogTag_none").value(0), "clicked"));
        QTRY_COMPARE_WITH_TIMEOUT(backend.backlogItems().value(0).toMap().value("id").toString(), QString("b3"), 3000);
        QVERIFY(QMetaObject::invokeMethod(visualNamed(window, "backlogTag_").value(0), "clicked"));
        QTRY_COMPARE_WITH_TIMEOUT(backend.backlogItems().size(), 5, 3000);

        QObject *dialog = findByName(root.data(), "scheduleDialog"); QVERIFY(dialog);
        QVERIFY(QMetaObject::invokeMethod(root.data(), "openSchedule", Q_ARG(QVariant, backend.backlogItems().first())));
        QTRY_VERIFY_WITH_TIMEOUT(dialog->property("visible").toBool(), 2000);
        QObject *tomorrow = findItemByName(dialog->property("contentItem").value<QQuickItem *>(), "scheduleTomorrow"); QVERIFY(tomorrow);
        QVERIFY(QMetaObject::invokeMethod(tomorrow, "clicked"));
        shotWindow(window, "schedule-dialog.png");
        QObject *dateChip = findItemByName(dialog->property("contentItem").value<QQuickItem *>(), "scheduleDate");
        QVERIFY(QMetaObject::invokeMethod(dateChip, "clicked"));
        shotWindow(window, "schedule-dialog-date.png");
        QVERIFY(QMetaObject::invokeMethod(tomorrow, "clicked"));
        QObject *asr = findItemByName(dialog->property("contentItem").value<QQuickItem *>(), "scheduleBlock_asr");
        QVERIFY(QMetaObject::invokeMethod(asr, "clicked"));
        QVERIFY(dialog->property("canSave").toBool());
        QVERIFY(QMetaObject::invokeMethod(findItemByName(dialog->property("contentItem").value<QQuickItem *>(), "scheduleConfirm"), "clicked"));
        QTRY_VERIFY_WITH_TIMEOUT(!lastRequest(daemon, "item.schedule").isEmpty(), 3000);
        const QJsonObject params = lastRequest(daemon, "item.schedule").value("params").toObject();
        QCOMPARE(params.value("block").toString(), QString("asr"));
        QCOMPARE(params.value("day").toString(), dialog->property("tomorrowText").toString());
        QTRY_VERIFY_WITH_TIMEOUT(!dialog->property("visible").toBool(), 3000);
        QVERIFY2(backend.error().isEmpty(), qPrintable(backend.error()));
        window->hide();
    }
    void trackingUiScreens() {
        QTemporaryDir dir; FakeDaemon daemon(dir.filePath("salah.sock")); if (!daemon.ok()) QSKIP("AF_UNIX unavailable in sandbox");
        auto state = trackingState();
        daemon.setHandler(trackingHandler(state));
        Backend backend(nullptr, QString(), 3000, daemon_path(dir));
        Theme theme(dir.path());
        QQmlEngine engine; engine.rootContext()->setContextProperty("backend", &backend);
        engine.rootContext()->setContextProperty("theme", &theme);
        QQmlComponent component(&engine, QUrl::fromLocalFile(QStringLiteral(TEST_SOURCE_DIR "/../src/qml/Main.qml")));
        QScopedPointer<QObject> root(component.create()); QVERIFY2(root, qPrintable(component.errorString()));
        auto *window = qobject_cast<QQuickWindow *>(root.data()); QVERIFY(window);
        window->setWidth(1440); window->setHeight(900); window->show();
        backend.reload();
        waitForBackendIdle(backend);
        QTRY_COMPARE_WITH_TIMEOUT(backend.projects().size(), 4, 3000);
        QTRY_COMPARE_WITH_TIMEOUT(backend.epics().size(), 5, 3000);
        shotWindow(window, "today.png");

        QObject *settings = findByName(root.data(), "settingsPage"); QVERIFY(settings);
        root->setProperty("page", 3);
        settings->setProperty("section", "general");
        shotWindow(window, "settings-general.png");
        QVERIFY(hasLabelText(settings, "Sleep time"));
        QVERIFY(hasLabelText(settings, "Prayer calculation"));
        settings->setProperty("section", "projects");
        QObject *projectsPane = findByName(root.data(), "projectsSettings"); QVERIFY(projectsPane);
        shotWindow(window, "settings-projects-new.png");
        const QVariant quran = backend.projects().first();
        QVERIFY(QMetaObject::invokeMethod(projectsPane, "startEdit", Q_ARG(QVariant, quran)));
        shotWindow(window, "settings-projects-edit.png");
        QCOMPARE(projectsPane->property("editId").toString(), QString("quran"));
        // Settings -> Projects lists the project's epics; only an epic without
        // sessions can be removed, the rest are finished.
        QObject *epicList = findByName(root.data(), "projectEpics"); QVERIFY(epicList);
        QCOMPARE(epicList->property("rows").toList().size(), 2);
        shotWindow(window, "settings-epics-quran.png");
        QVERIFY(QMetaObject::invokeMethod(projectsPane, "startEdit", Q_ARG(QVariant, backend.projects().at(1))));
        QCOMPARE(epicList->property("rows").toList().size(), 3);
        int removable = 0;
        for (QObject *object : visualNamed(window, "epicRemoveButton"))
            if (object->property("visible").toBool()) ++removable;
        QCOMPARE(removable, 1);
        shotWindow(window, "settings-epics-study.png");
        QObject *emptyRow = visualNamed(window, "epicRow_e-empty").value(0); QVERIFY(emptyRow);
        QObject *finish = findItemByName(emptyRow, "epicStatusButton"); QVERIFY(finish);
        QCOMPARE(finish->property("text").toString(), QString("Finish"));
        QVERIFY(QMetaObject::invokeMethod(finish, "clicked"));
        QTRY_VERIFY_WITH_TIMEOUT(!lastRequest(daemon, "epic.edit").isEmpty(), 3000);
        QCOMPARE(lastRequest(daemon, "epic.edit").value("params").toObject().value("status").toString(), QString("finished"));
        {
            // Rename through the UI: the field is filled, Save sends epic.edit with the new name.
            QVERIFY(QMetaObject::invokeMethod(findItemByName(emptyRow, "epicRenameButton"), "clicked"));
            QObject *field = findItemByName(emptyRow, "epicRenameField"); QVERIFY(field);
            QCOMPARE(field->property("text").toString(), QString("Reading list"));
            field->setProperty("text", "Reading shelf");
            QVERIFY(QMetaObject::invokeMethod(findItemByName(emptyRow, "epicRenameSave"), "clicked"));
            QTRY_COMPARE_WITH_TIMEOUT(lastRequest(daemon, "epic.edit").value("params").toObject().value("name").toString(),
                                      QString("Reading shelf"), 3000);
        }
        QVERIFY(QMetaObject::invokeMethod(findItemByName(emptyRow, "epicRemoveButton"), "clicked"));
        QVERIFY(QMetaObject::invokeMethod(findItemByName(emptyRow, "epicRemoveConfirm"), "clicked"));
        QTRY_VERIFY_WITH_TIMEOUT(!lastRequest(daemon, "epic.remove").isEmpty(), 3000);
        QCOMPARE(lastRequest(daemon, "epic.remove").value("params").toObject().value("id").toString(), QString("e-empty"));
        settings->setProperty("section", "tags");
        QTRY_COMPARE_WITH_TIMEOUT(backend.trackingItems().size(), 6, 3000);
        QTRY_COMPARE(visualNamed(window, "tagUsage_learning").size(), 1);
        QCOMPARE(visualNamed(window, "tagUsage_learning").first()->property("text").toString(), QString("3 tasks · 1 project"));
        shotWindow(window, "settings-tags.png");
        settings->setProperty("section", "metrics");
        QObject *metricsPane = findByName(root.data(), "metricsSettings"); QVERIFY(metricsPane);
        QVERIFY(QMetaObject::invokeMethod(metricsPane, "startEdit", Q_ARG(QVariant, backend.metrics().at(2))));
        shotWindow(window, "settings-metrics.png");

        root->setProperty("page", 0);
        QVERIFY(QMetaObject::invokeMethod(root.data(), "openEntry", Q_ARG(QVariant, QVariant("deep"))));
        shotWindow(window, "item-editor.png");
        {
            // Epic chips: only the project's active epics, "No epic" by default
            // for a task without one; the saved draft carries or clears epic_id.
            QObject *entry = findByName(root.data(), "entryPopup"); QVERIFY(entry);
            QCOMPARE(entry->property("epicId").toString(), QString("e-grammar"));
            QCOMPARE(entry->property("epicChoices").toList().size(), 2);
            auto *content = entry->property("contentItem").value<QQuickItem *>(); QVERIFY(content);
            auto chip = [&](const QString &name) -> QObject * {
                for (QQuickItem *child : quickDescendants(content)) if (child->objectName() == name) return child;
                return nullptr;
            };
            QVERIFY(chip("noEpicChip") && chip("epicChip_e-grammar") && chip("epicChip_e-empty"));
            QVERIFY(!chip("epicChip_e-old"));
            shotWindow(window, "item-editor-epics.png");
            QVERIFY(QMetaObject::invokeMethod(chip("epicChip_e-empty"), "clicked"));
            QVariant draft;
            QVERIFY(QMetaObject::invokeMethod(entry, "draft", Q_RETURN_ARG(QVariant, draft)));
            QCOMPARE(draft.toMap().value("epic_id").toString(), QString("e-empty"));
            QVERIFY(QMetaObject::invokeMethod(chip("noEpicChip"), "clicked"));
            QVERIFY(QMetaObject::invokeMethod(entry, "draft", Q_RETURN_ARG(QVariant, draft)));
            QVERIFY(draft.toMap().contains("epic_id"));
            QCOMPARE(draft.toMap().value("epic_id").toString(), QString());
            // Another project: its own epics, and none chosen.
            QVERIFY(QMetaObject::invokeMethod(entry, "selectProject", Q_ARG(QVariant, QVariant("quran"))));
            QCOMPARE(entry->property("epicChoices").toList().size(), 2);
            QCOMPARE(entry->property("epicId").toString(), QString());
            QVERIFY(QMetaObject::invokeMethod(entry, "selectProject", Q_ARG(QVariant, QVariant("study"))));
            QVERIFY(QMetaObject::invokeMethod(chip("epicChip_e-grammar"), "clicked"));
            QCOMPARE(entry->property("epicId").toString(), QString("e-grammar"));
        }
        {
            QObject *entry = findByName(root.data(), "entryPopup");
            QObject *form = entry ? entry : nullptr;
            if (form) QVERIFY(QMetaObject::invokeMethod(form, "toggleMetric", Q_ARG(QVariant, QVariant("quality"))));
            shotWindow(window, "item-editor-asks.png");
        }
        root->setProperty("entryVisible", false);

        // Today with the session lists of a timed, a ticked and a running item open.
        QObject *timeline = nullptr;
        for (QObject *object : root->findChildren<QObject *>())
            if (object->property("expanded").isValid() && object->metaObject()->indexOfMethod("toggleExpanded(QVariant)") >= 0) timeline = object;
        QVERIFY(timeline);
        for (const char *id : {"quran", "walk", "deep"})
            QVERIFY(QMetaObject::invokeMethod(timeline, "toggleExpanded", Q_ARG(QVariant, QVariant(id))));
        shotWindow(window, "today-sessions.png");
        // A session row names its epic.
        QVERIFY(hasVisualText(window, "Memorise Juz 30"));
        shotWindow(window, "session-notes.png");
        QQuickItem *list = timelineView(root.data()); QVERIFY(list);
        list->setProperty("contentY", 420);
        shotWindow(window, "today-sessions-scrolled.png");
        list->setProperty("contentY", 0);
        QObject *runningCard = findByName(root.data(), "runningCard"); QVERIFY(runningCard);
        QVERIFY(runningCard->property("visible").toBool());

        QObject *prompt = findByName(root.data(), "sessionPrompt"); QVERIFY(prompt);
        auto showPrompt = [&](const QVariantMap &options) {
            return QMetaObject::invokeMethod(prompt, "show", Q_ARG(QVariant, QVariant(options)));
        };
        // The running card with distractions and Add note open.
        QObject *addNote = findByName(root.data(), "runningAddNoteButton"); QVERIFY(addNote);
        QVERIFY(QMetaObject::invokeMethod(addNote, "clicked"));
        QTRY_VERIFY_WITH_TIMEOUT(runningCard->property("addingNote").toBool(), 2000);
        QObject *noteField = findByName(root.data(), "runningNoteField"); QVERIFY(noteField);
        noteField->setProperty("text", "Reading the dative chapter");
        QCOMPARE(findByName(root.data(), "runningDistractions")->property("text").toString(), QString("Distractions 3"));
        shotWindow(window, "running-card.png");
        QTest::keyClick(window, Qt::Key_Return);
        QTRY_VERIFY_WITH_TIMEOUT(!lastRequest(daemon, "session.note").isEmpty(), 3000);
        QCOMPARE(lastRequest(daemon, "session.note").value("params").toObject().value("text").toString(), QString("Reading the dative chapter"));
        QVERIFY(QMetaObject::invokeMethod(findByName(root.data(), "distractionPlus"), "clicked"));
        QTRY_VERIFY_WITH_TIMEOUT(!lastRequest(daemon, "session.bump").isEmpty(), 3000);
        QCOMPARE(lastRequest(daemon, "session.bump").value("params").toObject().value("delta").toInt(), 1);
        QObject *pause = findByName(root.data(), "runningStopButton"); QVERIFY(pause);
        QVERIFY(QMetaObject::invokeMethod(pause, "clicked"));
        QTRY_VERIFY_WITH_TIMEOUT(prompt->property("visible").toBool(), 2000);
        {
            bool found = false;
            for (QQuickItem *item : quickDescendants(prompt->property("contentItem").value<QQuickItem *>()))
                if (item->objectName() == "promptDistractions") found = true;
            QVERIFY(found);
        }
        shotWindow(window, "prompt-pause.png");
        root->setProperty("sessionPromptVisible", false);

        // The done panel: the project's metrics, all optional, Done and Skip.
        QVERIFY(showPrompt(QVariantMap{
            {"mode", "done"}, {"itemId", "dhikr"}, {"projectId", "quran"}, {"title", "Dhikr after Dhuhr"}, {"color", "#4c8bf5"}}));
        QTRY_VERIFY_WITH_TIMEOUT(prompt->property("visible").toBool(), 2000);
        QCOMPARE(prompt->property("metrics").toList().size(), 4);
        QVERIFY(prompt->property("canSave").toBool());
        QVERIFY(findByName(root.data(), "sessionSkipButton")->property("visible").toBool());
        shotWindow(window, "prompt-done.png");
        root->setProperty("sessionPromptVisible", false);

        QVERIFY(showPrompt(QVariantMap{
            {"mode", "log"}, {"itemId", "quran"}, {"projectId", "quran"}, {"title", "Read Quran"}, {"color", "#4c8bf5"}}));
        QTRY_VERIFY_WITH_TIMEOUT(prompt->property("visible").toBool(), 2000);
        // Quran asks Focus, Quality, Pages read and Memorised; minutes are needed to save.
        const QVariantList metrics = prompt->property("metrics").toList();
        QCOMPARE(metrics.size(), 4);
        QCOMPARE(metrics.at(2).toMap().value("metric_id").toString(), QString("pages"));
        QVERIFY(!prompt->property("canSave").toBool());
        shotWindow(window, "prompt-log.png");
        root->setProperty("sessionPromptVisible", false);

        QVERIFY(showPrompt(QVariantMap{
            {"mode", "edit"}, {"sessionId", "s-q1"}, {"projectId", "quran"}, {"title", "Read Quran"},
            {"color", "#4c8bf5"}, {"minutes", 25}, {"note", "Calm morning"},
            {"values", QVariantMap{{"focus", 4}, {"quality", 5}, {"pages", 6}}}}));
        QTRY_VERIFY_WITH_TIMEOUT(prompt->property("visible").toBool(), 2000);
        QVERIFY(prompt->property("canSave").toBool());
        shotWindow(window, "prompt-edit.png");
        root->setProperty("sessionPromptVisible", false);

        // A time log without a task can name one of the project's epics.
        QVERIFY(showPrompt(QVariantMap{
            {"mode", "log"}, {"projectId", "study"}, {"title", "Study"}, {"color", "#9b59b6"}}));
        QTRY_VERIFY_WITH_TIMEOUT(prompt->property("visible").toBool(), 2000);
        QCOMPARE(prompt->property("epicChoices").toList().size(), 2);
        QCOMPARE(prompt->property("epicId").toString(), QString());
        findByName(root.data(), "sessionMinutesField")->setProperty("text", "20");
        shotWindow(window, "prompt-log-epic.png");
        prompt->setProperty("epicId", "e-grammar");
        QVERIFY(QMetaObject::invokeMethod(prompt, "save", Q_ARG(QVariant, QVariant(false)), Q_ARG(QVariant, QVariant(false))));
        QTRY_VERIFY_WITH_TIMEOUT(!lastRequest(daemon, "session.log").isEmpty(), 3000);
        QCOMPARE(lastRequest(daemon, "session.log").value("params").toObject().value("epic_id").toString(), QString("e-grammar"));
        QVERIFY(!lastRequest(daemon, "session.log").value("params").toObject().contains("item_id"));
        QTRY_VERIFY_WITH_TIMEOUT(!prompt->property("visible").toBool(), 3000);
        root->setProperty("sessionPromptVisible", false);

        QVERIFY(showPrompt(QVariantMap{
            {"mode", "log"}, {"itemId", "walk"}, {"title", "Morning walk"}}));
        QTRY_VERIFY_WITH_TIMEOUT(prompt->property("visible").toBool(), 2000);
        // No project: the built-in Focus, Quality and Distractions.
        QCOMPARE(prompt->property("metrics").toList().size(), 3);
        QCOMPARE(prompt->property("metrics").toList().first().toMap().value("metric_id").toString(), QString("focus"));
        root->setProperty("sessionPromptVisible", false);
        // Statistics: all, one project, 90 days, scrolled to the breakdowns.
        root->setProperty("page", 2);
        QVERIFY(QMetaObject::invokeMethod(root.data(), "loadStatistics"));
        waitForBackendIdle(backend);
        shotWindow(window, "stats-all.png");
        QObject *stats = findByName(root.data(), "statsScroll"); QVERIFY(stats);
        QObject *flick = stats->property("contentItem").value<QObject *>(); QVERIFY(flick);
        trendsScreens(window, stats);
        waitForBackendIdle(backend);
        {
            // Trends can split by epic; the unassigned work is its own line.
            auto *trends = qobject_cast<QQuickItem *>(findByName(stats, "trendsChart")); QVERIFY(trends);
            QVERIFY(QMetaObject::invokeMethod(findItemByName(trends, "trendsSplit_epic"), "clicked"));
            waitForBackendIdle(backend);
            QCOMPARE(lastRequest(daemon, "stats.series").value("params").toObject().value("split").toString(), QString("epic"));
            QTRY_COMPARE_WITH_TIMEOUT(backend.trends().value("split").toString(), QString("epic"), 3000);
            flick->setProperty("contentY", flick->property("contentY").toReal()
                               + trends->mapToItem(qobject_cast<QQuickItem *>(flick), QPointF()).y() - 10);
            shotWindow(window, "trends-epic-split.png");
            QVERIFY(QMetaObject::invokeMethod(findItemByName(trends, "trendsSplit_"), "clicked"));
            waitForBackendIdle(backend);
            flick->setProperty("contentY", 0);
        }
        flick->setProperty("contentY", flick->property("contentHeight").toReal() - flick->property("height").toReal());
        shotWindow(window, "stats-all-bottom.png");
        flick->setProperty("contentY", 0);
        QTRY_VERIFY_WITH_TIMEOUT(!backend.trackingItems().isEmpty(), 3000);
        QVERIFY(QMetaObject::invokeMethod(stats, "setFilter", Q_ARG(QVariant, QVariant("tag")), Q_ARG(QVariant, QVariant("learning"))));
        waitForBackendIdle(backend);
        QCOMPARE(lastRequest(daemon, "stats.get").value("params").toObject().value("tag_id").toString(), QString("learning"));
        // The project choices stay available while a tag is selected.
        QCOMPARE(stats->property("projectChoices").toList().size(), 4);
        QVERIFY(QMetaObject::invokeMethod(stats, "setFilter", Q_ARG(QVariant, QVariant("project")), Q_ARG(QVariant, QVariant("study"))));
        waitForBackendIdle(backend);
        QCOMPARE(stats->property("taskChoices").toList().size(), 2);
        shotWindow(window, "stats-filters.png");
        QVERIFY(QMetaObject::invokeMethod(stats, "setFilter", Q_ARG(QVariant, QVariant("item")), Q_ARG(QVariant, QVariant("deep"))));
        waitForBackendIdle(backend);
        QCOMPARE(lastRequest(daemon, "stats.get").value("params").toObject().value("item_id").toString(), QString("deep"));
        QVERIFY(QMetaObject::invokeMethod(stats, "setFilter", Q_ARG(QVariant, QVariant("")), Q_ARG(QVariant, QVariant(""))));
        waitForBackendIdle(backend);
        // One chart in Table mode.
        QObject *dayChart = findByName(root.data(), "dayChart"); QVERIFY(dayChart);
        QVERIFY(QMetaObject::invokeMethod(findItemByName(dayChart, "chartTableButton"), "clicked"));
        QTRY_VERIFY_WITH_TIMEOUT(dayChart->property("tableMode").toBool(), 2000);
        auto *dayItem = qobject_cast<QQuickItem *>(dayChart);
        auto *viewport = qobject_cast<QQuickItem *>(flick);
        QVERIFY(dayItem && viewport);
        flick->setProperty("contentY", dayItem->mapToItem(viewport, QPointF()).y() + flick->property("contentY").toReal());
        shotWindow(window, "stats-chart-table.png");
        flick->setProperty("contentY", 0);
        QVERIFY(QMetaObject::invokeMethod(findItemByName(dayChart, "chartChartButton"), "clicked"));
        QVERIFY(!dayChart->property("tableMode").toBool());
        QVERIFY(QMetaObject::invokeMethod(stats, "setFilter", Q_ARG(QVariant, QVariant("project")), Q_ARG(QVariant, QVariant("quran"))));
        waitForBackendIdle(backend);
        QCOMPARE(lastRequest(daemon, "stats.get").value("params").toObject().value("project_id").toString(), QString("quran"));
        shotWindow(window, "stats-project.png");
        QVERIFY(QMetaObject::invokeMethod(stats, "setFilter", Q_ARG(QVariant, QVariant("")), Q_ARG(QVariant, QVariant(""))));
        QVERIFY(QMetaObject::invokeMethod(stats, "setRange", Q_ARG(QVariant, QVariant(90))));
        waitForBackendIdle(backend);
        QCOMPARE(lastRequest(daemon, "stats.get").value("params").toObject().value("days").toInt(), 90);
        shotWindow(window, "stats-90.png");

        // Epics row: narrowed by the project, with "No epic" for the rest.
        QVERIFY(QMetaObject::invokeMethod(stats, "setFilter", Q_ARG(QVariant, QVariant("project")), Q_ARG(QVariant, QVariant("study"))));
        waitForBackendIdle(backend);
        QVERIFY(findByName(root.data(), "statsEpicList"));
        QCOMPARE(stats->property("filterBar").value<QObject *>()->property("epicChoices").toList().size(), 3);
        QVERIFY(QMetaObject::invokeMethod(stats, "setFilter", Q_ARG(QVariant, QVariant("epic")), Q_ARG(QVariant, QVariant("e-grammar"))));
        waitForBackendIdle(backend);
        QCOMPARE(lastRequest(daemon, "stats.get").value("params").toObject().value("epic_id").toString(), QString("e-grammar"));
        QCOMPARE(stats->property("taskChoices").toList().size(), 1);
        shotWindow(window, "stats-epics-filter.png");
        QVERIFY(QMetaObject::invokeMethod(stats, "setFilter", Q_ARG(QVariant, QVariant("epic")), Q_ARG(QVariant, QVariant("none"))));
        waitForBackendIdle(backend);
        QCOMPARE(lastRequest(daemon, "stats.get").value("params").toObject().value("epic_id").toString(), QString("none"));
        QVERIFY(QMetaObject::invokeMethod(stats, "setFilter", Q_ARG(QVariant, QVariant("")), Q_ARG(QVariant, QVariant(""))));
        waitForBackendIdle(backend);
        QVERIFY(!lastRequest(daemon, "stats.get").value("params").toObject().contains("epic_id"));
        flick->setProperty("contentY", flick->property("contentHeight").toReal() - flick->property("height").toReal());
        shotWindow(window, "stats-epic-breakdown.png");
        flick->setProperty("contentY", 0);

        // The shared filter bar with two metric chips, on each tab.
        QVERIFY(QMetaObject::invokeMethod(stats, "setRange", Q_ARG(QVariant, QVariant(28))));
        QObject *bar = stats->property("filterBar").value<QObject *>(); QVERIFY(bar);
        QVERIFY(QMetaObject::invokeMethod(bar, "setMetricRange", Q_ARG(QVariant, QVariant("focus")), Q_ARG(QVariant, QVariant(4)), Q_ARG(QVariant, QVariant(""))));
        QVERIFY(QMetaObject::invokeMethod(bar, "setMetricRange", Q_ARG(QVariant, QVariant("distractions")), Q_ARG(QVariant, QVariant("")), Q_ARG(QVariant, QVariant(2))));
        waitForBackendIdle(backend);
        QCOMPARE(lastRequest(daemon, "stats.get").value("params").toObject().value("values").toObject().size(), 2);
        shotWindow(window, "stats-charts-metrics.png");
        QVERIFY(QMetaObject::invokeMethod(bar, "openEditor", Q_ARG(QVariant, QVariant("focus"))));
        shotWindow(window, "stats-metric-editor.png");
        bar->setProperty("editing", "");
        QVERIFY(QMetaObject::invokeMethod(stats, "setTab", Q_ARG(QVariant, QVariant("table"))));
        waitForBackendIdle(backend);
        QCOMPARE(lastRequest(daemon, "stats.table").value("params").toObject().value("values").toObject().size(), 2);
        shotWindow(window, "stats-table-week.png");
        QObject *table = findByName(root.data(), "generalTable"); QVERIFY(table);
        QVERIFY(QMetaObject::invokeMethod(table, "setGroup", Q_ARG(QVariant, QVariant("project"))));
        waitForBackendIdle(backend);
        QVERIFY(QMetaObject::invokeMethod(table, "toggleColumn", Q_ARG(QVariant, QVariant("quality"))));
        QVERIFY(QMetaObject::invokeMethod(table, "sortBy", Q_ARG(QVariant, QVariant("minutes"))));
        shotWindow(window, "stats-table-project.png");
        QVERIFY(QMetaObject::invokeMethod(table, "toggleColumn", Q_ARG(QVariant, QVariant("sessions"))));
        QVERIFY(QMetaObject::invokeMethod(table, "setGroup", Q_ARG(QVariant, QVariant("tag"))));
        waitForBackendIdle(backend);
        shotWindow(window, "stats-table-tag-no-sessions.png");
        QVERIFY(QMetaObject::invokeMethod(table, "setGroup", Q_ARG(QVariant, QVariant("epic"))));
        waitForBackendIdle(backend);
        QCOMPARE(lastRequest(daemon, "stats.table").value("params").toObject().value("group").toString(), QString("epic"));
        shotWindow(window, "stats-table-epic.png");
        QVERIFY(QMetaObject::invokeMethod(table, "toggleColumn", Q_ARG(QVariant, QVariant("sessions"))));
        QVERIFY(QMetaObject::invokeMethod(table, "toggleColumn", Q_ARG(QVariant, QVariant("quality"))));
        QVERIFY(QMetaObject::invokeMethod(table, "setGroup", Q_ARG(QVariant, QVariant("week"))));
        QVERIFY(QMetaObject::invokeMethod(stats, "setTab", Q_ARG(QVariant, QVariant("notes"))));
        waitForBackendIdle(backend);
        QCOMPARE(lastRequest(daemon, "sessions.list").value("params").toObject().value("values").toObject().size(), 2);
        shotWindow(window, "stats-notes.png");
        QVERIFY(hasVisualText(window, "· Arabic grammar course"));
        QVERIFY(QMetaObject::invokeMethod(bar, "clearMetrics"));
        waitForBackendIdle(backend);
        flick->setProperty("contentY", 300);
        shotWindow(window, "stats-notes-unfiltered.png");
        flick->setProperty("contentY", 0);
        QVERIFY(QMetaObject::invokeMethod(stats, "setTab", Q_ARG(QVariant, QVariant("charts"))));
        waitForBackendIdle(backend);

        // A table row for an epic opens its page; the page has totals, minutes
        // per day, its tasks and its notes, and goes back to Statistics.
        QVERIFY(QMetaObject::invokeMethod(stats, "setTab", Q_ARG(QVariant, QVariant("table"))));
        QVERIFY(QMetaObject::invokeMethod(table, "setGroup", Q_ARG(QVariant, QVariant("epic"))));
        waitForBackendIdle(backend);
        QObject *openRow = nullptr;
        for (QObject *object : visualNamed(window, "epicRowOpen"))
            if (object->property("enabled").toBool()) { openRow = object; break; }
        QVERIFY(openRow);
        auto *openItem = qobject_cast<QQuickItem *>(openRow); QVERIFY(openItem);
        QTest::mouseClick(window, Qt::LeftButton, {}, openItem->mapToScene(QPointF(openItem->width() / 2, openItem->height() / 2)).toPoint());
        QCOMPARE(root->property("page").toInt(), 4);
        QCOMPARE(root->property("epicBackPage").toInt(), 2);
        QCOMPARE(root->property("epicId").toString(), QString("e-juz"));
        QTRY_VERIFY_WITH_TIMEOUT(!backend.epicSessions().isEmpty() && !backend.epicSeries().isEmpty(), 3000);
        QObject *epicPage = findByName(root.data(), "epicPage"); QVERIFY(epicPage);
        QCOMPARE(findByName(epicPage, "epicTitle")->property("text").toString(), QString("Memorise Juz 30"));
        QCOMPARE(findByName(epicPage, "epicSubtitle")->property("text").toString(), QString("Quran  ·  Active"));
        shotWindow(window, "epic-page.png");
        QObject *epicFlick = epicPage->property("contentItem").value<QObject *>(); QVERIFY(epicFlick);
        epicFlick->setProperty("contentY", epicFlick->property("contentHeight").toReal() - epicFlick->property("height").toReal());
        shotWindow(window, "epic-page-notes.png");
        epicFlick->setProperty("contentY", 0);
        QVERIFY(QMetaObject::invokeMethod(findByName(epicPage, "epicLogButton"), "clicked"));
        QTRY_VERIFY_WITH_TIMEOUT(prompt->property("visible").toBool(), 2000);
        QCOMPARE(prompt->property("epicId").toString(), QString("e-juz"));
        root->setProperty("sessionPromptVisible", false);
        QVERIFY(QMetaObject::invokeMethod(findByName(epicPage, "epicFinishButton"), "clicked"));
        QTRY_VERIFY_WITH_TIMEOUT(!lastRequest(daemon, "epic.edit").isEmpty(), 3000);
        QVERIFY(QMetaObject::invokeMethod(findByName(epicPage, "epicBackButton"), "clicked"));
        QCOMPARE(root->property("page").toInt(), 2);
        QVERIFY(QMetaObject::invokeMethod(table, "setGroup", Q_ARG(QVariant, QVariant("week"))));
        QVERIFY(QMetaObject::invokeMethod(stats, "setTab", Q_ARG(QVariant, QVariant("charts"))));

        // A timer that ran past Sleep: Worked is capped and the panel says why.
        state->status["running"] = TrackingFixture::staleRunningSession();
        root->setProperty("page", 0);
        backend.reload();
        waitForBackendIdle(backend);
        QTRY_VERIFY_WITH_TIMEOUT(backend.running().value("stale").toBool(), 3000);
        QCOMPARE(findByName(runningCard, "runningElapsed")->property("text").toString(), QString("120:00"));
        shotWindow(window, "running-card-stale.png");
        QVERIFY(QMetaObject::invokeMethod(root.data(), "pauseRunning"));
        QTRY_VERIFY_WITH_TIMEOUT(prompt->property("visible").toBool(), 2000);
        QCOMPARE(findByName(root.data(), "sessionMinutesField")->property("text").toString(), QString("120"));
        shotWindow(window, "prompt-pause-stale.png");
        root->setProperty("sessionPromptVisible", false);

        QVERIFY2(backend.error().isEmpty(), qPrintable(backend.error()));
        window->hide();
    }

    static QJsonArray resourceRowsFor(const QString &item) {
        QJsonArray rows = rpcFixture("resources_list").value("result").toArray();
        for (int i = 0; i < rows.size(); ++i) {
            QJsonObject row = rows.at(i).toObject();
            row["item_id"] = item;
            row["id"] = QString("r%1").arg(i + 1);
            // The reminder is long overdue and open; the link keeps its title.
            if (row.value("kind") == "reminder") row["remind_at"] = "2020-01-02T08:00:00Z";
            rows[i] = row;
        }
        return rows;
    }
    static void setRowResources(QJsonObject &day, const QString &id, int notes, int links, int reminders) {
        QJsonArray blocks = day.value("blocks").toArray();
        for (int b = 0; b < blocks.size(); ++b) {
            QJsonObject block = blocks.at(b).toObject();
            QJsonArray items = block.value("items").toArray();
            for (int i = 0; i < items.size(); ++i) {
                QJsonObject item = items.at(i).toObject();
                if (item.value("id").toString() == id)
                    item["resources"] = QJsonObject{{"notes", notes}, {"links", links}, {"reminders", reminders}};
                items[i] = item;
            }
            block["items"] = items;
            blocks[b] = block;
        }
        day["blocks"] = blocks;
    }
    void resourceRequestsFollowCanonicalFixtures() {
        for (const char *name : {"resource_add_link", "resource_add_reminder", "resource_edit_done"})
            QVERIFY2(Dto::decode<Dto::MutationResult>(fixture(name)), name);
        const QJsonArray listed = rpcFixture("resources_list").value("result").toArray();
        QCOMPARE(listed.size(), 3);
        for (const char *key : {"id", "item_id", "epic_id", "kind", "title", "body", "url", "remind_at", "done", "position", "version"})
            QVERIFY2(listed.first().toObject().contains(key), key);
        QTemporaryDir dir; FakeDaemon daemon(dir.filePath("salah.sock")); if (!daemon.ok()) QSKIP("AF_UNIX unavailable in sandbox");
        auto state = trackingState();
        state->resources = resourceRowsFor("dhikr");
        daemon.setHandler(trackingHandler(state));
        Backend backend(nullptr, QString(), 3000, daemon_path(dir));
        backend.reload();
        waitForBackendIdle(backend);

        backend.loadResources("item", "dhikr");
        QTRY_COMPARE_WITH_TIMEOUT(backend.resources().size(), 3, 3000);
        QJsonObject params = lastRequest(daemon, "resources.list").value("params").toObject();
        QCOMPARE(params.value("item_id").toString(), QString("dhikr"));
        QVERIFY(!params.contains("epic_id"));

        backend.addResource({{"kind", "link"}, {"url", "https://example.org/books?q=first"}, {"title", "Reading"}});
        QTRY_VERIFY_WITH_TIMEOUT(!lastRequest(daemon, "resource.add").isEmpty(), 3000);
        params = lastRequest(daemon, "resource.add").value("params").toObject();
        QCOMPARE(params.value("item_id").toString(), QString("dhikr"));
        QCOMPARE(params.value("kind").toString(), QString("link"));
        QCOMPARE(params.value("url").toString(), QString("https://example.org/books?q=first"));
        QCOMPARE(params.value("title").toString(), QString("Reading"));
        QVERIFY(params.contains("op_id") && !params.contains("body") && !params.contains("remind_at") && !params.contains("epic_id"));

        backend.addResource({{"kind", "reminder"}, {"title", "Check opening times"}, {"remind_at", "2031-05-14T04:30:00Z"}});
        QTRY_COMPARE_WITH_TIMEOUT(requestCount(daemon, "resource.add"), 2, 3000);
        params = lastRequest(daemon, "resource.add").value("params").toObject();
        QCOMPARE(params.value("kind").toString(), QString("reminder"));
        QCOMPARE(params.value("remind_at").toString(), QString("2031-05-14T04:30:00Z"));

        backend.addResource({{"kind", "note"}, {"body", "First line\nSecond line"}, {"title", "  "}});
        QTRY_COMPARE_WITH_TIMEOUT(requestCount(daemon, "resource.add"), 3, 3000);
        params = lastRequest(daemon, "resource.add").value("params").toObject();
        QCOMPARE(params.value("body").toString(), QString("First line\nSecond line"));
        QVERIFY(!params.contains("title") && !params.contains("url"));

        backend.editResource("r2", {{"done", true}});
        QTRY_VERIFY_WITH_TIMEOUT(!lastRequest(daemon, "resource.edit").isEmpty(), 3000);
        params = lastRequest(daemon, "resource.edit").value("params").toObject();
        QCOMPARE(params.value("id").toString(), QString("r2"));
        QVERIFY(params.value("done").toBool());
        QCOMPARE(params.value("expected_version").toInt(), 1);
        QVERIFY(params.contains("op_id") && !params.contains("title") && !params.contains("remind_at"));

        backend.editResource("r1", {{"title", ""}, {"url", "https://example.org/other"}});
        QTRY_COMPARE_WITH_TIMEOUT(requestCount(daemon, "resource.edit"), 2, 3000);
        params = lastRequest(daemon, "resource.edit").value("params").toObject();
        QVERIFY(params.value("title").isNull() && params.contains("title"));
        QCOMPARE(params.value("url").toString(), QString("https://example.org/other"));

        backend.removeResource("r3");
        QTRY_VERIFY_WITH_TIMEOUT(!lastRequest(daemon, "resource.remove").isEmpty(), 3000);
        params = lastRequest(daemon, "resource.remove").value("params").toObject();
        QCOMPARE(params.value("id").toString(), QString("r3"));
        QCOMPARE(params.value("expected_version").toInt(), 1);
        QTRY_VERIFY_WITH_TIMEOUT(backend.resources().size() >= 3, 3000);

        // Epic targets use epic_id and never item_id.
        backend.loadResources("epic", "e-grammar");
        QTRY_VERIFY_WITH_TIMEOUT(lastRequest(daemon, "resources.list").value("params").toObject().contains("epic_id"), 3000);
        params = lastRequest(daemon, "resources.list").value("params").toObject();
        QCOMPARE(params.value("epic_id").toString(), QString("e-grammar"));
        QVERIFY(!params.contains("item_id"));
        QTRY_COMPARE_WITH_TIMEOUT(backend.resources().size(), 0, 3000);
        backend.addResource({{"kind", "note"}, {"body", "Epic note"}});
        QTRY_COMPARE_WITH_TIMEOUT(requestCount(daemon, "resource.add"), 4, 3000);
        params = lastRequest(daemon, "resource.add").value("params").toObject();
        QCOMPARE(params.value("epic_id").toString(), QString("e-grammar"));
        QVERIFY(!params.contains("item_id"));

        // A `changed` notification for resources refreshes the open list.
        const int lists = requestCount(daemon, "resources.list");
        daemon.notifyChanged(500, {"resources"});
        QTRY_VERIFY_WITH_TIMEOUT(requestCount(daemon, "resources.list") > lists, 3000);
        backend.closeResources();
        QVERIFY(backend.resources().isEmpty());
        QVERIFY2(backend.error().isEmpty(), qPrintable(backend.error()));
    }
    void resourceWritesUseStdioRpcOffline() {
        QTemporaryDir dir; Backend b(nullptr, fake(dir)); QSignalSpy spy(&b, &Backend::requestFinished);
        b.reload(); QTRY_COMPARE(spy.size(), 4);
        b.loadResources("item", "<id:2>");
        b.addResource({{"kind", "link"}, {"url", "https://example.org"}});
        b.editResource("r1", {{"done", true}});
        b.removeResource("r1");
        QTRY_COMPARE_WITH_TIMEOUT(offlineRequests(dir).size(), 3, 3000);
        const auto requests = offlineRequests(dir);
        QCOMPARE(requests[0].value("method").toString(), QString("resource.add"));
        QCOMPARE(requests[0].value("params").toObject().value("item_id").toString(), QString("<id:2>"));
        QCOMPARE(requests[1].value("method").toString(), QString("resource.edit"));
        QVERIFY(requests[1].value("params").toObject().value("done").toBool());
        QCOMPARE(requests[2].value("method").toString(), QString("resource.remove"));
    }
    void resourceDrawerScreens() {
        QTemporaryDir dir; FakeDaemon daemon(dir.filePath("salah.sock")); if (!daemon.ok()) QSKIP("AF_UNIX unavailable in sandbox");
        auto state = trackingState();
        setRowResources(state->day, "dhikr", 1, 1, 1);
        state->resources = resourceRowsFor("dhikr");
        state->backlog = backlogRows();
        daemon.setHandler(trackingHandler(state));
        Backend backend(nullptr, QString(), 3000, daemon_path(dir));
        Theme theme(dir.path());
        QQmlEngine engine; engine.rootContext()->setContextProperty("backend", &backend);
        engine.rootContext()->setContextProperty("theme", &theme);
        QQmlComponent component(&engine, QUrl::fromLocalFile(QStringLiteral(TEST_SOURCE_DIR "/../src/qml/Main.qml")));
        QScopedPointer<QObject> root(component.create()); QVERIFY2(root, qPrintable(component.errorString()));
        auto *window = qobject_cast<QQuickWindow *>(root.data()); QVERIFY(window);
        window->setWidth(1440); window->setHeight(900); window->show();
        backend.reload();
        waitForBackendIdle(backend);

        // The Today row shows its count and opens the drawer.
        const int row = timelineItem(backend.dayTimeline(), "dhikr");
        QVERIFY(row >= 0);
        QCOMPARE(backend.dayTimeline()->data(backend.dayTimeline()->index(row, 0), DayTimelineModel::ResourceCountRole).toInt(), 3);
        QObject *chip = nullptr;
        for (QObject *candidate : visualNamed(window, "resourcesButton"))
            if (candidate->property("count").toInt() == 3) chip = candidate;
        QVERIFY(chip);
        QVERIFY(QMetaObject::invokeMethod(chip, "clicked"));
        QObject *drawer = findByName(root.data(), "resourceDrawer"); QVERIFY(drawer);
        QTRY_VERIFY_WITH_TIMEOUT(drawer->property("opened").toBool(), 2000);
        QTRY_COMPARE_WITH_TIMEOUT(backend.resources().size(), 3, 3000);
        QCOMPARE(lastRequest(daemon, "resources.list").value("params").toObject().value("item_id").toString(), QString("dhikr"));
        QTRY_VERIFY_WITH_TIMEOUT(!visualNamed(window, "resourceOpen_r1").isEmpty(), 2000);
        shotWindow(window, "resource-drawer.png");
        QVERIFY(!visualNamed(window, "resourceEdit_r3").isEmpty());

        // Add a note: a blank note means nothing (the server rejects it), so Save waits for text.
        QVERIFY(QMetaObject::invokeMethod(visualNamed(window, "resourceAdd").value(0), "clicked"));
        QObject *form = findByName(root.data(), "resourceForm"); QVERIFY(form);
        QTRY_VERIFY_WITH_TIMEOUT(form->property("visible").toBool(), 2000);
        QVERIFY(!visualNamed(window, "resourceSave").value(0)->property("enabled").toBool());
        visualNamed(window, "resourceBody").value(0)->setProperty("text", "Read slowly");
        QTRY_VERIFY(visualNamed(window, "resourceSave").value(0)->property("enabled").toBool());
        shotWindow(window, "resource-add-form.png");
        QVERIFY(QMetaObject::invokeMethod(visualNamed(window, "resourceKind_link").value(0), "clicked"));
        QObject *save = visualNamed(window, "resourceSave").value(0);
        QVERIFY(!save->property("enabled").toBool());  // a link needs a valid URL
        visualNamed(window, "resourceUrl").value(0)->setProperty("text", "https://example.org/read");
        QTRY_VERIFY(save->property("enabled").toBool());
        shotWindow(window, "resource-add-link.png");
        QVERIFY(QMetaObject::invokeMethod(visualNamed(window, "resourceKind_reminder").value(0), "clicked"));
        QVERIFY(save->property("enabled").toBool());  // the default is tomorrow 09:00
        shotWindow(window, "resource-add-reminder.png");
        visualNamed(window, "resourceDate").value(0)->setProperty("text", "2031-13-45");
        QTRY_VERIFY(!save->property("enabled").toBool());
        QVERIFY(QMetaObject::invokeMethod(visualNamed(window, "resourceTomorrow").value(0), "clicked"));
        QVERIFY(save->property("enabled").toBool());
        visualNamed(window, "resourceTitle").value(0)->setProperty("text", "Ring the shop");
        QVERIFY(QMetaObject::invokeMethod(save, "clicked"));
        QTRY_VERIFY_WITH_TIMEOUT(!lastRequest(daemon, "resource.add").isEmpty(), 3000);
        QJsonObject params = lastRequest(daemon, "resource.add").value("params").toObject();
        QCOMPARE(params.value("kind").toString(), QString("reminder"));
        QCOMPARE(params.value("title").toString(), QString("Ring the shop"));
        QVERIFY(QDateTime::fromString(params.value("remind_at").toString(), Qt::ISODate).isValid());
        QVERIFY(params.value("remind_at").toString().endsWith("Z"));
        QTRY_VERIFY_WITH_TIMEOUT(!form->property("visible").toBool(), 3000);

        // Tick the overdue reminder off.
        QQuickItem *done = qobject_cast<QQuickItem *>(visualNamed(window, "resourceDone_r2").value(0)); QVERIFY(done);
        QTest::mouseClick(window, Qt::LeftButton, {}, done->mapToScene({done->width() / 2, done->height() / 2}).toPoint());
        QTRY_VERIFY_WITH_TIMEOUT(!lastRequest(daemon, "resource.edit").isEmpty(), 3000);
        QVERIFY(lastRequest(daemon, "resource.edit").value("params").toObject().value("done").toBool());
        // Edit the link.
        QVERIFY(QMetaObject::invokeMethod(visualNamed(window, "resourceEdit_r1").value(0), "clicked"));
        QTRY_VERIFY_WITH_TIMEOUT(form->property("visible").toBool(), 2000);
        QCOMPARE(visualNamed(window, "resourceUrl").value(0)->property("text").toString(), QString("https://example.org/books?q=first"));
        shotWindow(window, "resource-edit-link.png");
        QVERIFY(QMetaObject::invokeMethod(visualNamed(window, "resourceCancel").value(0), "clicked"));
        QVERIFY(QMetaObject::invokeMethod(visualNamed(window, "resourceRemove_r3").value(0), "clicked"));
        QTRY_VERIFY_WITH_TIMEOUT(!lastRequest(daemon, "resource.remove").isEmpty(), 3000);
        QCOMPARE(lastRequest(daemon, "resource.remove").value("params").toObject().value("id").toString(), QString("r3"));
        QVERIFY(QMetaObject::invokeMethod(visualNamed(window, "resourceClose").value(0), "clicked"));
        QTRY_VERIFY_WITH_TIMEOUT(!drawer->property("opened").toBool(), 2000);

        // The Backlog page opens the same drawer for an item.
        root->setProperty("page", 5);
        QTRY_COMPARE_WITH_TIMEOUT(backend.backlogItems().size(), 5, 3000);
        QObject *backlogChip = visualNamed(window, "backlogResources_b1").value(0); QVERIFY(backlogChip);
        QVERIFY(QMetaObject::invokeMethod(backlogChip, "clicked"));
        QTRY_VERIFY_WITH_TIMEOUT(drawer->property("opened").toBool(), 2000);
        QTRY_VERIFY_WITH_TIMEOUT(lastRequest(daemon, "resources.list").value("params").toObject().value("item_id").toString() == "b1", 3000);
        shotWindow(window, "resource-drawer-backlog.png");
        QVERIFY(QMetaObject::invokeMethod(visualNamed(window, "resourceClose").value(0), "clicked"));
        QVERIFY2(backend.error().isEmpty(), qPrintable(backend.error()));
        window->hide();
    }

    // goals_list.json with its placeholder ids mapped onto the tracking
    // fixture's rows: every goal in horizon h1 ("Goals"); g1 all work, g2
    // Quran, g3 the Juz epic, g4 the dhikr task, g5 a Focus goal and g6 a
    // Distractions limit.
    static QJsonArray goalRows() {
        QByteArray text = QJsonDocument(rpcFixture("goals_list").value("result").toArray()).toJson(QJsonDocument::Compact);
        const QList<QPair<QByteArray, QByteArray>> ids{
            {"<id:1>", "h1"}, {"<id:2>", "g1"}, {"<id:3>", "g2"}, {"<id:4>", "quran"}, {"<id:5>", "e-juz"},
            {"<id:6>", "g3"}, {"<id:7>", "g4"}, {"<id:8>", "dhikr"}, {"<id:9>", "g5"}, {"<id:10>", "g6"}};
        for (const auto &id : ids) text.replace(id.first, id.second);
        return QJsonDocument::fromJson(text).array();
    }
    static std::shared_ptr<TrackingState> goalsState() {
        auto state = trackingState();
        state->goals = goalRows();
        state->goalHistory = rpcFixture("goals_history").value("result").toArray();
        return state;
    }
    void insightsScreensAndSessionEditor() {
        QTemporaryDir dir;
        ReportsPreviewBackend backend(fake(dir), daemon_path(dir), backlogRows(), backlogRows());
        const QJsonObject report = fixture("insights");
        backend.report = report.toVariantMap();
        backend.goalRows = goalRows().toVariantList();
        const auto edited = fixture("goal_edit_tiers").value("changed").toObject().value("goals").toArray().first().toObject();
        backend.goalRows = {backend.goalRows.at(1), edited.toVariantMap()};
        backend.historyId = edited.value("id").toString();
        backend.history = rpcFixture("goals_history").value("result").toArray().toVariantList();
        Theme theme(dir.path());
        QQmlEngine engine;
        engine.rootContext()->setContextProperty("backend", &backend);
        engine.rootContext()->setContextProperty("theme", &theme);
        QQmlComponent component(&engine, QUrl("qrc:/qml/Main.qml"));
        QScopedPointer<QObject> root(component.create());
        QVERIFY2(root, qPrintable(component.errorString()));
        auto *window = qobject_cast<QQuickWindow *>(root.data());
        QVERIFY(window);
        window->resize(1280, 880);
        window->show();
        auto *link = qobject_cast<QQuickItem *>(findByName(window, "insightsSidebarItem"));
        QVERIFY(link);
        QTest::mouseClick(window, Qt::LeftButton, {}, link->mapToScene(QPointF(link->width()/2, link->height()/2)).toPoint());
        QCOMPARE(root->property("page").toInt(), 7);
        auto click = [&](const QString &name) {
            QObject *item = firstShown(window, name);
            return item && QMetaObject::invokeMethod(item, "clicked");
        };
        auto *page = firstShown(window, "insightsPage");
        QVERIFY(page);
        auto *bar = page->property("filterBar").value<QQuickItem *>();
        QVERIFY(bar);
        QVERIFY(QMetaObject::invokeMethod(bar, "setCustom", Q_ARG(QVariant, QVariant("2031-05-11")),
                                         Q_ARG(QVariant, QVariant("2031-05-14"))));
        QVERIFY(firstShown(window, "insightGroupRow_sleep"));
        QVERIFY(hasVisualText(window, "3.4"));
        QVERIFY(hasVisualText(window, "2.4"));
        QVERIFY(hasVisualText(window, "1 of 2 weeks with values"));
        QVERIFY(hasVisualText(window, "Distractions/h"));
        QVERIFY(hasVisualText(window, "Avg focus"));
        QVERIFY(hasVisualText(window, "Sessions"));
        shotWindow(window, "insights-blocks.png");
        QVERIFY(click("insightsFilters"));
        QVERIFY(firstShown(window, "statsTaskSearch"));
        QVERIFY(firstShown(window, "metricAddChip"));
        window->resize(960, 1280);
        shotWindow(window, "insights-filters.png");
        auto *endDate = qobject_cast<QQuickItem *>(firstShown(window, "filterEndDate"));
        QVERIFY(endDate);
        QVERIFY(endDate->mapToItem(bar, QPointF(endDate->width(), 0)).x() <= bar->width());
        QVERIFY(bar->width() <= page->property("availableWidth").toReal());
        window->resize(1280, 880);
        QVERIFY(click("insightsFilters"));
        QVERIFY(click("insightGroup_hour"));
        QVERIFY(hasVisualText(window, "Timed sessions, grouped by local start time"));
        window->resize(1280, 1180);
        shotWindow(window, "insights-hours.png");
        window->resize(1280, 880);
        {
            auto *flick = page->property("contentItem").value<QQuickItem *>();
            QVERIFY(flick);
            flick->setProperty("contentY", flick->property("contentHeight").toReal());
            shotWindow(window, "insights-scrolled.png");
            flick->setProperty("contentY", 0);
        }
        QVERIFY(click("insightGroup_weekday"));
        QVERIFY(hasVisualText(window, "Monday"));
        shotWindow(window, "insights-weekdays.png");
        auto *weekly = firstShown(window, "insightsWeekly");
        QVERIFY(weekly);
        QCOMPARE(weekly->property("points").toList().size(), report.value("distractions_by_week").toArray().size());
        QVERIFY(QMetaObject::invokeMethod(findItemByName(weekly, "chartTableButton"), "clicked"));
        QVERIFY(hasVisualText(window, "WEEK OF"));
        const auto weeklyRows = weekly->property("tableRows").toList();
        QCOMPARE(weeklyRows.size(), 2);
        QCOMPARE(weeklyRows.first().toList().last().toString(), QString("3"));
        QCOMPARE(weeklyRows.last().toList().last().toString(), QString("—"));
        shotWindow(window, "insights-weekly-table.png");
        QVERIFY(click("insightsTab_plan"));
        QVERIFY(hasVisualText(window, "Unplanned"));
        const auto plans = report.value("on_plan").toArray();
        for (const auto &entry : plans) {
            const auto row = entry.toObject();
            auto *rate = firstShown(window, "onPlanRate_" + row.value("item_id").toString());
            QVERIFY(rate);
            if (!row.value("planned_block").isNull()) {
                const double percent = row.value("on_plan_minutes").toDouble() * 100 / row.value("scored_minutes").toDouble();
                QCOMPARE(rate->property("text").toString(), QString::number(qRound(percent * 10) / 10.) + "%");
            }
        }
        QCOMPARE(firstShown(window, "matrix_fajr_dhuhr")->property("minutes").toInt(), 15);
        QCOMPARE(firstShown(window, "matrix_unplanned_dhuhr")->property("minutes").toInt(), 10);
        window->resize(960, 640);
        shotWindow(window, "insights-plan.png");
        window->resize(1280, 880);
        QVERIFY(click("insightsTab_sessions"));
        QVERIFY(hasVisualText(window, "Chapter 1"));
        for (const QString key : {"best", "hardest"}) {
            const auto ranking = report.value(key).toArray();
            QVERIFY(!ranking.isEmpty());
            const auto session = ranking.first().toObject();
            auto *row = firstShown(window, "insightSession_" + key + "_" + session.value("id").toString());
            QVERIFY(row);
            QVERIFY(QMetaObject::invokeMethod(row, "open", Q_ARG(QVariant, session.toVariantMap())));
            auto *prompt = findByName(window, "sessionPrompt");
            QVERIFY(prompt && window->property("sessionPromptVisible").toBool());
            QCOMPARE(prompt->property("sessionId").toString(), session.value("id").toString());
            QCOMPARE(prompt->property("editVersion").toInt(), session.value("version").toInt());
            QCOMPARE(prompt->property("notes").toList(), session.value("notes").toArray().toVariantList());
            if (key == "best") shotWindow(window, "insights-session-editor.png");
            window->setProperty("sessionPromptVisible", false);
        }
        shotWindow(window, "insights-sessions.png");
        backend.report["best"] = QVariantList{};
        backend.report["hardest"] = QVariantList{};
        emit backend.previewChanged();
        QVERIFY(hasVisualText(window, "Best sessions  ·  0 sessions"));
        QVERIFY(QMetaObject::invokeMethod(window, "showPage", Q_ARG(QVariant, QVariant("horizons"))));
        QTRY_VERIFY(firstShown(window, "horizonEdit_h1"));
        QVERIFY(QMetaObject::invokeMethod(firstShown(window, "horizonEdit_h1"), "clicked"));
        QTRY_VERIFY(hasVisualText(window, "Counts: Study"));
        QTRY_VERIFY(hasVisualText(window, "Met in 1 of 2 periods"));
        shotWindow(window, "goals-stored-scope-history.png");
    }

    void editableNotesAndMetricFilters() {
        QTemporaryDir dir;
        fake(dir);
        const QString cli = dir.filePath("notes-cli");
        auto save = [&](const QString &name, const QJsonObject &data) {
            write(dir.filePath(name + ".json"), QJsonDocument(data).toJson());
        };
        save("insights", fixture("insights_measures"));
        save("first", fixture("notes_list"));
        save("next", fixture("notes_list_next"));
        auto add = fixture("session_note_at");
        auto edited = fixture("session_note_edit");
        auto removed = fixture("session_note_remove");
        save("add", add);
        save("edit", edited);
        save("remove", removed);
        auto session = add.value("changed").toObject().value("sessions").toArray().first().toObject();
        session["id"] = "<id:4>";
        session["item_id"] = "<id:3>";
        session["version"] = 4;
        session["item"] = QJsonObject{{"title", "Read"}};
        save("sessions", QJsonObject{{"rows", QJsonArray{session}}, {"next", QJsonValue::Null}});
        write(cli, R"SH(#!/bin/sh
cd "$(dirname "$0")"
case "$1 $2" in
 "insights "*)
    printf '%s\n' "$*" >> report-args
    cat insights.json ;;
 "notes list")
    printf '%s\n' "$*" >> report-args
    case "$*" in
      *--q=missing*) printf '%s\n' '{"rows":[],"next":null,"total":0}' ;;
      *--before=*|*--kind=entry*) cat next.json ;;
      *) cat first.json ;;
    esac ;;
 "rpc ")
    read -r hello && read -r request || exit 2
    printf '%s\n' "$request" >> frames
    case "$request" in
      *'"text":"Retry this note"'*)
        if [ ! -f retry-seen ]; then touch retry-seen; exit 0; fi ;;
      *'"at":"02:00"'*)
        printf '%s\n' "$request" | jq -c '{jsonrpc,id,error:{code:-32602,message:"Time is outside the session",data:{kind:"validation"}}}'
        exit 0 ;;
    esac
    method=$(printf '%s\n' "$request" | jq -r .method)
    case "$method" in
      sessions.list)
        jq -c --argjson r "$request" '{jsonrpc:$r.jsonrpc,id:$r.id,result:.}' sessions.json
        exit 0 ;;
      session.note) file=add.json ;;
      session.note_edit) file=edit.json ;;
      session.note_remove) file=remove.json ;;
      session.edit) file=edit.json ;;
      *) printf '%s\n' "$request" | jq '{jsonrpc,id,result:{}}'; exit 0 ;;
    esac
    jq -c --argjson r "$request" '
      .op_id=$r.params.op_id |
      .changed.sessions[0].id=($r.params.id // $r.params.session_id) |
      .changed.sessions[0].version=($r.params.expected_version+1) |
      {jsonrpc:$r.jsonrpc,id:$r.id,result:.}' "$file" ;;
 *) exec ./salah "$@" ;;
esac
)SH");
        QFile::setPermissions(cli, QFile::ReadOwner | QFile::WriteOwner | QFile::ExeOwner);
        TrackingUiPreviewBackend backend(cli, daemon_path(dir), {}, {});
        auto project = TrackingFixture::projects().at(1).toObject().toVariantMap();
        project["id"] = "<id:1>";
        backend.projectCatalog = {project};
        backend.epicCatalog = rpcFixture("epics_list_paused").value("result").toArray().toVariantList();
        Theme theme(dir.path());
        QQmlEngine engine;
        engine.rootContext()->setContextProperty("backend", &backend);
        engine.rootContext()->setContextProperty("theme", &theme);
        QQmlComponent component(&engine, QUrl("qrc:/qml/Main.qml"));
        QScopedPointer<QObject> root(component.create());
        QVERIFY2(root, qPrintable(component.errorString()));
        auto *window = qobject_cast<QQuickWindow *>(root.data());
        QVERIFY(window);
        window->resize(1280, 1050);
        backend.reload();
        waitForBackendIdle(backend);
        auto click = [window](const QString &name) {
            auto *button = firstShown(window, name);
            return button && button->property("enabled").toBool() && QMetaObject::invokeMethod(button, "clicked");
        };
        window->setProperty("page", 7);
        QTRY_VERIFY(firstShown(window, "insightsFilters"));
        QVERIFY(click("insightsFilters"));
        QVERIFY(click("metricAddChip"));
        QVERIFY(click("metricFilter_distractions_per_hour"));
        firstShown(window, "metricMinField")->setProperty("text", "4");
        QVERIFY(click("metricApplyButton"));
        QVERIFY(click("metricAddChip"));
        QVERIFY(click("metricFilter_quality"));
        QVERIFY(click("metricPresenceButton"));
        waitForBackendIdle(backend);
        QVERIFY(hasVisualText(window, "Distractions/h ≥ 4"));
        QVERIFY(hasVisualText(window, "Quality recorded"));
        shotWindow(window, "insights-metric-filters.png");
        QVERIFY(click("insightsTab_plan"));
        QVERIFY(hasVisualText(window, "Plan adherence uses the date and assignment filters only."));
        QVERIFY(!firstShown(window, "metricAddChip"));
        shotWindow(window, "insights-plan-metric-scope.png");

        QVERIFY(QMetaObject::invokeMethod(window, "showPage", Q_ARG(QVariant, QVariant("notes"))));
        QTRY_COMPARE(backend.noteRows().size(), 1);
        QVERIFY(click("catalogueMoreNotes"));
        QTRY_COMPARE(backend.noteRows().size(), 2);
        QCOMPARE(backend.notesTotal(), 2);
        QVERIFY(hasVisualText(window, "Ärger in the main note"));
        QVERIFY(hasVisualText(window, "Ärger in a timed entry"));
        QVERIFY(click("catalogueNoteKind_entry"));
        QTRY_COMPARE(backend.noteRows().size(), 1);
        QVERIFY(click("metricAddChip"));
        QVERIFY(click("metricFilter_focus"));
        QVERIFY(click("metricPresenceButton"));
        auto *search = firstShown(window, "catalogueNoteSearch");
        QVERIFY(search);
        search->setProperty("text", "ärger");
        QVERIFY(QMetaObject::invokeMethod(search, "accepted"));
        QTRY_VERIFY(!backend.notesLoading());
        QVERIFY(hasVisualText(window, "Focus recorded"));
        shotWindow(window, "notes-page-filters.png");
        QVERIFY(click("catalogueNoteEdit"));
        auto *text = firstShown(window, "editableNoteText");
        QVERIFY(text);
        QTRY_VERIFY(text->property("activeFocus").toBool());
        QTest::keyClick(window, Qt::Key_Return, Qt::ShiftModifier);
        QVERIFY(text->property("text").toString().contains('\n'));
        QTest::keyClick(window, Qt::Key_Escape);
        QTRY_VERIFY(!firstShown(window, "editableNoteText"));
        QVERIFY(offlineRequests(dir).isEmpty());
        QTRY_VERIFY(!backend.notesLoading());
        QVERIFY(click("catalogueNoteEdit"));
        text = firstShown(window, "editableNoteText");
        QVERIFY(text);
        text->setProperty("text", "Retry this note");
        shotWindow(window, "notes-page-inline-edit.png");
        QSignalSpy noteSaved(&backend, &Backend::sessionNoteWriteFinished);
        QTRY_VERIFY(text->property("activeFocus").toBool());
        QTest::keyClick(window, Qt::Key_Return);
        QTRY_COMPARE(noteSaved.size(), 1);
        QVERIFY(!noteSaved.first().at(1).toBool());
        QVERIFY(noteSaved.first().at(2).toBool());
        QVERIFY(!offlineRequests(dir).isEmpty());
        const auto attempted = offlineRequests(dir).last().value("params");
        QVERIFY(text->property("readOnly").toBool());
        QVERIFY(click("editableNoteSave"));
        QTRY_COMPARE(noteSaved.size(), 2);
        QVERIFY2(noteSaved.last().at(1).toBool(), qPrintable(noteSaved.last().at(4).toString()));
        QCOMPARE(offlineRequests(dir).last().value("params"), attempted);
        QTRY_VERIFY(!firstShown(window, "editableNoteSave"));
        QTRY_VERIFY(!backend.notesLoading());
        auto frames = offlineRequests(dir);
        auto noteWrite = frames.last().value("params").toObject();
        QCOMPARE(frames.last().value("method"), QJsonValue("session.note_edit"));
        QCOMPARE(noteWrite.value("note_id"), QJsonValue("<id:5>"));
        QCOMPARE(noteWrite.value("expected_version").toInt(), 4);
        QVERIFY(!noteWrite.value("op_id").toString().isEmpty());

        QVERIFY(click("catalogueOpenSession"));
        QTRY_VERIFY(firstShown(window, "editMainSessionNote"));
        QCOMPARE(firstShown(window, "editMainSessionNote")->property("text").toString(), QString("Main note"));
        QVERIFY(click("editTimedNote_<id:3>"));
        text = firstShown(window, "editableNoteText");
        QVERIFY(text);
        text->setProperty("text", "Revised");
        shotWindow(window, "session-timed-note-edit.png");
        QTRY_VERIFY(text->property("activeFocus").toBool());
        QTest::keyClick(window, Qt::Key_Return);
        auto *prompt = findByName(window, "sessionPrompt");
        QTRY_COMPARE(prompt->property("editVersion").toInt(), 5);
        QVERIFY(click("removeTimedNote_<id:3>"));
        QVERIFY(hasVisualText(window, "Remove this timed note?"));
        shotWindow(window, "session-timed-note-remove.png");
        QVERIFY(click("editableNoteSave"));
        QTRY_COMPARE(prompt->property("editVersion").toInt(), 6);
        QVERIFY(click("addTimedNote"));
        auto *time = firstShown(window, "timedNoteTimeField");
        text = firstShown(window, "editableNoteText");
        QVERIFY(time && text);
        text->setProperty("text", "   ");
        time->setProperty("text", "09:40");
        QVERIFY(!firstShown(window, "editableNoteSave")->property("enabled").toBool());
        text->setProperty("text", "A new thought");
        time->setProperty("text", "02:00");
        QVERIFY(click("editableNoteSave"));
        QTRY_VERIFY(hasVisualText(window, "Time is outside the session"));
        QVERIFY(!time->property("readOnly").toBool());
        time->setProperty("text", "09:40");
        shotWindow(window, "session-timed-note-add.png");
        auto *timeInput = qobject_cast<QQuickItem *>(time);
        QVERIFY(timeInput);
        timeInput->forceActiveFocus();
        QTRY_VERIFY(timeInput->hasActiveFocus());
        QVERIFY(timeInput->property("acceptableInput").toBool());
        QTest::keyClick(window, Qt::Key_Return);
        QTRY_COMPARE(prompt->property("editVersion").toInt(), 7);
        frames = offlineRequests(dir);
        QCOMPARE(frames.last().value("method"), QJsonValue("session.note"));
        QCOMPARE(frames.last().value("params").toObject().value("at"), QJsonValue("09:40"));
        QCOMPARE(frames.last().value("params").toObject().value("expected_version").toInt(), 6);
        QVERIFY(window->property("sessionPromptVisible").toBool());
        QVERIFY(click("sessionSaveButton"));
        QTRY_VERIFY(!window->property("sessionPromptVisible").toBool());
        QCOMPARE(offlineRequests(dir).last().value("params").toObject().value("expected_version").toInt(), 7);

        search->setProperty("text", "missing");
        QVERIFY(QMetaObject::invokeMethod(search, "accepted"));
        QTRY_VERIFY(!backend.notesLoading());
        QVERIFY(hasVisualText(window, "No notes match Last 28 days · Focus recorded · Timed notes · Search “missing”."));
        shotWindow(window, "notes-page-empty.png");
        const auto saved = QJsonDocument::fromJson(backend.uiSetting("notes/filters").toString().toUtf8()).object();
        QCOMPARE(saved.value("kind"), QJsonValue("entry"));
        QCOMPARE(saved.value("filter").toObject().value("values").toObject().value("focus"), QJsonValue(QJsonObject{}));
        QFile args(dir.filePath("report-args"));
        QVERIFY(args.open(QIODevice::ReadOnly));
        const auto commands = args.readAll();
        QVERIFY(commands.contains("--min distractions_per_hour=4 --has-value quality"));
        QVERIFY(commands.contains("--has-value focus"));
        QVERIFY(commands.contains("--before="));
    }

    void inlineNotesAcrossSessionSurfaces() {
        QTemporaryDir dir;
        fake(dir);
        write(dir.filePath("day.json"), QJsonDocument(TrackingFixture::day(fixture("day"))).toJson());
        auto status = TrackingFixture::status(fixture("status_running"));
        auto activeSession = status.value("running").toObject();
        activeSession.insert("max_minutes", 90);
        status.insert("running", activeSession);
        write(dir.filePath("status.json"), QJsonDocument(status).toJson());
        const auto cli = dir.filePath("inline-cli");
        write(cli, R"SH(#!/bin/sh
cd "$(dirname "$0")"
case "$1" in
    day) cat day.json ;;
    rpc)
        read -r hello && read -r request || exit 2
        printf '%s\n' "$request" >> frames
        method=$(printf '%s\n' "$request" | jq -r .method)
        if [ "$method" = session.note_edit ]; then
            jq -c --argjson r "$request" '
                .running.version += 1 |
                (.running.notes[] | select(.id == $r.params.note_id)).text = $r.params.text
            ' status.json > updated-status.json && mv updated-status.json status.json
            sessions=$(jq -c '[.running | del(.max_minutes)]' status.json)
        else
            sessions='[]'
        fi
        printf '%s\n' "$request" | jq -c --argjson sessions "$sessions" '
            {jsonrpc,id,result:{revision:1,op_id:.params.op_id,
                changed:{items:[],sessions:$sessions,projects:[],tags:[],metrics:[],marks:[],deleted:[]}}}
        ' ;;
    *) exec ./salah "$@" ;;
esac
)SH");
        QFile::setPermissions(cli, QFile::ReadOwner | QFile::WriteOwner | QFile::ExeOwner);
        ReportsPreviewBackend backend(cli, daemon_path(dir), {}, {});
        const QVariantMap reportSession{{"id", "s-inline"}, {"version", 7}, {"day", "2031-05-14"},
            {"minutes", 30}, {"note", "Read the first chapter"}, {"item", QVariantMap{{"title", "Reading"}}},
            {"notes", QVariantList{QVariantMap{{"id", "n-inline"}, {"at", "2031-05-14T07:30:00Z"},
                                               {"text", "Finished page twelve"}}}}};
        backend.previewSessions = {reportSession};
        backend.previewEpicSessions = {reportSession};
        backend.report = fixture("insights").toVariantMap();
        backend.report["best"] = QVariantList{reportSession};
        backend.report["hardest"] = QVariantList{};
        backend.reviewData = fixture("review_get").toVariantMap();
        auto summary = backend.reviewData.value("summary").toMap();
        summary["sessions_with_notes"] = QVariantList{reportSession};
        summary["sessions_with_notes_count"] = 1;
        backend.reviewData["summary"] = summary;
        Theme theme(dir.path());
        QQmlEngine engine;
        engine.rootContext()->setContextProperty("backend", &backend);
        engine.rootContext()->setContextProperty("theme", &theme);
        QQmlComponent component(&engine, QUrl("qrc:/qml/Main.qml"));
        QScopedPointer<QObject> root(component.create());
        QVERIFY2(root, qPrintable(component.errorString()));
        auto *window = qobject_cast<QQuickWindow *>(root.data());
        QVERIFY(window);
        window->resize(1280, 1220);
        window->show();
        QVERIFY(QTest::qWaitForWindowActive(window));
        backend.reload();
        waitForBackendIdle(backend);

        auto button = [&](const QString &text) -> QQuickItem * {
            for (auto *item : visualNamed(window, "inlineNoteText")) {
                auto *quick = qobject_cast<QQuickItem *>(item);
                if (quick && quick->isVisible() && quick->property("text").toString() == text) return quick;
            }
            return nullptr;
        };
        auto click = [&](QQuickItem *item) {
            QTest::mouseClick(window, Qt::LeftButton, {}, item->mapToScene(QPointF(item->width()/2, item->height()/2)).toPoint());
        };
        auto invoke = [&](const char *name) {
            auto *item = firstShown(window, QString::fromLatin1(name));
            return item && QMetaObject::invokeMethod(item, "clicked");
        };
        auto verifyEdit = [&](QQuickItem *note, const QString &shot, bool mouse) {
            QVERIFY(note);
            const auto original = note->property("text").toString();
            QTest::qWait(70);
            if (mouse) click(note);
            else QVERIFY(QMetaObject::invokeMethod(note, "clicked"));
            QTRY_VERIFY2(firstShown(window, "editableNoteText"),
                         qPrintable(QString("%1 at (%2,%3)").arg(shot)
                             .arg(note->mapToScene({0, 0}).x()).arg(note->mapToScene({0, 0}).y())));
            auto *field = firstShown(window, "editableNoteText");
            QTRY_VERIFY(field->property("activeFocus").toBool());
            QCOMPARE(field->property("text").toString(), original);
            QTest::keyClick(window, Qt::Key_Return, Qt::ShiftModifier);
            QVERIFY(field->property("text").toString().contains('\n'));
            QVERIFY(!root->property("sessionPromptVisible").toBool());
            shotWindow(window, shot);
            QTest::keyClick(window, Qt::Key_Escape);
            QTRY_VERIFY(!firstShown(window, "editableNoteText"));
            QVERIFY(hasVisualText(window, original));
        };

        QTRY_VERIFY(button("Phone buzzed, put it away"));
        verifyEdit(button("Phone buzzed, put it away"), "inline-running-note.png", true);
        QObject *timeline = nullptr;
        for (QObject *object : root->findChildren<QObject *>())
            if (object->metaObject()->indexOfMethod("toggleExpanded(QVariant)") >= 0) timeline = object;
        QVERIFY(timeline);
        QVERIFY(QMetaObject::invokeMethod(timeline, "toggleExpanded", Q_ARG(QVariant, QVariant("quran"))));
        QTRY_VERIFY(button("Calm morning, slow recitation"));
        verifyEdit(button("Calm morning, slow recitation"), "inline-today-note.png", false);

        QVERIFY(QMetaObject::invokeMethod(window, "showPage", Q_ARG(QVariant, QVariant("statistics"))));
        auto *stats = findByName(window, "statsScroll");
        QVERIFY(QMetaObject::invokeMethod(stats, "setTab", Q_ARG(QVariant, QVariant("notes"))));
        QTRY_VERIFY(button("Read the first chapter"));
        verifyEdit(button("Read the first chapter"), "inline-statistics-note.png", false);
        // The session metadata row still opens the outer session editor.
        auto *hit = qobject_cast<QQuickItem *>(firstShown(window, "sessionRowOpenArea"));
        QVERIFY(hit);
        QTest::mouseClick(window, Qt::LeftButton, {}, hit->mapToScene(QPointF(30, 16)).toPoint());
        QTRY_VERIFY(root->property("sessionPromptVisible").toBool());
        QVERIFY(invoke("editMainSessionNote"));
        QTRY_VERIFY(firstShown(window, "editableNoteText"));
        shotWindow(window, "inline-session-main-note.png");
        QTest::keyClick(window, Qt::Key_Escape);
        QTRY_VERIFY(!firstShown(window, "editableNoteText"));
        QVERIFY(root->property("sessionPromptVisible").toBool());
        QTest::keyClick(window, Qt::Key_Escape);
        QTRY_VERIFY(!root->property("sessionPromptVisible").toBool());

        root->setProperty("page", 7);
        QTRY_VERIFY(invoke("insightsTab_sessions"));
        QTRY_VERIFY(button("Read the first chapter"));
        verifyEdit(button("Read the first chapter"), "inline-insights-note.png", false);
        auto *first = button("Read the first chapter");
        auto *second = button("Finished page twelve");
        QVERIFY(first && second);
        QVERIFY(QMetaObject::invokeMethod(first, "clicked"));
        QTRY_VERIFY(firstShown(window, "editableNoteText"));
        QVERIFY(QMetaObject::invokeMethod(second, "clicked"));
        QTRY_VERIFY(firstShown(window, "editableNoteText") &&
                    firstShown(window, "editableNoteText")->property("text").toString() == "Finished page twelve");
        auto *draft = firstShown(window, "editableNoteText");
        draft->setProperty("text", "Still editing");
        QVERIFY(QMetaObject::invokeMethod(first, "clicked"));
        QVERIFY(hasVisualText(window, "Unsaved note"));
        QTRY_VERIFY(draft->property("activeFocus").toBool());
        QCOMPARE(draft->property("text").toString(), QString("Still editing"));

        QVERIFY(QMetaObject::invokeMethod(window, "openEpic", Q_ARG(QVariant, QVariant("e-juz"))));
        QTRY_VERIFY(button("Read the first chapter"));
        QVERIFY(QMetaObject::invokeMethod(button("Read the first chapter"), "clicked"));
        QTRY_COMPARE(root->property("page").toInt(), 7);
        QTRY_VERIFY(draft->property("activeFocus").toBool());
        QCOMPARE(draft->property("text").toString(), QString("Still editing"));
        QTest::keyClick(window, Qt::Key_Escape);
        QTRY_VERIFY(!firstShown(window, "editableNoteText"));

        QVERIFY(QMetaObject::invokeMethod(window, "openEpic", Q_ARG(QVariant, QVariant("e-juz"))));
        QTRY_VERIFY(button("Read the first chapter"));
        auto *epic = firstShown(window, "epicPage");
        QVERIFY(epic);
        auto *viewport = epic->property("contentItem").value<QQuickItem *>();
        QVERIFY(viewport);
        viewport->setProperty("contentY", qMax(0.0, viewport->property("contentHeight").toReal() - viewport->height()));
        verifyEdit(button("Read the first chapter"), "inline-epic-note.png", true);

        root->setProperty("page", 8);
        QTRY_VERIFY(button("Finished page twelve"));
        verifyEdit(button("Finished page twelve"), "inline-review-note.png", true);
        QVERIFY(offlineRequests(dir).isEmpty());

        // A note mutation only returns SessionView and leaves the tracking cap intact.
        root->setProperty("page", 0);
        const QVariantMap running = backend.running();
        const auto cap = running.value("max_minutes");
        QVERIFY(cap.toInt() > 0);
        auto *runningNote = button("Phone buzzed, put it away");
        QVERIFY(runningNote);
        click(runningNote);
        QTRY_VERIFY(firstShown(window, "editableNoteText"));
        auto *runningDraft = firstShown(window, "editableNoteText");
        QTRY_VERIFY(runningDraft->property("activeFocus").toBool());
        runningDraft->setProperty("text", "Put the phone away");
        bool acknowledged = false;
        bool keptCap = false;
        connect(&backend, &Backend::runningChanged, window, [&] {
            if (!acknowledged && backend.running().value("version").toInt() > running.value("version").toInt()) {
                acknowledged = true;
                keptCap = backend.running().value("max_minutes") == cap;
            }
        });
        QTest::keyClick(window, Qt::Key_Return);
        QTRY_VERIFY(button("Put the phone away"));
        QVERIFY(keptCap);
        const auto editedNote = offlineRequests(dir).last();
        QCOMPARE(editedNote.value("method").toString(), QString("session.note_edit"));
        QCOMPARE(editedNote.value("params").toObject().value("expected_version").toInt(), running.value("version").toInt());

        // Enter is plain Save even if focus is on Save & Done.
        QVERIFY(QMetaObject::invokeMethod(window, "pauseRunning"));
        auto *alternate = qobject_cast<QQuickItem *>(firstShown(window, "sessionSaveDoneButton"));
        QVERIFY(alternate);
        alternate->forceActiveFocus();
        QTest::keyClick(window, Qt::Key_Return);
        QTRY_COMPARE(offlineRequests(dir).size(), 2);
        const auto stopped = offlineRequests(dir).last();
        QCOMPARE(stopped.value("method").toString(), QString("session.stop"));
        QVERIFY(!stopped.value("params").toObject().contains("done"));
        QTRY_VERIFY(!root->property("sessionPromptVisible").toBool());
    }

    void insightsDateRangeAndScope() {
        QTemporaryDir dir;
        FakeDaemon daemon(daemon_path(dir));
        if (!daemon.ok()) QSKIP("AF_UNIX unavailable in sandbox");
        const auto report = fixture("insights");
        auto tracking = trackingHandler(trackingState());
        daemon.setHandler([&](const QJsonObject &request, QLocalSocket *socket, FakeDaemon *server) {
            if (request.value("method") == "insights.get") server->respond(socket, request, report);
            else tracking(request, socket, server);
        });
        Backend backend(nullptr, fake(dir), 3000, daemon_path(dir));
        backend.reload();
        waitForBackendIdle(backend);
        backend.loadInsights({{"days", 7}});
        QTRY_COMPARE(backend.insights(), report.toVariantMap());
        auto params = lastRequest(daemon, "insights.get").value("params").toObject();
        const QDate today = QDate::fromString(backend.todayDay(), Qt::ISODate);
        QCOMPARE(params, (QJsonObject{{"from", today.addDays(-6).toString(Qt::ISODate)}, {"to", backend.todayDay()}}));
        const QJsonObject scoped{{"from", "2031-05-01"}, {"to", "2031-05-14"}, {"tag_id", "none"},
                                 {"project_id", "none"}, {"epic_id", "none"}, {"item_id", "read"},
                                 {"minutes_min", 20}, {"values", QJsonObject{{"quality", QJsonObject{}},
                                     {"distractions_per_hour", QJsonObject{{"min", 4}}}}}};
        backend.loadInsights(scoped.toVariantMap());
        QTRY_COMPARE(lastRequest(daemon, "insights.get").value("params").toObject(), scoped);
        backend.loadInsights({{"from", "2031-05-14"}, {"to", "2031-05-01"}});
        QVERIFY(backend.insights().isEmpty());
        QCOMPARE(requestCount(daemon, "insights.get"), 2);
    }

    void launchPageArgument() {
        QString warning;
        QCOMPARE(launch::startPage({"salah-app"}, &warning), QString("today"));
        QVERIFY(warning.isEmpty());
        for (const QString &name : launch::pageNames()) {
            QCOMPARE(launch::startPage({"salah-app", "--page", name}, &warning), name);
            QCOMPARE(launch::startPage({"salah-app", "--page=" + name}, &warning), name);
            QVERIFY(warning.isEmpty());
        }
        QCOMPARE(launch::startPage({"salah-app", "--page", "Review"}, &warning), QString("review"));
        QVERIFY(launch::pageNames().contains("horizons"));
        QCOMPARE(launch::startPage({"salah-app", "--page", "horizons"}, &warning), QString("horizons"));
        QCOMPARE(launch::startPage({"salah-app", "--page", "nowhere"}, &warning), QString("today"));
        QVERIFY(warning.contains("nowhere"));
        warning.clear();
        QCOMPARE(launch::startPage({"salah-app", "--page"}, &warning), QString("today"));
        QVERIFY(!warning.isEmpty());

        QTemporaryDir dir;
        TrackingUiPreviewBackend backend(fake(dir), daemon_path(dir), backlogRows(), backlogRows());
        Theme theme(dir.path());
        QQmlEngine engine;
        engine.rootContext()->setContextProperty("backend", &backend);
        engine.rootContext()->setContextProperty("theme", &theme);
        QQmlComponent component(&engine, QUrl("qrc:/qml/Main.qml"));
        QScopedPointer<QObject> root(component.create());
        QVERIFY2(root, qPrintable(component.errorString()));
        const QList<QPair<QString, int>> pages{{"today", 0}, {"routines", 1}, {"statistics", 2}, {"settings", 3},
                                               {"backlog", 5}, {"goals", 12}, {"insights", 7}, {"review", 8}, {"notes", 9},
                                               {"reports", 10}, {"checkpoint", 11}, {"horizons", 12}};
        for (const auto &entry : pages) {
            QVariant ok;
            QVERIFY(QMetaObject::invokeMethod(root.data(), "showPage", Q_RETURN_ARG(QVariant, ok), Q_ARG(QVariant, entry.first)));
            QVERIFY(ok.toBool());
            QCOMPARE(root->property("page").toInt(), entry.second);
        }
        QVariant ok;
        QVERIFY(QMetaObject::invokeMethod(root.data(), "showPage", Q_RETURN_ARG(QVariant, ok), Q_ARG(QVariant, "nowhere")));
        QVERIFY(!ok.toBool());
    }

    void reviewPageScreens() {
        QTemporaryDir dir;
        ReportsPreviewBackend backend(fake(dir), daemon_path(dir), backlogRows(), backlogRows());
        const QJsonObject review = fixture("review_get");
        backend.reviewData = review.toVariantMap();
        Theme theme(dir.path());
        QQmlEngine engine;
        engine.rootContext()->setContextProperty("backend", &backend);
        engine.rootContext()->setContextProperty("theme", &theme);
        QQmlComponent component(&engine, QUrl("qrc:/qml/Main.qml"));
        QScopedPointer<QObject> root(component.create());
        QVERIFY2(root, qPrintable(component.errorString()));
        auto *window = qobject_cast<QQuickWindow *>(root.data());
        QVERIFY(window);
        window->resize(1280, 1500);
        window->show();
        QVERIFY(QTest::qWaitForWindowActive(window));
        auto *link = qobject_cast<QQuickItem *>(findByName(window, "reviewSidebarItem"));
        QVERIFY(link);
        QTest::mouseClick(window, Qt::LeftButton, {}, link->mapToScene(QPointF(link->width()/2, link->height()/2)).toPoint());
        QCOMPARE(root->property("page").toInt(), 8);
        auto *page = firstShown(window, "reviewPage");
        QVERIFY(page);
        // Default: the last full week, a Monday, one before the current week.
        backend.date = "2031-05-26";
        emit backend.todayDayChanged();
        QTRY_COMPARE(backend.reads.last(), QString("2031-05-19"));
        backend.date = "2031-05-19";
        emit backend.todayDayChanged();
        QTRY_COMPARE(backend.reads.last(), QString("2031-05-12"));
        const QString current = page->property("currentWeek").toString();
        const QDate last = QDate::fromString(page->property("week").toString(), Qt::ISODate);
        QVERIFY(last.isValid());
        QCOMPARE(last.dayOfWeek(), 1);
        QCOMPARE(last.addDays(7).toString(Qt::ISODate), current);
        QVERIFY(!firstShown(window, "reviewNextWeek")->property("enabled").toBool() == false);
        QVERIFY(QMetaObject::invokeMethod(firstShown(window, "reviewNextWeek"), "clicked"));
        QCOMPARE(page->property("week").toString(), current);
        QVERIFY(!firstShown(window, "reviewNextWeek")->property("enabled").toBool());
        QVERIFY(QMetaObject::invokeMethod(firstShown(window, "reviewNextWeek"), "clicked"));
        QCOMPARE(page->property("week").toString(), current);
        QVERIFY(QMetaObject::invokeMethod(firstShown(window, "reviewPrevWeek"), "clicked"));
        QCOMPARE(page->property("week").toString(), last.toString(Qt::ISODate));
        QCOMPARE(page->property("week").toString(), review.value("week").toString());
        emit backend.previewChanged();
        QVERIFY(hasVisualText(window, "Minutes by project"));
        QVERIFY(hasVisualText(window, "No project"));
        QVERIFY(hasVisualText(window, "No epic"));
        QVERIFY(hasVisualText(window, "Study"));
        QVERIFY(hasVisualText(window, "Chapter"));
        QVERIFY(hasVisualText(window, "Goals met  ·  3"));
        QVERIFY(hasVisualText(window, "Sessions with notes  ·  2"));
        // Each goal of the week with its periods' states.
        QVERIFY(firstShown(window, "reviewGoalStates"));
        QVERIFY(hasVisualText(window, "Goals this week  ·  2"));
        QVERIFY(hasVisualText(window, "2 of 3 reached"));
        QCOMPARE(firstShown(window, "reviewBacklogCount")->property("text").toString(), QString("0"));
        QCOMPARE(firstShown(window, "reviewDistractions")->property("text").toString(), QString::number(review.value("summary").toObject().value("distractions_per_hour").toDouble()));
        QCOMPARE(firstShown(window, "reviewPreviousDistractions")->property("text").toString(), QString("6"));
        QCOMPARE(firstShown(window, "reviewNote")->property("text").toString(), QString("Keep reading.\nTry mornings."));
        QVERIFY(firstShown(window, "reviewSession_" + review.value("summary").toObject().value("sessions_with_notes").toArray().first().toObject().value("id").toString()));
        QVERIFY(!firstShown(window, "reviewSave")->property("enabled").toBool());
        firstShown(window, "reviewNote")->setProperty("text", "Keep reading.\nTry mornings.\nMore.");
        QVERIFY(firstShown(window, "reviewSave")->property("enabled").toBool());
        shotWindow(window, "review-page.png");
        auto *note = firstShown(window, "reviewNote");
        auto *search = firstShown(window, "reviewNotesSearch");
        auto *save = firstShown(window, "reviewSave");
        auto *confirmation = findByName(window, "reviewSaved");
        QVERIFY(note && search && confirmation);
        QVERIFY(QMetaObject::invokeMethod(note, "forceActiveFocus"));
        QTest::keyClick(window, Qt::Key_Return, Qt::ShiftModifier);
        QCOMPARE(note->property("text").toString().count('\n'), 3);
        QTest::keyClick(window, Qt::Key_Escape);
        QCOMPARE(note->property("text").toString(), QString("Keep reading.\nTry mornings."));
        QVERIFY(!save->property("enabled").toBool());
        const QString week = review.value("week").toString();
        search->setProperty("text", " SHOP ");
        QTRY_VERIFY(hasVisualText(window, "Sessions with notes  ·  1 of 2 shown"));
        QCOMPARE(page->property("matchingNotes").toList().first().toMap().value("id"),
                 review.value("summary").toObject().value("sessions_with_notes").toArray().first().toObject().value("id").toVariant());
        search->setProperty("text", "mOnDaY");
        QCOMPARE(page->property("matchingNotes").toList().size(), 1);
        search->setProperty("text", "missing");
        QTRY_VERIFY(hasVisualText(window, "No matching notes."));
        search->setProperty("text", "shop");
        note->setProperty("text", "My draft");
        backend.reviewData["note"] = "Changed from another client";
        emit backend.previewChanged();
        QCOMPARE(note->property("text").toString(), QString("My draft"));
        shotWindow(window, "review-draft-filter.png");
        QVERIFY(QMetaObject::invokeMethod(note, "forceActiveFocus"));
        QTest::keyClick(window, Qt::Key_Return);
        QCOMPARE(backend.submittedWeek, week);
        QCOMPARE(backend.submittedNote, QString("My draft"));
        QVERIFY(!save->property("enabled").toBool());
        note->setProperty("text", "Edited during save");
        emit backend.reviewSaveFinished(true, {}, week, "My draft");
        QVERIFY(save->property("enabled").toBool());
        QCOMPARE(confirmation->property("opacity").toReal(), 0.0);
        backend.reviewData["note"] = "My draft";
        emit backend.previewChanged();
        QCOMPARE(note->property("text").toString(), QString("Edited during save"));
        QVERIFY(QMetaObject::invokeMethod(save, "clicked"));
        QVERIFY(QMetaObject::invokeMethod(firstShown(window, "reviewPrevWeek"), "clicked"));
        const QString otherWeek = page->property("week").toString();
        backend.reviewData["week"] = otherWeek;
        backend.reviewData["note"] = "Older week";
        emit backend.previewChanged();
        QCOMPARE(search->property("text").toString(), QString());
        QCOMPARE(note->property("text").toString(), QString("Older week"));
        note->setProperty("text", "Second draft");
        emit backend.reviewSaveFinished(true, {}, week, "Edited during save");
        QCOMPARE(confirmation->property("opacity").toReal(), 0.0);
        backend.date = "2031-06-02";
        emit backend.todayDayChanged();
        QTRY_COMPARE(backend.reads.last(), otherWeek);
        QCOMPARE(page->property("currentWeek").toString(), backend.date);
        QCOMPARE(page->property("week").toString(), otherWeek);
        QVERIFY(QMetaObject::invokeMethod(firstShown(window, "reviewNextWeek"), "clicked"));
        backend.reviewData["week"] = week;
        backend.reviewData["note"] = "Edited during save";
        emit backend.previewChanged();
        QCOMPARE(note->property("text").toString(), QString("Edited during save"));
        QVERIFY(!save->property("enabled").toBool());
        QVERIFY(QMetaObject::invokeMethod(firstShown(window, "reviewPrevWeek"), "clicked"));
        backend.reviewData["week"] = otherWeek;
        backend.reviewData["note"] = "Older week";
        emit backend.previewChanged();
        QCOMPARE(note->property("text").toString(), QString("Second draft"));
        QVERIFY(QMetaObject::invokeMethod(save, "clicked"));
        emit backend.reviewSaveFinished(false, "Try again", otherWeek, "Second draft");
        QVERIFY(save->property("enabled").toBool());
        QVERIFY(QMetaObject::invokeMethod(save, "clicked"));
        emit backend.reviewSaveFinished(true, {}, otherWeek, "Second draft");
        QTRY_VERIFY(confirmation->property("opacity").toReal() > 0);
        QVERIFY(!save->property("enabled").toBool());
        auto preview = backend.reviewData.value("summary").toMap();
        preview["goals_met_count"] = 81;
        preview["sessions_with_notes_count"] = 48;
        preview["sessions_with_notes_more"] = true;
        backend.reviewData["summary"] = preview;
        emit backend.previewChanged();
        QVERIFY(hasVisualText(window, "Sessions with notes  ·  2 of 48"));
        QVERIFY(hasVisualText(window, "Goals met  ·  81  ·  3 shown"));
        shotWindow(window, "review-truncated-goals.png");
        QCOMPARE(search->property("placeholderText").toString(), QString("Search notes shown here"));
        // A week with nothing: counts are zeros, never hidden.
        QVariantMap empty = backend.reviewData;
        QVariantMap summary = empty.value("summary").toMap();
        summary["by_project"] = QVariantList{};
        summary["by_epic"] = QVariantList{};
        summary["goals_met"] = QVariantList{};
        summary["goals_met_count"] = 0;
        summary["sessions_with_notes"] = QVariantList{};
        summary["sessions_with_notes_count"] = 0;
        summary["sessions_with_notes_more"] = false;
        summary["distractions_per_hour"] = QVariant();
        summary["previous_distractions_per_hour"] = QVariant();
        empty["summary"] = summary;
        empty["note"] = QVariant();
        backend.reviewData = empty;
        emit backend.previewChanged();
        QVERIFY(hasVisualText(window, "Goals met  ·  0"));
        QVERIFY(hasVisualText(window, "No tracked minutes this week."));
        QVERIFY(hasVisualText(window, "No sessions with notes this week."));
        QCOMPARE(firstShown(window, "reviewDistractions")->property("text").toString(), QString("—"));
        shotWindow(window, "review-empty.png");
    }

    void reviewSearchPaginatesEntriesBeyondThePreview() {
        QTemporaryDir dir;
        ReportsPreviewBackend backend(fake(dir), daemon_path(dir), {}, {});
        backend.hasRemoteNoteSearch = true;
        backend.reviewData = fixture("review_get").toVariantMap();
        Theme theme(dir.path());
        QQmlEngine engine;
        engine.rootContext()->setContextProperty("backend", &backend);
        engine.rootContext()->setContextProperty("theme", &theme);
        QQmlComponent component(&engine, QUrl("qrc:/qml/Main.qml"));
        QScopedPointer<QObject> root(component.create());
        QVERIFY2(root, qPrintable(component.errorString()));
        auto *window = qobject_cast<QQuickWindow *>(root.data());
        window->resize(1280, 1400);
        window->setProperty("page", 8);
        auto *search = firstShown(window, "reviewNotesSearch");
        QVERIFY(search);
        search->setProperty("text", "stale");
        QTRY_COMPARE(backend.noteSearches.size(), 1);
        const auto stale = backend.noteSearches.last();
        search->setProperty("text", "  ÅNGSTRÖM  ");
        QTRY_COMPARE(backend.noteSearches.size(), 2);
        const auto first = backend.noteSearches.last();
        QCOMPARE(first.week, QString("2031-05-12"));
        QCOMPARE(first.query, QString("ÅNGSTRÖM"));
        QVERIFY(first.after.isEmpty());
        auto session = fixture("review_get").value("summary").toObject().value("sessions_with_notes").toArray().first().toObject().toVariantMap();
        session["notes"] = QVariantList{QVariantMap{{"id", "found-first"}, {"text", "Newest Ångström match"}, {"at", "2031-05-14T04:31:00Z"}}};
        emit backend.reviewNotesLoaded(stale.request, {{"rows", QVariantList{session}}}, {}, false);
        QVERIFY(!hasVisualText(window, "Newest Ångström match"));
        emit backend.reviewNotesLoaded(first.request, {{"rows", QVariantList{session}}, {"next", "more"}}, {}, false);
        auto *page = firstShown(window, "reviewPage");
        auto *more = firstShown(window, "reviewMoreNotes");
        QVERIFY(more);
        QVERIFY(QMetaObject::invokeMethod(more, "clicked"));
        QCOMPARE(backend.noteSearches.size(), 3);
        const auto second = backend.noteSearches.last();
        QCOMPARE(second.week, first.week);
        QCOMPARE(second.query, first.query);
        QCOMPARE(second.after, QString("more"));
        session["notes"] = QVariantList{QVariantMap{{"id", "found-second"}, {"text", "Oldest Ångström match"}, {"at", "2031-05-14T04:21:00Z"}}};
        emit backend.reviewNotesLoaded(second.request, {{"rows", QVariantList{session}}}, {}, false);
        const auto matches = page->property("matchingNotes").toList();
        QCOMPARE(matches.size(), 1);
        const auto notes = matches.first().toMap().value("notes").toList();
        QCOMPARE(notes.size(), 2);
        QCOMPARE(notes.first().toMap().value("text").toString(), QString("Oldest Ångström match"));
        QVERIFY(hasVisualText(window, "Sessions with notes  ·  1 matching shown"));
        QVERIFY(!firstShown(window, "reviewMoreNotes"));
        shotWindow(window, "review-search-all-notes.png");
        firstShown(window, "reviewNote")->setProperty("text", "Kept across searches");
        QVERIFY(QMetaObject::invokeMethod(firstShown(window, "reviewPrevWeek"), "clicked"));
        QCOMPARE(search->property("text").toString(), QString());
        QVERIFY(QMetaObject::invokeMethod(firstShown(window, "reviewNextWeek"), "clicked"));
        QCOMPARE(firstShown(window, "reviewNote")->property("text").toString(), QString("Kept across searches"));
    }

    void reviewSaveReplaysLostAcknowledgement() {
        QTemporaryDir dir;
        const QString program = dir.filePath("review-rpc");
        write(program, R"SH(#!/bin/sh
cd "$(dirname "$0")"
read -r hello && read -r request || exit 2
printf '%s\n' "$request" >> frames
op=$(printf '%s\n' "$request" | jq -r .params.op_id)
if [ ! -f operation ]; then
    printf '%s' "$op" > operation
    printf '%s' 'Draft A' > saved
    exit 0
fi
if [ "$op" != "$(cat operation)" ]; then printf '%s' 'Draft A' > saved; fi
printf '%s\n' "$request" | jq -c '{jsonrpc,id,result:{revision:1,op_id:.params.op_id,changed:{items:[],sessions:[],projects:[],tags:[],metrics:[],marks:[],deleted:[]}}}'
)SH");
        QFile::setPermissions(program, QFile::ReadOwner | QFile::WriteOwner | QFile::ExeOwner);
        Backend backend(nullptr, program, 3000, daemon_path(dir));
        QSignalSpy saves(&backend, &Backend::reviewSaveFinished);
        backend.saveReview("2031-05-14", "Draft A");
        QTRY_COMPARE(saves.size(), 1);
        QVERIFY(!saves.first().at(0).toBool());
        // Another client writes B after the original operation committed.
        write(dir.filePath("saved"), "Draft B");
        backend.saveReview("2031-05-12", "Draft A");
        QTRY_COMPARE(saves.size(), 2);
        QVERIFY(saves.last().at(0).toBool());
        const auto frames = offlineRequests(dir);
        QCOMPARE(frames.size(), 2);
        QCOMPARE(frames.first().value("params"), frames.last().value("params"));
        QFile saved(dir.filePath("saved"));
        QVERIFY(saved.open(QIODevice::ReadOnly));
        QCOMPARE(saved.readAll(), QByteArray("Draft B"));
    }

    void reviewRequestsAndSaves() {
        QTemporaryDir dir;
        FakeDaemon daemon(daemon_path(dir));
        if (!daemon.ok()) QSKIP("AF_UNIX unavailable in sandbox");
        const auto review = fixture("review_get");
        const auto saved = rpcFixture("review_save").value("result").toObject();
        auto tracking = trackingHandler(trackingState());
        daemon.setHandler([&](const QJsonObject &request, QLocalSocket *socket, FakeDaemon *server) {
            const QString method = request.value("method").toString();
            if (method == "review.get") server->respond(socket, request, review);
            else if (method == "review.notes") server->respond(socket, request, QJsonObject{
                {"rows", review.value("summary").toObject().value("sessions_with_notes")}, {"next", "opaque"}});
            else if (method == "review.save") server->respond(socket, request, saved);
            else tracking(request, socket, server);
        });
        Backend backend(nullptr, fake(dir), 3000, daemon_path(dir));
        backend.reload();
        waitForBackendIdle(backend);
        QCOMPARE(backend.reviewWeekStart("2031-05-14"), QString("2031-05-12"));
        QCOMPARE(backend.reviewWeekStart("2031-05-18", -1), QString("2031-05-05"));
        // A mid-week day is normalised to its Monday.
        backend.loadReview("2031-05-14");
        QTRY_COMPARE(backend.review(), review.toVariantMap());
        QCOMPARE(lastRequest(daemon, "review.get").value("params").toObject(), (QJsonObject{{"week", "2031-05-12"}}));
        backend.saveReview("2031-05-12", "Keep reading.\nTry mornings.");
        QTRY_COMPARE(requestCount(daemon, "review.save"), 1);
        auto params = lastRequest(daemon, "review.save").value("params").toObject();
        QCOMPARE(params.value("week").toString(), QString("2031-05-12"));
        QCOMPARE(params.value("note").toString(), QString("Keep reading.\nTry mornings."));
        QVERIFY(!params.value("op_id").toString().isEmpty());
        // An empty note removes the reflection.
        backend.saveReview("2031-05-12", "  \n ");
        QTRY_COMPARE(requestCount(daemon, "review.save"), 2);
        QCOMPARE(lastRequest(daemon, "review.save").value("params").toObject().value("note").toString(), QString());
        QSignalSpy notePages(&backend, &Backend::reviewNotesLoaded);
        backend.searchReviewNotes(7, "2031-05-12", "shop", "opaque");
        QTRY_COMPARE(notePages.size(), 1);
        QCOMPARE(notePages.first().at(0).toInt(), 7);
        QCOMPARE(notePages.first().at(1).toMap().value("next").toString(), QString("opaque"));
        QCOMPARE(lastRequest(daemon, "review.notes").value("params").toObject(),
                 (QJsonObject{{"week", "2031-05-12"}, {"query", "shop"}, {"after", "opaque"}}));
        // Another surface saving the reflection reloads the open week.
        const int before = requestCount(daemon, "review.get");
        QSignalSpy spy(&backend, &Backend::reviewsInvalidated);
        daemon.notifyChanged(500, {"reviews"});
        QTRY_VERIFY_WITH_TIMEOUT(spy.count() >= 1, 3000);
        daemon.notifyChanged(501, {"projects"});
        QTRY_COMPARE(spy.count(), 2);
        daemon.notifyChanged(502, {"epics"});
        QTRY_COMPARE(spy.count(), 3);
        Q_UNUSED(before);
    }

    void goalFixturesDecode() {
        for (const char *name : {"goal_add", "goal_edit_tiers"})
            QVERIFY2(Dto::decode<Dto::MutationResult>(fixture(name)), name);
        const QJsonArray listed = rpcFixture("goals_list").value("result").toArray();
        QCOMPARE(listed.size(), 6);
        for (const char *key : {"id", "project_id", "epic_id", "item_id", "period", "metric_id", "direction", "target",
                                "floor", "ceiling", "starts_on", "ends_on", "position", "progress", "version"})
            QVERIFY2(listed.first().toObject().contains(key), key);
        QCOMPARE(goalRows().size(), 6);
        QCOMPARE(goalRows().at(1).toObject().value("project_id").toString(), QString("quran"));
        QCOMPARE(rpcFixture("goals_history").value("result").toArray().size(), 2);
        QCOMPARE(rpcFixture("status_goals").value("result").toObject().value("goals").toArray().size(), 6);
    }
    void goalRequestsFollowCanonicalFixtures() {
        QTemporaryDir dir; FakeDaemon daemon(dir.filePath("salah.sock")); if (!daemon.ok()) QSKIP("AF_UNIX unavailable in sandbox");
        auto state = goalsState();
        daemon.setHandler(trackingHandler(state));
        Backend backend(nullptr, QString(), 3000, daemon_path(dir));
        QSignalSpy finished(&backend, &Backend::goalWriteFinished);
        backend.reload();
        waitForBackendIdle(backend);
        backend.loadGoals();
        QTRY_COMPARE_WITH_TIMEOUT(backend.goals().size(), 6, 3000);
        QVERIFY(lastRequest(daemon, "goals.list").value("params").toObject().isEmpty());

        const int listsBefore = requestCount(daemon, "goals.list");
        // A goal lives in a horizon: none never leaves, nor an unknown kind.
        backend.addGoal({{"period", "day"}, {"target", 45}, {"project_id", "quran"}});
        backend.addGoal({{"horizon_id", "h1"}, {"period", "day"}, {"target", 45}, {"kind", "hobby"}});
        QCOMPARE(requestCount(daemon, "goal.add"), 0);
        QCOMPARE(finished.size(), 2);
        QVERIFY(!finished.at(0).at(0).toBool());
        // Add: a minutes goal for a project sends no metric, direction or kind.
        backend.addGoal({{"horizon_id", "h1"}, {"period", "day"}, {"target", 45}, {"project_id", "quran"}});
        QTRY_VERIFY_WITH_TIMEOUT(!lastRequest(daemon, "goal.add").isEmpty(), 3000);
        QJsonObject params = lastRequest(daemon, "goal.add").value("params").toObject();
        QCOMPARE(params.value("period").toString(), QString("day"));
        QCOMPARE(params.value("target").toDouble(), 45.0);
        QCOMPARE(params.value("project_id").toString(), QString("quran"));
        QCOMPARE(params.value("horizon_id").toString(), QString("h1"));
        QVERIFY(params.contains("op_id") && !params.contains("metric_id") && !params.contains("direction")
                && !params.contains("epic_id") && !params.contains("item_id") && !params.contains("kind"));
        // A metric goal carries its direction; all work has no scope id.
        backend.addGoal({{"horizon_id", "h1"}, {"period", "week"}, {"target", 3.5}, {"metric_id", "distractions"},
                         {"direction", "at_most"}, {"kind", "limit"}});
        QTRY_COMPARE_WITH_TIMEOUT(requestCount(daemon, "goal.add"), 2, 3000);
        params = lastRequest(daemon, "goal.add").value("params").toObject();
        QCOMPARE(params.value("metric_id").toString(), QString("distractions"));
        QCOMPARE(params.value("direction").toString(), QString("at_most"));
        QCOMPARE(params.value("target").toDouble(), 3.5);
        QCOMPARE(params.value("kind").toString(), QString("limit"));
        QVERIFY(!params.contains("project_id") && !params.contains("epic_id") && !params.contains("item_id"));
        backend.addGoal({{"horizon_id", "h1"}, {"period", "day"}, {"target", 20}, {"epic_id", "e-juz"}});
        backend.addGoal({{"horizon_id", "h1"}, {"period", "day"}, {"target", 10}, {"item_id", "dhikr"}});
        QTRY_COMPARE_WITH_TIMEOUT(requestCount(daemon, "goal.add"), 4, 3000);
        QCOMPARE(lastRequest(daemon, "goal.add").value("params").toObject().value("item_id").toString(), QString("dhikr"));
        // Counts and Except lists: include entries (targets or scope entries),
        // an explicit empty exclude is sent as [].
        backend.addGoal({{"horizon_id", "h1"}, {"period", "day"}, {"target", 45},
                         {"include", QVariantList{QVariantMap{{"kind", "project"}, {"id", "quran"}},
                                                  QVariantMap{{"project_id", "study"}}, QVariantMap{{"kind", "routine"}, {"id", "dhikr"}}}},
                         {"exclude", QVariantList{QVariantMap{{"kind", "epic"}, {"id", "e-juz"}}}}});
        QTRY_COMPARE_WITH_TIMEOUT(requestCount(daemon, "goal.add"), 5, 3000);
        params = lastRequest(daemon, "goal.add").value("params").toObject();
        QCOMPARE(params.value("include").toArray(), (QJsonArray{QJsonObject{{"project_id", "quran"}}, QJsonObject{{"project_id", "study"}},
                                                                QJsonObject{{"item_id", "dhikr"}}}));
        QCOMPARE(params.value("exclude").toArray(), (QJsonArray{QJsonObject{{"epic_id", "e-juz"}}}));
        QVERIFY(!params.contains("project_id"));
        // All work except: no include; an omitted exclude is the server's prefill.
        backend.addGoal({{"horizon_id", "h1"}, {"period", "week"}, {"target", 600}, {"include", QVariantList{}},
                         {"exclude", QVariantList{QVariantMap{{"project_id", "study"}}}}});
        backend.addGoal({{"horizon_id", "h1"}, {"period", "week"}, {"target", 600}, {"include", QVariantList{}}});
        QTRY_COMPARE_WITH_TIMEOUT(requestCount(daemon, "goal.add"), 7, 3000);
        params = lastRequest(daemon, "goal.add").value("params").toObject();
        QVERIFY(!params.contains("include") && !params.contains("exclude"));
        QCOMPARE(requestCount(daemon, "goal.add"), 7);

        // Edit and end send the row's version; remove too.
        backend.editGoal("g1", {{"target", 75}});
        QTRY_VERIFY_WITH_TIMEOUT(!lastRequest(daemon, "goal.edit").isEmpty(), 3000);
        params = lastRequest(daemon, "goal.edit").value("params").toObject();
        QCOMPARE(params.value("id").toString(), QString("g1"));
        QCOMPARE(params.value("target").toDouble(), 75.0);
        QVERIFY(!params.contains("floor") && !params.contains("ceiling"));
        QCOMPARE(params.value("expected_version").toInt(), 1);
        QVERIFY(params.contains("op_id"));
        // goal.edit sends the whole tier.
        const int editsBefore = requestCount(daemon, "goal.edit");
        backend.editGoal("g1", {{"floor", 20}, {"target", 55}, {"ceiling", 90}});
        QTRY_COMPARE_WITH_TIMEOUT(requestCount(daemon, "goal.edit"), editsBefore + 1, 3000);
        params = lastRequest(daemon, "goal.edit").value("params").toObject();
        QCOMPARE(params.value("floor").toDouble(), 20.0);
        QCOMPARE(params.value("target").toDouble(), 55.0);
        QCOMPARE(params.value("ceiling").toDouble(), 90.0);
        backend.editGoal("g1", {{"floor", 60}, {"target", 55}});
        backend.editGoal("g1", {{"target", 55}, {"ceiling", 40}});
        // The server judges the tier: both reach it as typed.
        QTRY_COMPARE_WITH_TIMEOUT(requestCount(daemon, "goal.edit"), editsBefore + 3, 3000);
        // A minutes goal may be at_most (no floor is sent) and monthly.
        backend.addGoal({{"horizon_id", "h1"}, {"period", "month"}, {"target", 120}, {"floor", 30}, {"ceiling", 180},
                         {"direction", "at_most"}});
        QTRY_COMPARE_WITH_TIMEOUT(requestCount(daemon, "goal.add"), 8, 3000);
        params = lastRequest(daemon, "goal.add").value("params").toObject();
        QCOMPARE(params.value("period").toString(), QString("month"));
        QCOMPARE(params.value("direction").toString(), QString("at_most"));
        QCOMPARE(params.value("ceiling").toDouble(), 180.0);
        QVERIFY(!params.contains("floor") && !params.contains("metric_id"));
        backend.endGoal("g5");
        QTRY_VERIFY_WITH_TIMEOUT(!lastRequest(daemon, "goal.end").isEmpty(), 3000);
        params = lastRequest(daemon, "goal.end").value("params").toObject();
        QCOMPARE(params.value("id").toString(), QString("g5"));
        QCOMPARE(params.value("expected_version").toInt(), 1);
        backend.removeGoal("g6");
        QTRY_VERIFY_WITH_TIMEOUT(!lastRequest(daemon, "goal.remove").isEmpty(), 3000);
        QCOMPARE(lastRequest(daemon, "goal.remove").value("params").toObject().value("id").toString(), QString("g6"));
        // A kind-only edit sends no tier; "" clears it.
        backend.editGoal("g1", {{"kind", "growth"}});
        backend.editGoal("g1", {{"kind", ""}});
        QTRY_COMPARE_WITH_TIMEOUT(requestCount(daemon, "goal.edit"), editsBefore + 5, 3000);
        params = lastRequest(daemon, "goal.edit").value("params").toObject();
        QVERIFY(params.contains("kind") && params.value("kind").isNull() && !params.contains("target"));
        QTRY_COMPARE_WITH_TIMEOUT(finished.size(), 18, 3000);
        QVERIFY(finished.at(2).at(0).toBool());
        // Every write reloads the list.
        QTRY_VERIFY_WITH_TIMEOUT(requestCount(daemon, "goals.list") > listsBefore, 3000);

        // History of a goal (tiers live in its rows), ending today, at most 730 days.
        backend.loadGoalHistory("g1");
        QTRY_COMPARE_WITH_TIMEOUT(backend.goalHistory().size(), 2, 3000);
        params = lastRequest(daemon, "goals.history").value("params").toObject();
        QCOMPARE(params.value("id").toString(), QString("g1"));
        const QDate from = QDate::fromString(params.value("from").toString(), Qt::ISODate);
        const QDate to = QDate::fromString(params.value("to").toString(), Qt::ISODate);
        QVERIFY(from.isValid() && to.isValid() && from.daysTo(to) < 730 && from.daysTo(to) > 700);
        QCOMPARE(backend.goalHistoryId(), QString("g1"));
        QCOMPARE(backend.goalHistory().first().toMap().value("target").toDouble(), 50.0);
        backend.loadGoalHistory("");
        QVERIFY(backend.goalHistory().isEmpty());

        // A `changed` notification with the goals scope reloads the list.
        const int lists = requestCount(daemon, "goals.list");
        state->goals = QJsonArray{state->goals.first()};
        daemon.notifyChanged(600, {"goals"});
        QTRY_COMPARE_WITH_TIMEOUT(backend.goals().size(), 1, 3000);
        QVERIFY(requestCount(daemon, "goals.list") > lists);
        QVERIFY2(backend.error().isEmpty(), qPrintable(backend.error()));
    }
    void goalWritesUseStdioRpcOffline() {
        QTemporaryDir dir; Backend b(nullptr, fake(dir)); QSignalSpy spy(&b, &Backend::requestFinished);
        b.reload(); QTRY_COMPARE(spy.size(), 4);
        b.addGoal({{"horizon_id", "h1"}, {"period", "week"}, {"target", 120}});
        b.editGoal("g1", {{"target", 90}});
        b.endGoal("g1");
        QTRY_COMPARE_WITH_TIMEOUT(offlineRequests(dir).size(), 3, 3000);
        const auto requests = offlineRequests(dir);
        QCOMPARE(requests[0].value("method").toString(), QString("goal.add"));
        QCOMPARE(requests[1].value("method").toString(), QString("goal.edit"));
        QCOMPARE(requests[2].value("method").toString(), QString("goal.end"));
        QCOMPARE(requests[1].value("params").toObject().value("target").toDouble(), 90.0);
    }
    // Many horizons, each holding its goals: status/day summaries,
    // horizon.list + horizon.get (ended goals too) reads, every horizon write
    // with its params (only changed fields on edit), the Horizons page (cards
    // with their goals and derived projects, delete behind a confirm naming
    // the goal count, Edit with the goal list and an Add goal form whose goal
    // lands in the card's horizon), no project attachment anywhere, the
    // project editor linking to Horizons, and no excuse UI anywhere.
    static QJsonObject mutationOk(const QJsonObject &request) {
        return QJsonObject{{"revision", 7}, {"op_id", request.value("params").toObject().value("op_id")},
                           {"changed", emptyChanged()}};
    }
    static void applyStatusHorizons(TrackingState &state, const QJsonObject &status) {
        for (const char *key : {"horizons", "next_checkpoint", "checkpoints_due", "day_colour", "day_over", "streak"})
            state.status[key] = status.value(key);
    }
    static QJsonObject careerView() {
        return QJsonObject{{"id", "h2"}, {"name", "Career season"}, {"start_day", "2031-05-19"}, {"length_days", 40},
                           {"checkpoint_every", 100}, {"block_days", 100}, {"outcome", QJsonValue::Null}, {"position", 1},
                           {"ended_on", QJsonValue::Null}, {"day", QJsonValue::Null}, {"block", QJsonValue::Null},
                           {"starts_in", 5}, {"ends_on", "2031-06-27"}, {"next_checkpoint", QJsonValue::Null},
                           {"checkpoints_due", 0}, {"version", 1}, {"created_at", "2031-05-14T04:30:00Z"},
                           {"updated_at", "2031-05-14T04:30:00Z"}, {"deleted_at", QJsonValue::Null}, {"goal_count", 2},
                           {"projects", QJsonArray{QJsonObject{{"id", "quran"}, {"name", "Quran"}, {"color", "#4c8bf5"},
                                                               {"via_goal_ids", QJsonArray{"cg1"}}},
                                                   QJsonObject{{"id", "study"}, {"name", "Study"}, {"color", "#9b59b6"},
                                                               {"via_goal_ids", QJsonArray{"cg1"}}}}}};
    }
    // A goal left with empty Counts (`needs_counts`, scope `none`).
    static QJsonObject emptyCountsGoal(QJsonObject goal) {
        QJsonObject scope = goal.value("scope").toObject();
        scope["all_work"] = false;
        scope["none"] = true;
        goal["scope"] = scope;
        goal["needs_counts"] = true;
        goal["counts_text"] = "Nothing yet (choose its Counts)";
        return goal;
    }
    // A GoalView in Career season: what it counts, its id and when it ended.
    static QJsonObject careerGoal(const QJsonObject &base, const QString &id, const QJsonArray &include,
                                  const QJsonValue &endsOn) {
        QJsonObject goal = base;
        goal["id"] = id;
        goal["horizon_id"] = "h2";
        goal["horizon_name"] = "Career season";
        goal["kind"] = QJsonValue::Null;
        goal["ends_on"] = endsOn;
        goal["scope"] = QJsonObject{{"include", include}, {"exclude", QJsonArray{}}, {"all_work", include.isEmpty()},
                                    {"shared", include.size() > 1}};
        // The server's Counts text for that scope.
        QStringList labels;
        for (const QJsonValue &entry : include) labels << entry.toObject().value("label").toString();
        goal["counts_text"] = labels.isEmpty() ? QString("All work") : "Counts: " + labels.join(" + ");
        return goal;
    }
    static QStringList shownTexts(QQuickWindow *window) {
        QStringList texts;
        for (QQuickItem *item : quickDescendants(window->contentItem()))
            if (item->isVisible() && !item->property("text").toString().isEmpty()) texts << item->property("text").toString();
        return texts;
    }
    // No horizon/project attachment wording is on screen (resources attached
    // to a task are another feature and never shown on these pages).
    static QString attachmentWording(QQuickWindow *window) {
        static const QRegularExpression words("attach|membership|\\bjoin(ed)?\\b", QRegularExpression::CaseInsensitiveOption);
        for (const QString &text : shownTexts(window))
            if (words.match(text).hasMatch()) return text;
        return {};
    }
    void horizonsHoldGoalsAndDailySurfaces() {
        QTemporaryDir dir; FakeDaemon daemon(daemon_path(dir)); if (!daemon.ok()) QSKIP("AF_UNIX unavailable in sandbox");
        auto state = goalsState();
        applyStatusHorizons(*state, rpcFixture("status_horizon").value("result").toObject());
        state->day["horizon"] = QJsonObject{
            {"horizons", QJsonArray{QJsonObject{{"id", "<id:1>"}, {"name", "Quran"}, {"day", 14}, {"block", 1},
                                                {"starts_in", QJsonValue::Null}, {"length_days", 250}},
                                    QJsonObject{{"id", "h2"}, {"name", "Career season"}, {"day", QJsonValue::Null},
                                                {"block", QJsonValue::Null}, {"starts_in", 5}, {"length_days", 40}}}},
            {"colour", "yellow"}, {"over", false}, {"streak", 14}};
        const QJsonObject quranDetail = rpcFixture("horizon_get").value("result").toObject();
        const QJsonObject quranView = quranDetail.value("horizon").toObject();
        const QJsonObject quranGoal = quranDetail.value("goals").toArray().first().toObject();
        const QJsonArray careerGoals{
            careerGoal(quranGoal, "cg1", QJsonArray{QJsonObject{{"kind", "project"}, {"id", "quran"}, {"label", "Quran"}, {"project_id", "quran"}},
                                                    QJsonObject{{"kind", "project"}, {"id", "study"}, {"label", "Study"}, {"project_id", "study"}}},
                       QJsonValue::Null),
            careerGoal(quranGoal, "cg2", QJsonArray{}, "2031-05-10"), emptyCountsGoal(careerGoal(quranGoal, "cg3", QJsonArray{}, QJsonValue::Null))};
        const QJsonArray colours = rpcFixture("horizon_colours").value("result").toArray();
        const auto tracking = trackingHandler(state);
        bool careerEnded = false;
        bool quranDue = false;
        bool quranFinal = false;
        const auto quran = [&] {
            QJsonObject view = quranView;
            view["checkpoints_due"] = quranDue ? 1 : 0;
            view["final_review_due"] = quranFinal;
            return view;
        };
        const auto career = [&] {
            QJsonObject view = careerView();
            if (careerEnded) view["ended_on"] = "2031-05-30";
            return view;
        };
        daemon.setHandler([&](const QJsonObject &request, QLocalSocket *socket, FakeDaemon *server) {
            const QString method = request.value("method").toString();
            const QJsonObject params = request.value("params").toObject();
            if (method == "horizon.list") server->respond(socket, request, QJsonArray{quran(), career()});
            else if (method == "horizon.get")
                server->respond(socket, request, params.value("id").toString() == "h2"
                    ? QJsonObject{{"horizon", career()}, {"checkpoints", QJsonArray{}}, {"due", QJsonArray{}}, {"goals", careerGoals}}
                    : quranDetail);
            else if (method == "horizon.colours") server->respond(socket, request, colours);
            else if (method == "horizon.project_remove" && params.value("preview").toBool()) {
                // Quran: no goal counts it; Study: cg1 counts it (and, for
                // the test, is left empty).
                const bool counted = params.value("project_id").toString() == "study";
                server->respond(socket, request, QJsonObject{
                    {"horizon_id", params.value("horizon_id")},
                    {"project", QJsonObject{{"id", params.value("project_id")}, {"name", counted ? "Study" : "Quran"}, {"color", "#9b59b6"}}},
                    {"goals", counted ? QJsonArray{careerGoals.at(0)} : QJsonArray{}},
                    {"left_empty", counted ? QJsonArray{"cg1"} : QJsonArray{}}});
            }
            else if (method.startsWith("horizon.")) server->respond(socket, request, mutationOk(request));
            else tracking(request, socket, server);
        });
        Backend backend(nullptr, fake(dir), 3000, daemon_path(dir));
        backend.reload();
        waitForBackendIdle(backend);
        QCOMPARE(backend.statusHorizon().value("horizons").toList().size(), 2);
        QCOMPARE(backend.statusHorizon().value("next_checkpoint").toMap().value("horizon_name").toString(), QString("Quran"));
        QCOMPARE(backend.dayHorizon().value("horizons").toList().size(), 2);
        QCOMPARE(backend.dayHorizon().value("colour").toString(), QString("yellow"));

        backend.loadHorizons();
        QTRY_COMPARE(backend.horizons().size(), 2);
        QTRY_COMPARE(backend.horizonDetails().size(), 2);
        QCOMPARE(lastRequest(daemon, "horizon.list").value("params").toObject(), (QJsonObject{{"include_ended", true}}));
        const QJsonObject getParams = lastRequest(daemon, "horizon.get").value("params").toObject();
        QCOMPARE(getParams.value("include_ended").toBool(), true);
        QVERIFY(!getParams.contains("include_left"));
        QCOMPARE(backend.horizonDetails().value("h2").toMap().value("goals").toList().size(), 3);
        backend.loadDayColours("2031-04-28", "2031-06-08");
        QTRY_COMPARE(backend.dayColours().size(), 5);

        QSignalSpy writes(&backend, &Backend::horizonWriteFinished);
        // Add: every field; open-ended sends no length; invalid fields never leave.
        backend.addHorizon({{"name", "  Quran   1000 "}, {"start_day", "2031-06-01"}, {"length_days", "1000"},
                            {"checkpoint_every", ""}, {"block_days", "50"}, {"outcome", " Read  fluently "}});
        QTRY_COMPARE(requestCount(daemon, "horizon.add"), 1);
        QJsonObject params = lastRequest(daemon, "horizon.add").value("params").toObject();
        QCOMPARE(params.value("name").toString(), QString("Quran 1000"));
        QCOMPARE(params.value("start_day").toString(), QString("2031-06-01"));
        QCOMPARE(params.value("length_days").toInt(), 1000);
        QCOMPARE(params.value("block_days").toInt(), 50);
        QCOMPARE(params.value("outcome").toString(), QString("Read fluently"));
        QVERIFY(params.contains("op_id") && !params.contains("checkpoint_every") && !params.contains("id"));
        backend.addHorizon({{"name", "Health"}, {"start_day", "2031-06-01"}, {"open", true}, {"checkpoint_every", "30"}});
        QTRY_COMPARE(requestCount(daemon, "horizon.add"), 2);
        params = lastRequest(daemon, "horizon.add").value("params").toObject();
        QVERIFY(!params.contains("length_days") && !params.contains("outcome"));
        QCOMPARE(params.value("checkpoint_every").toInt(), 30);
        backend.addHorizon({{"name", " "}, {"start_day", "2031-06-01"}, {"length_days", "10"}});
        backend.addHorizon({{"name", "A"}, {"start_day", "2031-6-1"}, {"length_days", "10"}});
        backend.addHorizon({{"name", "A"}, {"start_day", "2031-06-01"}, {"length_days", "0"}});
        backend.addHorizon({{"name", "A"}, {"start_day", "2031-06-01"}, {"length_days", "10"}, {"checkpoint_every", "3"}});
        backend.addHorizon({{"name", "A"}, {"start_day", "2031-06-01"}, {"length_days", "10"}, {"block_days", "400"}});
        QCOMPARE(requestCount(daemon, "horizon.add"), 2);
        QCOMPARE(writes.last().at(1).toBool(), false);
        // Edit sends only what changed, with the version; open-ended is null.
        backend.editHorizon("<id:1>", {{"name", "Quran"}, {"start_day", "2031-05-01"}, {"open", true},
                                       {"checkpoint_every", "50"}, {"outcome", ""}, {"block_days", "100"}});
        QTRY_COMPARE(requestCount(daemon, "horizon.edit"), 1);
        params = lastRequest(daemon, "horizon.edit").value("params").toObject();
        QCOMPARE(params.value("id").toString(), QString("<id:1>"));
        QCOMPARE(params.value("expected_version").toInt(), 3);   // horizon_get's version (v12 fixture)
        QVERIFY(params.contains("length_days") && params.value("length_days").isNull());
        QCOMPARE(params.value("checkpoint_every").toInt(), 50);
        for (const char *unchanged : {"name", "start_day", "outcome", "block_days", "ended_on"})
            QVERIFY2(!params.contains(unchanged), unchanged);
        const int writesBefore = writes.size();
        backend.editHorizon("<id:1>", {{"name", "Quran"}, {"length_days", "250"}});
        QCOMPARE(writes.size(), writesBefore + 1);
        QCOMPARE(writes.last().at(1).toBool(), true);
        QCOMPARE(requestCount(daemon, "horizon.edit"), 1);
        // Move: ONE horizon.reorder with the whole shown order, no per-horizon edits.
        backend.moveHorizon("h2", -1);
        QTRY_COMPARE(requestCount(daemon, "horizon.reorder"), 1);
        const QJsonObject reorder = lastRequest(daemon, "horizon.reorder").value("params").toObject();
        QCOMPARE(reorder.value("ids").toArray(), (QJsonArray{"h2", "<id:1>"}));
        QVERIFY(reorder.contains("op_id") && !reorder.contains("position"));
        QCOMPARE(requestCount(daemon, "horizon.edit"), 1);
        backend.moveHorizon("h2", 1 - 10);
        QCOMPARE(requestCount(daemon, "horizon.reorder"), 1);
        // End (default yesterday), remove.
        backend.endHorizon("<id:1>", "May 3");
        backend.endHorizon("<id:1>");
        QTRY_COMPARE(requestCount(daemon, "horizon.end"), 1);
        params = lastRequest(daemon, "horizon.end").value("params").toObject();
        QCOMPARE(params.value("expected_version").toInt(), 3);
        QVERIFY(!params.contains("ended_on"));
        backend.removeHorizon("h2");
        QTRY_COMPARE(requestCount(daemon, "horizon.remove"), 1);
        QCOMPARE(lastRequest(daemon, "horizon.remove").value("params").toObject().value("id").toString(), QString("h2"));
        QCOMPARE(lastRequest(daemon, "horizon.remove").value("params").toObject().value("expected_version").toInt(), 1);
        // The goals and horizon scopes refresh the cards; excuse and attachment methods are gone.
        waitForBackendIdle(backend);
        int lists = requestCount(daemon, "horizon.list");
        const int reads = requestCount(daemon, "horizon.colours");
        daemon.notifyChanged(901, {"horizon"});
        QTRY_VERIFY(requestCount(daemon, "horizon.list") > lists);
        QTRY_VERIFY(requestCount(daemon, "horizon.colours") > reads);
        waitForBackendIdle(backend);
        lists = requestCount(daemon, "horizon.list");
        daemon.notifyChanged(902, {"goals"});
        QTRY_VERIFY(requestCount(daemon, "horizon.list") > lists);
        waitForBackendIdle(backend);

        Theme theme(dir.path());
        QQmlEngine engine;
        engine.rootContext()->setContextProperty("backend", &backend);
        engine.rootContext()->setContextProperty("theme", &theme);
        QQmlComponent component(&engine, QUrl("qrc:/qml/Main.qml"));
        QScopedPointer<QObject> root(component.create());
        QVERIFY2(root, qPrintable(component.errorString()));
        auto *window = qobject_cast<QQuickWindow *>(root.data());
        window->resize(1440, 1200);
        window->show();
        // Today: each horizon's Day N, colour, streak; no excuse anywhere.
        QTRY_VERIFY(firstShown(window, "horizonDayCard"));
        QTRY_VERIFY(hasVisualText(window, "Day 14 / 250"));
        QVERIFY(hasVisualText(window, "starts in 5 d"));
        QVERIFY(hasVisualText(window, "Streak 14 days"));
        QTRY_VERIFY(firstShown(window, "calendarDayMark_2031-05-12"));
        for (const char *gone : {"horizonExcuse", "horizonUnexcuse", "horizonExcuseNote", "horizonReason_sick",
                                 "horizonSettingsCard"})
            QVERIFY2(visualNamed(window, gone).isEmpty(), gone);
        QVERIFY(firstShown(window, "horizonsSidebarItem"));
        QVERIFY(firstShown(window, "reportsSidebarItem"));
        QVERIFY(!firstShown(window, "checkpointSidebarItem"));
        // The Goals page is gone: its name opens Horizons, and no sidebar entry duplicates it.
        QVERIFY(visualNamed(window, "goalsSidebarItem").isEmpty());
        QVERIFY(!findByName(root.data(), "goalsPage"));
        QVERIFY(QMetaObject::invokeMethod(root.data(), "showPage", Q_ARG(QVariant, QVariant("goals"))));
        QCOMPARE(root->property("page").toInt(), 12);

        // The Horizons page, master / detail (item 14): the list on the left
        // (name, Day N / length, today's colour dot), the selected horizon on
        // the right (the first by default).
        QVERIFY(QMetaObject::invokeMethod(root.data(), "showPage", Q_ARG(QVariant, QVariant("horizons"))));
        QCOMPARE(root->property("page").toInt(), 12);
        QObject *horizonsPage = findByName(root.data(), "horizonsPage");
        QTRY_VERIFY(firstShown(window, "horizonListItem_<id:1>"));
        QVERIFY(firstShown(window, "horizonListItem_h2"));
        QVERIFY(firstShown(window, "horizonListDot_<id:1>"));
        QCOMPARE(firstShown(window, "horizonListDay_<id:1>")->property("text").toString(), QString("Day 14 / 250"));
        QVERIFY(firstShown(window, "horizonListDay_h2")->property("text").toString().startsWith("Starts in 5 d"));
        QTRY_VERIFY(firstShown(window, "horizonDetail_<id:1>"));
        QVERIFY(!firstShown(window, "horizonDetail_h2"));
        QCOMPARE(firstShown(window, "horizonDay_<id:1>")->property("text").toString(), QString("Day 14 / 250  ·  Block 1"));
        QVERIFY(firstShown(window, "horizonProgress_<id:1>"));
        QTRY_VERIFY(firstShown(window, "goalMeter_<id:2>"));
        QCOMPARE(firstShown(window, "horizonProjectChip_<id:1>_<id:3>")->property("text").toString(), QString("Quran"));
        QTRY_VERIFY(firstShown(window, "horizonRecentChart_<id:1>"));
        QCOMPARE(lastRequest(daemon, "report.series").value("params").toObject().value("horizon_id").toString(), QString("<id:1>"));
        QCOMPARE(lastRequest(daemon, "report.series").value("params").toObject().value("interval").toString(), QString("day"));
        QVERIFY(firstShown(window, "horizonOpenReport_<id:1>"));
        // Selecting another horizon shows it; the choice is kept while the app runs.
        QVERIFY(QMetaObject::invokeMethod(firstShown(window, "horizonListItem_h2"), "choose"));
        QTRY_VERIFY(firstShown(window, "horizonDetail_h2"));
        QVERIFY(!firstShown(window, "horizonDetail_<id:1>"));
        QVERIFY(firstShown(window, "horizonDay_h2")->property("text").toString().startsWith("Starts in 5 d"));
        QTRY_VERIFY(firstShown(window, "goalMeter_cg1"));
        QVERIFY(!firstShown(window, "goalMeter_cg2"));   // ended: only in Edit
        QVERIFY(firstShown(window, "goalMeter_cg3"));
        QCOMPARE(firstShown(window, "horizonGoalsTitle_h2")->property("text").toString(), QString("2 goals  ·  click one for its trend"));
        QVERIFY(firstShown(window, "horizonGoalNeedsCounts_cg3"));   // empty Counts are flagged
        QVERIFY(!firstShown(window, "horizonGoalNeedsCounts_cg1"));
        QCOMPARE(findChildShown(firstShown(window, "goalMeter_cg3"), "goalMeterTitle")->property("text").toString(),
                 QString("Nothing yet (choose its Counts)"));
        QVERIFY(QMetaObject::invokeMethod(root.data(), "showPage", Q_ARG(QVariant, QVariant("today"))));
        QVERIFY(QMetaObject::invokeMethod(root.data(), "showPage", Q_ARG(QVariant, QVariant("horizons"))));
        QTRY_VERIFY(firstShown(window, "horizonDetail_h2"));
        QCOMPARE(horizonsPage->property("shownId").toString(), QString("h2"));
        // A goal row opens its trend inline (goals.history as a line chart).
        QVERIFY(!firstShown(window, "goalRow_cg1"));   // view mode: no goal actions
        QVERIFY(QMetaObject::invokeMethod(firstShown(window, "horizonGoal_cg1"), "toggle"));
        QTRY_COMPARE(backend.goalHistoryId(), QString("cg1"));
        QTRY_VERIFY(firstShown(window, "horizonGoalTrend_cg1"));
        QVERIFY(firstShown(window, "horizonGoalTrend_cg1")->property("asLine").toBool());
        QVERIFY(QMetaObject::invokeMethod(firstShown(window, "horizonGoal_cg1"), "toggle"));
        QTRY_VERIFY(!firstShown(window, "horizonGoalTrend_cg1"));
        // Design rules (docs/design.md): in view mode only Edit (small,
        // neutral); reorder, End, Reopen and Delete only in Edit mode; no
        // primary while no checkpoint is due.
        for (const QString &id : {QString("<id:1>"), QString("h2")}) {
            QVERIFY(QMetaObject::invokeMethod(firstShown(window, "horizonListItem_" + id), "choose"));
            QTRY_VERIFY(firstShown(window, "horizonDetail_" + id));
            QCOMPARE(firstShown(window, "horizonEdit_" + id)->property("role").toString(), QString("neutral"));
            QVERIFY(firstShown(window, "horizonEdit_" + id)->property("compact").toBool());
            for (const char *gone : {"horizonReport_", "horizonBlockReport_", "horizonUp_", "horizonDown_", "horizonEnd_",
                                     "horizonReopen_", "horizonDelete_", "horizonReview_"})
                QVERIFY2(!firstShown(window, gone + id), qPrintable(gone + id));
            QCOMPARE(shownWithRole(firstShown(window, "horizonDetailPane"), "primary"), 0);
        }
        // Edit replaces the detail with one form: the fields, Projects,
        // Goals, then Delete and End bottom left, Cancel and Save (the one
        // primary) bottom right.
        QVERIFY(QMetaObject::invokeMethod(firstShown(window, "horizonListItem_<id:1>"), "choose"));
        QTRY_VERIFY(firstShown(window, "horizonDetail_<id:1>"));
        QVERIFY(QMetaObject::invokeMethod(firstShown(window, "horizonEdit_<id:1>"), "clicked"));
        QTRY_VERIFY(firstShown(window, "horizonEditor_<id:1>"));
        QVERIFY(!firstShown(window, "horizonDetail_<id:1>"));
        QVERIFY(firstShown(window, "horizonEnd_<id:1>"));
        QVERIFY(firstShown(window, "horizonDown_<id:1>"));
        QVERIFY(!firstShown(window, "horizonUp_<id:1>")->property("enabled").toBool());
        QCOMPARE(firstShown(window, "horizonEnd_<id:1>")->property("role").toString(), QString("neutral"));
        QCOMPARE(firstShown(window, "horizonDelete_<id:1>")->property("role").toString(), QString("destructive"));
        QCOMPARE(shownWithRole(firstShown(window, "horizonDetailPane"), "primary"), 1);
        QCOMPARE(findChildShown(firstShown(window, "horizonEditor_<id:1>"), "horizonFormSave")->property("role").toString(), QString("primary"));
        {
            QObject *editorItem = firstShown(window, "horizonEditor_<id:1>");
            auto pos = [&](const QString &name) {
                auto *item = qobject_cast<QQuickItem *>(findChildShown(editorItem, name));
                return item ? item->mapToScene(QPointF(0, 0)) : QPointF(-1, -1);
            };
            const QPointF del = pos("horizonDelete_<id:1>"), end = pos("horizonEnd_<id:1>"), cancel = pos("horizonFormCancel"),
                          save = pos("horizonFormSave"), projects = pos("horizonProjectsEditor_<id:1>"), goals = pos("horizonEditGoals_<id:1>"),
                          name = pos("horizonFormName");
            QVERIFY(del.x() >= 0 && del.x() < end.x() && end.x() < cancel.x() && cancel.x() < save.x());
            QVERIFY(name.y() < projects.y() && projects.y() < goals.y() && goals.y() < save.y());
            QCOMPARE(del.y(), save.y());
        }
        QVERIFY(QMetaObject::invokeMethod(firstShown(window, "horizonFormCancel"), "clicked"));
        QTRY_VERIFY(firstShown(window, "horizonDetail_<id:1>"));
        QVERIFY(!firstShown(window, "horizonEnd_<id:1>"));
        QVERIFY(QMetaObject::invokeMethod(firstShown(window, "horizonListItem_h2"), "choose"));
        QTRY_VERIFY(firstShown(window, "horizonEdit_h2"));
        QVERIFY(QMetaObject::invokeMethod(firstShown(window, "horizonEdit_h2"), "clicked"));
        QTRY_VERIFY(firstShown(window, "horizonEditor_h2"));
        QVERIFY(!firstShown(window, "horizonEnd_h2"));   // not begun: nothing to end
        QVERIFY(firstShown(window, "horizonUp_h2")->property("enabled").toBool());
        // Delete asks first and names how many goals go with it.
        const int removes = requestCount(daemon, "horizon.remove");
        QVERIFY(!firstShown(window, "horizonDeleteDialog_h2Confirm"));
        QVERIFY(QMetaObject::invokeMethod(firstShown(window, "horizonDelete_h2"), "clicked"));
        QTRY_VERIFY(firstShown(window, "horizonDeleteDialog_h2Confirm"));
        QCOMPARE(firstShown(window, "horizonDeleteDialog_h2Confirm")->property("role").toString(), QString("destructive"));
        QVERIFY(hasVisualText(window, "This deletes the horizon, its 2 goals and its checkpoint reviews. Sessions, projects and tasks are never touched."));
        QVERIFY(QMetaObject::invokeMethod(firstShown(window, "horizonDeleteDialog_h2Cancel"), "clicked"));
        QTRY_VERIFY(!firstShown(window, "horizonDeleteDialog_h2Confirm"));
        QCOMPARE(requestCount(daemon, "horizon.remove"), removes);
        QVERIFY(QMetaObject::invokeMethod(firstShown(window, "horizonDelete_h2"), "clicked"));
        QTRY_VERIFY(firstShown(window, "horizonDeleteDialog_h2Confirm"));
        QVERIFY(QMetaObject::invokeMethod(firstShown(window, "horizonDeleteDialog_h2Confirm"), "clicked"));
        QTRY_COMPARE(requestCount(daemon, "horizon.remove"), removes + 1);
        QTRY_VERIFY(!firstShown(window, "horizonEditor_h2"));   // deleted: back to the detail
        // End says its goals end too.
        QVERIFY(QMetaObject::invokeMethod(firstShown(window, "horizonListItem_<id:1>"), "choose"));
        QTRY_VERIFY(firstShown(window, "horizonEdit_<id:1>"));
        QVERIFY(QMetaObject::invokeMethod(firstShown(window, "horizonEdit_<id:1>"), "clicked"));
        QTRY_VERIFY(firstShown(window, "horizonEnd_<id:1>"));
        QVERIFY(QMetaObject::invokeMethod(firstShown(window, "horizonDelete_<id:1>"), "clicked"));
        QTRY_VERIFY(hasVisualText(window, "This deletes the horizon, its 1 goal and its checkpoint reviews. Sessions, projects and tasks are never touched."));
        QVERIFY(QMetaObject::invokeMethod(firstShown(window, "horizonDeleteDialog_<id:1>Cancel"), "clicked"));
        QVERIFY(QMetaObject::invokeMethod(firstShown(window, "horizonEnd_<id:1>"), "clicked"));
        QTRY_VERIFY(firstShown(window, "horizonEndDialog_<id:1>Confirm"));
        QVERIFY(hasVisualText(window, "Yesterday becomes its last day and its goals end with it. Its reports, reviews and goal history stay; Reopen runs the horizon again, but its goals stay ended."));
        QVERIFY(QMetaObject::invokeMethod(firstShown(window, "horizonEndDialog_<id:1>Cancel"), "clicked"));
        QTRY_VERIFY(!firstShown(window, "horizonEndDialog_<id:1>Confirm"));
        // Esc closes the form.
        QVERIFY(QMetaObject::invokeMethod(root.data(), "closeTopOverlay"));
        QTRY_VERIFY(!firstShown(window, "horizonEnd_<id:1>"));
        QVERIFY(firstShown(window, "horizonDetail_<id:1>"));
        // "Open report →" opens its report.
        QVERIFY(QMetaObject::invokeMethod(firstShown(window, "horizonOpenReport_<id:1>"), "clicked"));
        QTRY_COMPARE(root->property("page").toInt(), 10);
        QCOMPARE(findByName(root.data(), "reportsPage")->property("openId").toString(), QString("<id:1>"));
        QMetaObject::invokeMethod(findByName(root.data(), "reportsPage"), "closeHorizon");
        QVERIFY(QMetaObject::invokeMethod(root.data(), "showPage", Q_ARG(QVariant, QVariant("horizons"))));
        QTRY_VERIFY(firstShown(window, "horizonDetail_<id:1>"));
        // A due checkpoint: "Review checkpoint" is the detail's one primary.
        quranDue = true;
        backend.loadHorizons();
        QTRY_VERIFY(firstShown(window, "horizonReview_<id:1>"));
        QCOMPARE(firstShown(window, "horizonReview_<id:1>")->property("role").toString(), QString("primary"));
        QCOMPARE(shownWithRole(firstShown(window, "horizonDetailPane"), "primary"), 1);
        {
            auto *review = qobject_cast<QQuickItem *>(firstShown(window, "horizonReview_<id:1>"));
            QTest::mouseClick(window, Qt::LeftButton, {}, review->mapToScene(QPointF(review->width() / 2, review->height() / 2)).toPoint());
        }
        QTRY_COMPARE(root->property("page").toInt(), 11);
        QVERIFY(QMetaObject::invokeMethod(root.data(), "showPage", Q_ARG(QVariant, QVariant("horizons"))));
        quranDue = false;
        backend.loadHorizons();
        QTRY_VERIFY(!firstShown(window, "horizonReview_<id:1>"));
        // A fixed horizon past its last day: the server's final_review_due adds the hint
        // next to Day N / L and keeps the one "Review checkpoint" primary visible.
        quranFinal = true;
        backend.loadHorizons();
        QTRY_COMPARE(firstShown(window, "horizonListDay_<id:1>")->property("text").toString(),
                     QString("Day 14 / 250  ·  final review due"));
        QVERIFY(firstShown(window, "horizonReview_<id:1>"));
        QCOMPARE(shownWithRole(firstShown(window, "horizonDetailPane"), "primary"), 1);
        quranFinal = false;
        backend.loadHorizons();
        QTRY_COMPARE(firstShown(window, "horizonListDay_<id:1>")->property("text").toString(), QString("Day 14 / 250"));
        QTRY_VERIFY(!firstShown(window, "horizonReview_<id:1>"));
        QCOMPARE(attachmentWording(window), QString());
        for (const char *gone : {"attachmentLabel_m2", "horizonCandidate_h2_study", "horizonAttachSave_h2",
                                 "horizonProjectsTitle_h2", "horizonShowLeft_h2", "horizonFormName"})
            QVERIFY2(!firstShown(window, gone), gone);

        // Edit h2: its fields, its projects editor and its goals; ended goals folded.
        QVERIFY(QMetaObject::invokeMethod(firstShown(window, "horizonListItem_h2"), "choose"));
        QTRY_VERIFY(firstShown(window, "horizonEdit_h2"));
        QVERIFY(QMetaObject::invokeMethod(firstShown(window, "horizonEdit_h2"), "clicked"));
        QTRY_VERIFY(firstShown(window, "horizonFormName"));
        QCOMPARE(firstShown(window, "horizonFormName")->property("text").toString(), QString("Career season"));
        QTRY_VERIFY(firstShown(window, "goalRow_cg1"));
        QVERIFY(!firstShown(window, "goalRow_cg2"));
        QVERIFY(!firstShown(window, "goalRow_<id:2>"));   // another horizon's goal
        QVERIFY(findChildShown(firstShown(window, "goalRow_cg3"), "goalNeedsCounts"));
        QVERIFY(!findChildShown(firstShown(window, "goalRow_cg1"), "goalNeedsCounts"));
        QVERIFY(QMetaObject::invokeMethod(firstShown(window, "horizonShowEndedGoals_h2"), "clicked"));
        QTRY_VERIFY(firstShown(window, "goalRow_cg2"));
        QVERIFY(!findChildShown(firstShown(window, "goalRow_cg2"), "goalEditButton"));   // ended: history only
        QCOMPARE(attachmentWording(window), QString());
        for (const char *gone : {"horizonCandidate_h2_study", "horizonCandidate_h2_quran", "horizonAttachSave_h2",
                                 "horizonAttachKind_h2_process", "attachmentEdit_m2", "attachmentDetach_m2"})
            QVERIFY2(!firstShown(window, gone), gone);
        // A goal with empty Counts edits with nothing chosen, never All work.
        {
            QObject *emptyRow = firstShown(window, "goalRow_cg3");
            QVERIFY(QMetaObject::invokeMethod(findChildShown(emptyRow, "goalEditButton"), "clicked"));
            QTRY_VERIFY(findChildShown(emptyRow, "goalScopeAllWork"));
            QVERIFY(!findChildShown(emptyRow, "goalScopeAllWork")->property("selected").toBool());
            QVERIFY(findChildShown(emptyRow, "goalScopeHint"));
            QVERIFY(!findChildShown(emptyRow, "goalEditSave")->property("enabled").toBool());
            QVERIFY(QMetaObject::invokeMethod(findChildShown(emptyRow, "goalEditCancel"), "clicked"));
        }
        // Projects: chips with ×, "+ Add project" from the projects not on it.
        QObject *projectsEditor = firstShown(window, "horizonProjectsEditor_h2");
        QVERIFY(projectsEditor);
        QVERIFY(findChildShown(projectsEditor, "horizonProjectChip_h2_quran"));
        QVERIFY(findChildShown(projectsEditor, "horizonProjectChip_h2_study"));
        QVERIFY(QMetaObject::invokeMethod(firstShown(window, "horizonProjectAdd_h2"), "clicked"));
        QTRY_VERIFY(firstShown(window, "horizonProjectOption_h2_fitness"));
        QVERIFY(!firstShown(window, "horizonProjectOption_h2_quran"));    // already on it
        QVERIFY(!firstShown(window, "horizonProjectOption_h2_garden"));   // archived
        QVERIFY(QMetaObject::invokeMethod(firstShown(window, "horizonProjectOption_h2_fitness"), "clicked"));
        QTRY_COMPARE(requestCount(daemon, "horizon.project_add"), 1);
        params = lastRequest(daemon, "horizon.project_add").value("params").toObject();
        QCOMPARE(params.value("horizon_id").toString(), QString("h2"));
        QCOMPARE(params.value("project_id").toString(), QString("fitness"));
        QVERIFY(params.contains("op_id"));
        // × asks for a preview first; a project no goal counts goes at once.
        QVERIFY(QMetaObject::invokeMethod(firstShown(window, "horizonProjectRemove_h2_quran"), "clicked"));
        QTRY_COMPARE(requestCount(daemon, "horizon.project_remove"), 2);
        QVERIFY(!firstShown(window, "horizonProjectRemoveDialog_h2Confirm"));
        {
            QList<QJsonObject> removals;
            for (const QJsonObject &request : daemon.requests)
                if (request.value("method").toString() == "horizon.project_remove") removals << request.value("params").toObject();
            QVERIFY(removals.at(0).value("preview").toBool() && !removals.at(0).contains("op_id"));
            QVERIFY(!removals.at(1).contains("preview") && removals.at(1).contains("op_id"));
            QCOMPARE(removals.at(1).value("project_id").toString(), QString("quran"));
        }
        // A project goals count: a confirm names them and those left empty.
        QVERIFY(QMetaObject::invokeMethod(firstShown(window, "horizonProjectRemove_h2_study"), "clicked"));
        QTRY_VERIFY(firstShown(window, "horizonProjectRemoveDialog_h2Confirm"));
        QCOMPARE(requestCount(daemon, "horizon.project_remove"), 3);
        QCOMPARE(firstShown(window, "horizonProjectRemoveDialog_h2Confirm")->property("role").toString(), QString("destructive"));
        QVERIFY(hasVisualText(window, "Take Study off Career season?"));
        const QStringList removeTexts = shownTexts(window);
        QVERIFY(std::any_of(removeTexts.cbegin(), removeTexts.cend(), [](const QString &text) {
            return text.startsWith("1 goal counts it: “Counts: Quran + Study” (day).")
                && text.contains("“Counts: Quran + Study” (day) is left with no Counts: it counts nothing until you choose its Counts.");
        }));
        QVERIFY(QMetaObject::invokeMethod(firstShown(window, "horizonProjectRemoveDialog_h2Cancel"), "clicked"));
        QTRY_VERIFY(!firstShown(window, "horizonProjectRemoveDialog_h2Confirm"));
        QCOMPARE(requestCount(daemon, "horizon.project_remove"), 3);
        QVERIFY(QMetaObject::invokeMethod(firstShown(window, "horizonProjectRemove_h2_study"), "clicked"));
        QTRY_VERIFY(firstShown(window, "horizonProjectRemoveDialog_h2Confirm"));
        QVERIFY(QMetaObject::invokeMethod(firstShown(window, "horizonProjectRemoveDialog_h2Confirm"), "clicked"));
        QTRY_COMPARE(requestCount(daemon, "horizon.project_remove"), 5);
        QTRY_VERIFY(!firstShown(window, "horizonProjectRemoveDialog_h2Confirm"));
        params = lastRequest(daemon, "horizon.project_remove").value("params").toObject();
        QCOMPARE(params.value("project_id").toString(), QString("study"));
        QVERIFY(!params.contains("preview") && params.contains("op_id"));
        // Add a goal in place: Counts start with the horizon's projects; a
        // kind and a tier; it lands in this horizon.
        QVERIFY(QMetaObject::invokeMethod(firstShown(window, "horizonAddGoal_h2"), "clicked"));
        QTRY_VERIFY(firstShown(window, "horizonGoalForm_h2"));
        QObject *goalForm = firstShown(window, "horizonGoalForm_h2");
        QCOMPARE(goalForm->property("horizonId").toString(), QString("h2"));
        // One accent button in the nested form: Add goal is the primary,
        // Save horizon goes neutral until the goal form closes.
        QCOMPARE(shownWithRole(firstShown(window, "horizonEditor_h2"), "primary"), 1);
        QCOMPARE(findChildShown(goalForm, "goalAddButton")->property("role").toString(), QString("primary"));
        QCOMPARE(findChildShown(firstShown(window, "horizonEditor_h2"), "horizonFormSave")->property("role").toString(), QString("neutral"));
        QTRY_VERIFY(findChildShown(goalForm, "goalScopeOption_include_quran"));
        QVERIFY(findChildShown(goalForm, "goalScopeOption_include_quran")->property("selected").toBool());
        QVERIFY(findChildShown(goalForm, "goalScopeOption_include_study")->property("selected").toBool());
        QVERIFY(!findChildShown(goalForm, "goalScopeOption_include_fitness"));   // not on the horizon: behind Other project…
        QVERIFY(findChildShown(goalForm, "goalScopeOther_include"));
        QVERIFY(QMetaObject::invokeMethod(findChildShown(goalForm, "goalKind_growth"), "clicked"));
        QVERIFY(QMetaObject::invokeMethod(findChildShown(goalForm, "goalPeriod_week"), "clicked"));
        findChildShown(goalForm, "goalNewFloor")->setProperty("text", "120");
        findChildShown(goalForm, "goalNewTarget")->setProperty("text", "300");
        findChildShown(goalForm, "goalNewCeiling")->setProperty("text", "600");
        const int adds = requestCount(daemon, "goal.add");
        QVERIFY(QMetaObject::invokeMethod(findChildShown(goalForm, "goalAddButton"), "clicked"));
        QTRY_COMPARE(requestCount(daemon, "goal.add"), adds + 1);
        params = lastRequest(daemon, "goal.add").value("params").toObject();
        QCOMPARE(params.value("horizon_id").toString(), QString("h2"));
        QCOMPARE(params.value("kind").toString(), QString("growth"));
        QCOMPARE(params.value("period").toString(), QString("week"));
        QCOMPARE(params.value("floor").toDouble(), 120.0);
        QCOMPARE(params.value("target").toDouble(), 300.0);
        QCOMPARE(params.value("ceiling").toDouble(), 600.0);
        QCOMPARE(params.value("include").toArray(),
                 (QJsonArray{QJsonObject{{"project_id", "quran"}}, QJsonObject{{"project_id", "study"}}}));
        QVERIFY(!params.contains("all_work"));
        QCOMPARE(params.value("exclude").toArray(), QJsonArray{});
        QTRY_VERIFY(!firstShown(window, "horizonGoalForm_h2"));   // accepted: the form closes
        QCOMPARE(findChildShown(firstShown(window, "horizonEditor_h2"), "horizonFormSave")->property("role").toString(), QString("primary"));
        // Edit a goal's kind alone: no tier is sent.
        QVERIFY(QMetaObject::invokeMethod(findChildShown(firstShown(window, "goalRow_cg1"), "goalEditButton"), "clicked"));
        QTRY_VERIFY(findChildShown(firstShown(window, "goalRow_cg1"), "goalRowKind_limit"));
        QVERIFY(QMetaObject::invokeMethod(findChildShown(firstShown(window, "goalRow_cg1"), "goalRowKind_limit"), "clicked"));
        const int edits = requestCount(daemon, "goal.edit");
        QVERIFY(QMetaObject::invokeMethod(findChildShown(firstShown(window, "goalRow_cg1"), "goalEditSave"), "clicked"));
        QTRY_COMPARE(requestCount(daemon, "goal.edit"), edits + 1);
        params = lastRequest(daemon, "goal.edit").value("params").toObject();
        QCOMPARE(params.value("id").toString(), QString("cg1"));
        QCOMPARE(params.value("kind").toString(), QString("limit"));
        QCOMPARE(params.value("expected_version").toInt(), 1);
        QVERIFY(!params.contains("target") && !params.contains("include"));
        // History opens from a click on the row; End and Delete only in its Edit form.
        QVERIFY(!findChildShown(firstShown(window, "goalRow_cg1"), "goalHistoryButton"));
        QVERIFY(!findChildShown(firstShown(window, "goalRow_cg1"), "goalEndButton"));
        QVERIFY(!findChildShown(firstShown(window, "goalRow_cg1"), "goalRemoveButton"));
        QCOMPARE(findChildShown(firstShown(window, "goalRow_cg1"), "goalEditButton")->property("role").toString(), QString("neutral"));
        {
            // The long form scrolls: bring the row into view, then click it.
            auto *rowArea = qobject_cast<QQuickItem *>(findChildShown(firstShown(window, "goalRow_cg1"), "goalRowArea"));
            QVERIFY(rowArea);
            QQuickItem *flick = rowArea->parentItem();
            while (flick && !flick->inherits("QQuickFlickable")) flick = flick->parentItem();
            QVERIFY(flick);
            auto *content = flick->property("contentItem").value<QQuickItem *>();
            flick->setProperty("contentY", qMax<qreal>(0, rowArea->mapToItem(content, QPointF(0, 0)).y() - 100));
            QTest::qWait(50);
            QTest::mouseClick(window, Qt::LeftButton, {}, rowArea->mapToScene(QPointF(rowArea->width() * 0.5, 4)).toPoint());
            flick->setProperty("contentY", 0);
        }
        QTRY_COMPARE(backend.goalHistoryId(), QString("cg1"));
        // Cancel leaves the form and closes the history.
        QVERIFY(QMetaObject::invokeMethod(firstShown(window, "horizonFormCancel"), "clicked"));
        QTRY_VERIFY(!firstShown(window, "horizonFormName"));
        QTRY_COMPARE(backend.goalHistoryId(), QString());
        QVERIFY(!firstShown(window, "goalRow_cg1"));
        QVERIFY(firstShown(window, "horizonDetail_h2"));
        // The report page opens on Week the first time; Block is a range there.
        QVERIFY(QMetaObject::invokeMethod(firstShown(window, "horizonDetail_h2"), "openReport"));
        QCOMPARE(root->property("page").toInt(), 10);
        QCOMPARE(findByName(root.data(), "reportsPage")->property("openId").toString(), QString("h2"));
        QTRY_VERIFY(firstShown(window, "horizonReportView"));
        QCOMPARE(firstShown(window, "horizonReportView")->property("range").toString(), QString("week"));
        QVERIFY(QMetaObject::invokeMethod(firstShown(window, "horizonRange_block"), "clicked"));
        QCOMPARE(firstShown(window, "horizonReportView")->property("range").toString(), QString("block"));
        QMetaObject::invokeMethod(findByName(root.data(), "reportsPage"), "closeHorizon");

        // An ended horizon is folded at the bottom of the list and takes no new goal.
        careerEnded = true;
        backend.loadHorizons();
        QMetaObject::invokeMethod(root.data(), "showPage", Q_ARG(QVariant, QVariant("horizons")));
        QTRY_VERIFY(firstShown(window, "horizonsShowEnded"));
        QTRY_VERIFY(firstShown(window, "horizonDetail_h2"));   // still selected: unfolded
        QVERIFY(firstShown(window, "horizonListItem_h2"));
        QVERIFY(!firstShown(window, "horizonReopen_h2"));   // Reopen lives in Edit mode
        QVERIFY(QMetaObject::invokeMethod(firstShown(window, "horizonEdit_h2"), "clicked"));
        QTRY_VERIFY(firstShown(window, "horizonReopen_h2"));
        QCOMPARE(firstShown(window, "horizonReopen_h2")->property("role").toString(), QString("neutral"));
        QVERIFY(!firstShown(window, "horizonEnd_h2"));
        QTRY_VERIFY(firstShown(window, "goalRow_cg1"));
        QVERIFY(!firstShown(window, "horizonAddGoal_h2"));
        QVERIFY(QMetaObject::invokeMethod(firstShown(window, "horizonFormCancel"), "clicked"));
        shotWindow(window, "horizons-master-detail.png");

        // The project editor has no Horizon section; its Goals section opens Horizons.
        QMetaObject::invokeMethod(root.data(), "openSettings", Q_ARG(QVariant, QVariant("projects")));
        QVariant quranRow;
        for (const QVariant &project : backend.projects())
            if (project.toMap().value("id").toString() == "quran") quranRow = project;
        QVERIFY(quranRow.isValid());
        QVERIFY(QMetaObject::invokeMethod(findByName(root.data(), "projectsSettings"), "startEdit", Q_ARG(QVariant, quranRow)));
        QTRY_VERIFY(firstShown(window, "goalOpenHorizons"));
        for (const char *gone : {"projectAttachHorizon", "projectAttachSave", "attachmentLabel_m2", "projectHorizonSection"})
            QVERIFY2(!firstShown(window, gone), gone);
        QCOMPARE(attachmentWording(window), QString());
        QVERIFY(QMetaObject::invokeMethod(firstShown(window, "goalOpenHorizons"), "clicked"));
        QCOMPARE(root->property("page").toInt(), 12);
        for (const char *gone : {"project.join", "project.membership_edit", "project.leave", "project.membership_remove",
                                 "day.excuse", "day.unexcuse", "horizon.set"})
            QCOMPARE(requestCount(daemon, gone), 0);
        QVERIFY2(backend.error().isEmpty(), qPrintable(backend.error()));
    }
    // Reports and the checkpoint review with many horizons: Today's day
    // report for the calendar's day (one block per running horizon), the
    // Reports cards (ended ones folded), a horizon's report page with its
    // Week / Month / All range and the report.series parameters it sends,
    // empty sections as one line, no Day tab; one checkpoint.review per
    // horizon checkpoint with its horizon decision, and past reviews edited
    // and deleted (behind a confirm).
    void horizonReportsAndCheckpointReviewFollowFixtures() {
        QTemporaryDir dir; FakeDaemon daemon(daemon_path(dir)); if (!daemon.ok()) QSKIP("AF_UNIX unavailable in sandbox");
        auto state = goalsState();
        const QJsonObject pending = rpcFixture("checkpoint_pending").value("result").toObject();
        const QJsonObject careerPending = pending.value("horizons").toArray().first().toObject().value("horizon").toObject();
        QJsonObject status = rpcFixture("status_horizon").value("result").toObject();
        QJsonArray views = status.value("horizons").toArray();
        views.append(careerPending);
        status["horizons"] = views;
        status["checkpoints_due"] = 2;
        applyStatusHorizons(*state, status);
        state->day["horizon"] = QJsonObject{{"horizons", QJsonArray{}}, {"colour", "yellow"}, {"over", false}, {"streak", 14}};
        QJsonObject dayReport = rpcFixture("report_day").value("result").toObject();
        {
            // A timed session at 07:00 on the first horizon: Today draws its hours.
            QJsonArray horizons = dayReport.value("horizons").toArray();
            QJsonObject first = horizons.at(0).toObject();
            QJsonArray hours = first.value("by_hour").toArray();
            hours[7] = QJsonObject{{"hour", 7}, {"minutes", 40}};
            first["by_hour"] = hours;
            horizons[0] = first;
            dayReport["horizons"] = horizons;
        }
        const QJsonArray cards = [] {
            QJsonArray rows = rpcFixture("report_horizons").value("result").toArray();
            QJsonObject card = rows.at(1).toObject();
            QJsonObject horizon = card.value("horizon").toObject();
            horizon["final_review_due"] = true;
            card["horizon"] = horizon;
            rows[1] = card;
            return rows;
        }();
        const QJsonObject series = [] {
            QJsonObject out = rpcFixture("report_series_range").value("result").toObject();
            QJsonArray days = out.value("days").toArray();
            QJsonObject first = days.at(0).toObject();
            first["running"] = false;
            days[0] = first;
            out["days"] = days;
            return out;
        }();
        // A range with nothing in it: every section says so in one line.
        QJsonObject emptySeries = series;
        for (const char *key : {"goals", "days", "tests", "checkpoints"}) emptySeries[key] = QJsonArray{};
        QJsonArray zeroHours, zeroPeriods;
        for (int hour = 0; hour < 24; ++hour) zeroHours.append(QJsonObject{{"hour", hour}, {"minutes", 0}});
        for (const QJsonValue &period : series.value("periods").toArray()) {
            QJsonObject row = period.toObject();
            row["minutes"] = 0;
            row["floor"] = QJsonValue::Null;
            row["target"] = QJsonValue::Null;
            row["colour"] = QJsonValue::Null;
            zeroPeriods.append(row);
        }
        emptySeries["by_hour"] = zeroHours;
        emptySeries["periods"] = zeroPeriods;
        emptySeries["minutes"] = 0;
        // A single day (Day range): its sessions, each goal's period of that day.
        QJsonObject daySeries = series;
        daySeries["sessions"] = QJsonArray{
            QJsonObject{{"id", "s-timed"}, {"start", "07:00"}, {"minutes", 40}, {"note", "Juz 3 review"},
                        {"project", QJsonObject{{"id", "q"}, {"name", "Quran"}, {"color", "#4c8bf5"}}},
                        {"item", QJsonObject{{"id", "i1"}, {"title", "Memorise"}}}, {"epic_name", QJsonValue::Null}},
            QJsonObject{{"id", "s-log"}, {"start", QJsonValue::Null}, {"minutes", 120}, {"note", QJsonValue::Null},
                        {"project", QJsonObject{{"id", "q"}, {"name", "Quran"}, {"color", "#4c8bf5"}}},
                        {"item", QJsonValue::Null}, {"epic_name", QJsonValue::Null}}};
        // The fake server resolves a range as the real one would for this
        // horizon (Day 1 2031-05-01, today 2031-05-14, 100-day blocks): the
        // app only draws what it sends back.
        const auto span = [](const QString &from, const QString &to) -> QJsonValue {
            return from.isEmpty() ? QJsonValue(QJsonValue::Null) : QJsonValue(QJsonObject{{"from", from}, {"to", to}});
        };
        const auto seriesFor = [&](const QJsonObject &asked) -> QJsonObject {
            const QString kind = asked.value("range").toString();
            const QString anchor = asked.value("anchor").toString();
            const QString showBy = asked.value("show_by").toString();
            if (!asked.contains("range")) {   // a selected bar's raw day read
                return asked.value("from") == asked.value("to") ? daySeries : series;
            }
            QJsonObject out = series;
            QJsonObject range{{"kind", kind}, {"show_by", showBy}};
            if (kind == "day") {
                const QString day = anchor.isEmpty() ? "2031-05-14" : anchor;
                out = daySeries;
                range = QJsonObject{{"kind", kind}, {"from", day}, {"to", day}, {"label", "Day " + day},
                                    {"prev", day == "2031-05-01" ? QJsonValue(QJsonValue::Null) : span("2031-05-13", "2031-05-13")},
                                    {"next", day == "2031-05-14" ? QJsonValue(QJsonValue::Null) : span("2031-05-14", "2031-05-14")},
                                    {"show_by", "hour"}, {"allowed_show_by", QJsonArray{"hour"}}};
            } else if (kind == "week") {
                if (anchor == "2031-05-05") {
                    out = emptySeries;
                    range = QJsonObject{{"kind", kind}, {"from", "2031-05-05"}, {"to", "2031-05-11"}, {"label", "5–11 May 2031"},
                                        {"prev", span("2031-05-01", "2031-05-04")}, {"next", span("2031-05-12", "2031-05-18")},
                                        {"show_by", "day"}, {"allowed_show_by", QJsonArray{"day"}}};
                } else {
                    range = series.value("range").toObject();
                }
            } else if (kind == "month") {
                const QString by = showBy.isEmpty() ? "day" : showBy;
                range = QJsonObject{{"kind", kind}, {"from", "2031-05-01"}, {"to", "2031-05-31"}, {"label", "May 2031"},
                                    {"prev", QJsonValue::Null}, {"next", QJsonValue::Null},
                                    {"show_by", by}, {"allowed_show_by", QJsonArray{"day", "week"}}};
                if (by == "week") {
                    // The server's week buckets: labels and partial marks as sent.
                    QJsonArray weeks;
                    for (const auto &[from, to, label, partial] : std::vector<std::tuple<QString, QString, QString, bool>>{
                             {"2031-05-01", "2031-05-04", "1–4 May", true}, {"2031-05-05", "2031-05-11", "5–11 May", false},
                             {"2031-05-12", "2031-05-18", "12–18 May", false}, {"2031-05-19", "2031-05-25", "19–25 May", false},
                             {"2031-05-26", "2031-05-31", "26–31 May", true}}) {
                        const bool future = from > "2031-05-14";
                        weeks.append(QJsonObject{{"from", from}, {"to", to}, {"label", label}, {"partial", partial},
                                                 {"minutes", future ? QJsonValue(QJsonValue::Null) : QJsonValue(70)},
                                                 {"colour", future ? QJsonValue(QJsonValue::Null) : QJsonValue("yellow")},
                                                 {"over", false}, {"floor", 105}, {"target", 420}});
                    }
                    out["periods"] = weeks;
                    out["interval"] = "week";
                    // The day goal summed per week, its state from the server.
                    QJsonArray buckets = out.value("goal_buckets").toArray();
                    QJsonObject dayBuckets = buckets.at(0).toObject();
                    dayBuckets["points"] = QJsonArray{
                        QJsonObject{{"from", "2031-05-12"}, {"to", "2031-05-18"}, {"value", 210}, {"target", 420},
                                    {"floor", 105}, {"ceiling", 1050}, {"state", "yellow"}},
                        QJsonObject{{"from", "2031-05-19"}, {"to", "2031-05-25"}, {"value", QJsonValue::Null},
                                    {"target", 420}, {"floor", 105}, {"ceiling", 1050}, {"state", QJsonValue::Null}}};
                    dayBuckets["label"] = "Counts: Quran (as sent)";
                    buckets[0] = dayBuckets;
                    out["goal_buckets"] = buckets;
                }
            } else if (kind == "block") {
                const QString by = showBy.isEmpty() ? "week" : showBy;
                range = QJsonObject{{"kind", kind}, {"from", "2031-05-01"}, {"to", "2031-08-08"}, {"label", "Block 1: 1 May–8 Aug 2031"},
                                    {"prev", QJsonValue::Null}, {"next", QJsonValue::Null},
                                    {"show_by", by}, {"allowed_show_by", QJsonArray{"day", "week", "month"}}};
            } else if (kind == "all") {
                range = QJsonObject{{"kind", kind}, {"from", "2031-05-01"}, {"to", "2031-05-14"}, {"label", "1–14 May 2031"},
                                    {"prev", QJsonValue::Null}, {"next", QJsonValue::Null},
                                    {"show_by", "day"}, {"allowed_show_by", QJsonArray{"day", "week", "month"}}};
            } else if (kind == "custom") {
                const QString from = asked.value("from").toString("2031-05-01");
                const QString to = asked.value("to").toString("2031-05-14");
                range = QJsonObject{{"kind", kind}, {"from", from}, {"to", to}, {"label", from + " to " + to},
                                    {"prev", from == "2031-05-01" ? QJsonValue(QJsonValue::Null) : span("2031-05-01", "2031-05-04")},
                                    {"next", to == "2031-05-14" ? QJsonValue(QJsonValue::Null) : span("2031-05-11", "2031-05-14")},
                                    {"show_by", "day"}, {"allowed_show_by", QJsonArray{"day", "week", "month"}}};
            }
            out["range"] = range;
            return out;
        };
        const QJsonArray reviews = rpcFixture("checkpoint_reviews").value("result").toArray();
        const QJsonObject saved = rpcFixture("checkpoint_review").value("result").toObject();
        const auto tracking = trackingHandler(state);
        daemon.setHandler([&](const QJsonObject &request, QLocalSocket *socket, FakeDaemon *server) {
            const QString method = request.value("method").toString();
            const QJsonObject asked = request.value("params").toObject();
            if (method == "report.day") {
                QJsonObject day = dayReport;
                if (asked.contains("day")) day["day"] = asked.value("day");
                server->respond(socket, request, day);
            } else if (method == "report.horizons") server->respond(socket, request, cards);
            else if (method == "report.series") server->respond(socket, request, seriesFor(asked));
            else if (method == "checkpoint.pending") server->respond(socket, request, pending);
            else if (method == "checkpoint.reviews") server->respond(socket, request, reviews);
            else if (method == "checkpoint.review" || method == "checkpoint.edit" || method == "checkpoint.remove")
                server->respond(socket, request, saved);
            else if (method == "horizon.list") server->respond(socket, request, views);
            else if (method == "horizon.get") server->respond(socket, request, QJsonObject{{"goals", QJsonArray{}}});
            else if (method == "horizon.colours") server->respond(socket, request, QJsonArray{});
            else tracking(request, socket, server);
        });
        Backend backend(nullptr, fake(dir), 3000, daemon_path(dir));
        backend.reload();
        waitForBackendIdle(backend);
        QCOMPARE(backend.statusHorizon().value("checkpoints_due").toInt(), 2);
        // report.day only (Today's day report): the asked day, nothing for a malformed one.
        backend.loadDayReport();
        QTRY_VERIFY(!backend.dayReport().isEmpty());
        QCOMPARE(lastRequest(daemon, "report.day").value("params").toObject(), QJsonObject{});
        backend.loadDayReport("2031-05-13");
        QTRY_COMPARE(lastRequest(daemon, "report.day").value("params").toObject(), (QJsonObject{{"day", "2031-05-13"}}));
        const int days = requestCount(daemon, "report.day");
        backend.loadDayReport("14 May");
        QCOMPARE(requestCount(daemon, "report.day"), days);
        for (const char *gone : {"report.week", "report.month", "report.block", "report.horizon"})
            QCOMPARE(requestCount(daemon, gone), 0);
        // The cards, ended ones included.
        backend.loadHorizonCards();
        QTRY_COMPARE(backend.horizonCards().size(), 3);
        QCOMPARE(lastRequest(daemon, "report.horizons").value("params").toObject(), (QJsonObject{{"include_ended", true}}));
        // One horizon's series; anything malformed sends nothing.
        const QString quranId = cards.at(1).toObject().value("horizon").toObject().value("id").toString();
        const QString oldId = cards.at(0).toObject().value("horizon").toObject().value("id").toString();
        backend.loadHorizonSeries(quranId, "week");
        QTRY_COMPARE(backend.horizonSeries().value("minutes").toInt(), 210);
        QCOMPARE(lastRequest(daemon, "report.series").value("params").toObject(),
                 (QJsonObject{{"horizon_id", quranId}, {"range", "week"}}));
        QCOMPARE(backend.horizonSeries().value("_request").toMap().value("range").toString(), QString("week"));
        // An anchor and a Show by; a custom from and to.
        backend.loadHorizonSeries(quranId, "month", "2031-05-12", "", "", "week");
        QTRY_COMPARE(lastRequest(daemon, "report.series").value("params").toObject(),
                     (QJsonObject{{"horizon_id", quranId}, {"range", "month"}, {"anchor", "2031-05-12"}, {"show_by", "week"}}));
        backend.loadHorizonSeries(quranId, "custom", "", "2031-01-01", "2033-01-01");
        QTRY_COMPARE(lastRequest(daemon, "report.series").value("params").toObject(),
                     (QJsonObject{{"horizon_id", quranId}, {"range", "custom"}, {"from", "2031-01-01"}, {"to", "2033-01-01"}}));
        const int seriesCount = requestCount(daemon, "report.series");
        backend.loadHorizonSeries(quranId, "year");
        backend.loadHorizonSeries(quranId, "week", "2031-5-12");
        backend.loadHorizonSeries(quranId, "all", "2031-05-12");
        backend.loadHorizonSeries(quranId, "week", "", "2031-05-12", "2031-05-18");
        backend.loadHorizonSeries(quranId, "custom", "", "2031-05-12", "");
        backend.loadHorizonSeries(quranId, "week", "", "", "", "year");
        backend.loadHorizonSeries("", "week");
        QCOMPARE(requestCount(daemon, "report.series"), seriesCount);

        backend.loadCheckpointPending();
        QTRY_COMPARE(backend.checkpointPending().value("horizons").toList().size(), 1);
        QTRY_COMPARE(backend.checkpointReviews().size(), 2);
        QSignalSpy finished(&backend, &Backend::checkpointReviewFinished);
        const QVariantList keepBoth{QVariantMap{{"goal_id", "<id:6>"}, {"decision", "keep"}, {"note", " Steady "}},
                                    QVariantMap{{"goal_id", "<id:7>"}, {"decision", "end"}}};
        // Refused locally: no horizon, a horizon decision as a goal's, a
        // duplicate goal, a final checkpoint without the horizon decision, a
        // bad renew length. Tiers are the server's to judge.
        backend.saveCheckpointReview({{"checkpoint", 40}, {"decisions", keepBoth}});
        backend.saveCheckpointReview({{"horizon_id", "<id:2>"}, {"checkpoint", 40},
                                      {"decisions", QVariantList{QVariantMap{{"goal_id", "<id:6>"}, {"decision", "renew"}}}}});
        backend.saveCheckpointReview({{"horizon_id", "<id:2>"}, {"checkpoint", 40},
                                      {"decisions", QVariantList{keepBoth.at(0), keepBoth.at(0)}}});
        backend.saveCheckpointReview({{"horizon_id", "<id:2>"}, {"checkpoint", 40}, {"final", true}, {"decisions", keepBoth}});
        backend.saveCheckpointReview({{"horizon_id", "<id:2>"}, {"checkpoint", 40}, {"final", true}, {"decisions", keepBoth},
                                      {"horizon_decision", "renew"}, {"renew_length_days", "0"}});
        QCOMPARE(finished.size(), 5);
        QCOMPARE(requestCount(daemon, "checkpoint.review"), 0);
        backend.saveCheckpointReview({{"horizon_id", "<id:2>"}, {"checkpoint", 40}, {"final", true}, {"decisions", keepBoth},
                                      {"horizon_decision", "renew"}, {"renew_length_days", "30"}, {"note", "  Both on track "},
                                      {"focus_project_id", "<id:4>"}});
        QTRY_COMPARE(requestCount(daemon, "checkpoint.review"), 1);
        QJsonObject params = lastRequest(daemon, "checkpoint.review").value("params").toObject();
        QVERIFY(params.contains("op_id"));
        params.remove("op_id");
        QCOMPARE(params, (QJsonObject{{"horizon_id", "<id:2>"}, {"checkpoint", 40}, {"horizon_decision", "renew"},
                                      {"renew_length_days", 30}, {"note", "Both on track"}, {"focus_project_id", "<id:4>"},
                                      {"decisions", QJsonArray{QJsonObject{{"goal_id", "<id:6>"}, {"decision", "keep"}, {"note", "Steady"}},
                                                               QJsonObject{{"goal_id", "<id:7>"}, {"decision", "end"}}}}}));
        QTRY_COMPARE(finished.size(), 6);
        QCOMPARE(finished.last().at(0).toString(), QString("review"));
        QCOMPARE(finished.last().at(1).toBool(), true);
        backend.saveCheckpointReview({{"horizon_id", "<id:2>"}, {"checkpoint", 40}, {"final", true}, {"decisions", QVariantList{}},
                                      {"horizon_decision", "renew"}, {"renew_open", true}});
        QTRY_COMPARE(requestCount(daemon, "checkpoint.review"), 2);
        QVERIFY(lastRequest(daemon, "checkpoint.review").value("params").toObject().value("renew_open").toBool());
        // Adjust carries the new tier (an omitted bound is none); keep never does.
        backend.saveCheckpointReview({{"horizon_id", "<id:2>"}, {"checkpoint", 40},
                                      {"decisions", QVariantList{QVariantMap{{"goal_id", "<id:6>"}, {"decision", "adjust"},
                                                                             {"floor", "45"}, {"target", "90"}, {"ceiling", ""}},
                                                                 QVariantMap{{"goal_id", "<id:7>"}, {"decision", "keep"},
                                                                             {"target", "99"}}}}});
        QTRY_COMPARE(requestCount(daemon, "checkpoint.review"), 3);
        QCOMPARE(lastRequest(daemon, "checkpoint.review").value("params").toObject().value("decisions").toArray(),
                 (QJsonArray{QJsonObject{{"goal_id", "<id:6>"}, {"decision", "adjust"}, {"floor", 45.0}, {"target", 90.0}},
                             QJsonObject{{"goal_id", "<id:7>"}, {"decision", "keep"}}}));
        // Past reviews: edit (cleared note, new decisions) and remove, with versions.
        backend.editCheckpointReview("<id:9>", {{"note", ""}, {"horizon_decision", "end"},
                                                {"decisions", QVariantList{QVariantMap{{"goal_id", "<id:7>"}, {"decision", "replace"}}}}});
        QTRY_COMPARE(requestCount(daemon, "checkpoint.edit"), 1);
        params = lastRequest(daemon, "checkpoint.edit").value("params").toObject();
        QCOMPARE(params.value("id").toString(), QString("<id:9>"));
        QCOMPARE(params.value("expected_version").toInt(), 1);
        QVERIFY(params.contains("note") && params.value("note").isNull());
        QCOMPARE(params.value("horizon_decision").toString(), QString("end"));
        QCOMPARE(params.value("decisions").toArray(), (QJsonArray{QJsonObject{{"goal_id", "<id:7>"}, {"decision", "replace"}}}));
        QVERIFY(!params.contains("focus_project_id") && !params.contains("renew_length_days"));
        backend.editCheckpointReview("<id:9>", {{"renew_length_days", ""}});
        QTRY_COMPARE(requestCount(daemon, "checkpoint.edit"), 2);
        QVERIFY(lastRequest(daemon, "checkpoint.edit").value("params").toObject().value("renew_length_days").isNull());
        backend.editCheckpointReview("missing", {{"note", "x"}});
        backend.removeCheckpointReview("missing");
        QCOMPARE(requestCount(daemon, "checkpoint.edit"), 2);
        QCOMPARE(requestCount(daemon, "checkpoint.remove"), 0);
        backend.removeCheckpointReview("<id:8>");
        QTRY_COMPARE(requestCount(daemon, "checkpoint.remove"), 1);
        QCOMPARE(lastRequest(daemon, "checkpoint.remove").value("params").toObject().value("id").toString(), QString("<id:8>"));

        // Changes elsewhere reload the reports and the pending review.
        waitForBackendIdle(backend);
        const int dayCount = requestCount(daemon, "report.day"), cardCount = requestCount(daemon, "report.horizons"),
                  seriesBefore = requestCount(daemon, "report.series"), pendings = requestCount(daemon, "checkpoint.pending");
        daemon.notifyChanged(910, {"sessions"});
        QTRY_VERIFY(requestCount(daemon, "report.day") > dayCount);
        QTRY_VERIFY(requestCount(daemon, "report.horizons") > cardCount);
        QTRY_VERIFY(requestCount(daemon, "report.series") > seriesBefore);
        QTRY_VERIFY(requestCount(daemon, "checkpoint.pending") > pendings);
        const int afterSessions = requestCount(daemon, "report.day");
        daemon.notifyChanged(911, {"tags"});
        QTest::qWait(200);
        QCOMPARE(requestCount(daemon, "report.day"), afterSessions);
        waitForBackendIdle(backend);

        Theme theme(dir.path());
        QQmlEngine engine;
        engine.rootContext()->setContextProperty("backend", &backend);
        engine.rootContext()->setContextProperty("theme", &theme);
        QQmlComponent component(&engine, QUrl("qrc:/qml/Main.qml"));
        QScopedPointer<QObject> root(component.create());
        QVERIFY2(root, qPrintable(component.errorString()));
        auto *window = qobject_cast<QQuickWindow *>(root.data());
        window->resize(1440, 1200);
        window->show();
        QTRY_VERIFY(firstShown(window, "reportsSidebarItem"));
        QVERIFY(firstShown(window, "horizonsSidebarItem"));
        QVERIFY(firstShown(window, "checkpointSidebarItem"));
        // Today: under the calendar, the day report for the selected day,
        // one block per horizon running that day with its goals.
        QVERIFY(QMetaObject::invokeMethod(&backend, "selectDay", Q_ARG(QString, QString("2031-05-14"))));
        QTRY_VERIFY(firstShown(window, "todayDayReport"));
        QTRY_COMPARE(lastRequest(daemon, "report.day").value("params").toObject(), (QJsonObject{{"day", "2031-05-14"}}));
        const QJsonArray dayHorizons = dayReport.value("horizons").toArray();
        QCOMPARE(dayHorizons.size(), 3);
        QTRY_VERIFY(firstShown(window, "todayDayHorizon_" + dayHorizons.at(0).toObject().value("id").toString()));
        QVERIFY(firstShown(window, "todayDayHorizon_" + dayHorizons.at(1).toObject().value("id").toString()));
        QVERIFY(!firstShown(window, "todayDayHorizon_" + dayHorizons.at(2).toObject().value("id").toString()));   // not running
        for (const QJsonValue &goal : dayHorizons.at(0).toObject().value("goals").toArray()) {
            QObject *row = firstShown(window, "todayDayGoal_" + goal.toObject().value("id").toString());
            QVERIFY(row);
            // What it counts: "Counts: …" or "All work …".
            const QString counts = findChildShown(row, "todayDayGoalCounts")->property("text").toString();
            QVERIFY2(counts.startsWith("Counts: ") || counts.startsWith("All work"), qPrintable(counts));
        }
        // Its counted minutes by start hour: a line chart (one dot per
        // hour in the horizon's day colour), not bars and not a table.
        {
            const QJsonObject first = dayHorizons.at(0).toObject();
            const bool timed = std::any_of(first.value("by_hour").toArray().cbegin(), first.value("by_hour").toArray().cend(),
                                           [](const QJsonValue &h) { return h.toObject().value("minutes").toInt() > 0; });
            QObject *hours = firstShown(window, "todayDayHours_" + first.value("id").toString());
            QVERIFY(timed);
            QVERIFY(hours);
            if (hours) {
                QVERIFY(!hours->property("tableMode").toBool());
                QVERIFY(hours->property("asLine").toBool());
                QCOMPARE(hours->property("series").toMap().value("points").toList().size(), 24);
                const QStringList dots = hours->property("dotColours").toStringList();
                QCOMPARE(dots.size(), 24);
                // An hour with work in the horizon's day colour, an empty one neutral.
                const QString colour = first.value("colour").toString();
                const QJsonArray byHour = first.value("by_hour").toArray();
                for (int h = 0; h < byHour.size(); ++h) {
                    const bool worked = byHour.at(h).toObject().value("minutes").toInt() > 0;
                    if (worked && !colour.isEmpty()) QCOMPARE(QColor(dots.at(h)), stateTint(colour));
                    if (!worked) QCOMPARE(QColor(dots.at(h)), QColor("#8a857a"));
                }
            }
            QVERIFY(!firstShown(window, "dayChart"));   // no bar chart on Today
        }
        QVERIFY(!firstShown(window, "todayDayReportEmpty"));
        // Another day in the calendar asks for that day (the fake day.get then
        // moves the selection back to its own day).
        QVERIFY(QMetaObject::invokeMethod(&backend, "selectDay", Q_ARG(QString, QString("2031-05-13"))));
        QTRY_VERIFY(std::any_of(daemon.requests.cbegin(), daemon.requests.cend(), [](const QJsonObject &r) {
            return r.value("method").toString() == "report.day"
                && r.value("params").toObject() == QJsonObject{{"day", "2031-05-13"}};
        }));
        QTRY_VERIFY(firstShown(window, "todayDayHorizon_" + dayHorizons.at(0).toObject().value("id").toString()));

        // Reports: the horizon cards, no Day (or any) tab, ended folded below.
        QVERIFY(QMetaObject::invokeMethod(root.data(), "showPage", Q_ARG(QVariant, QVariant("reports"))));
        QTRY_VERIFY(firstShown(window, "reportsCard_" + quranId));
        for (const char *tab : {"day", "week", "month", "block", "horizon"})
            QVERIFY2(!firstShown(window, QString("reportsTab_") + tab), tab);
        QVERIFY(!findByName(root.data(), "dayReport"));
        QVERIFY(firstShown(window, "reportsCard_" + cards.at(2).toObject().value("horizon").toObject().value("id").toString()));
        QVERIFY(!firstShown(window, "reportsCard_" + oldId));
        QObject *quranCard = firstShown(window, "reportsCard_" + quranId);
        QCOMPARE(findChildShown(quranCard, "reportsCardDay")->property("text").toString(), QString("Day 14 / 100  ·  final review due"));
        QVERIFY(findChildShown(quranCard, "reportsCardReview_" + quranId));
        QCOMPARE(findChildShown(quranCard, "reportsCardStreak")->property("text").toString(), QString("Streak 3 days"));
        QVERIFY(findChildShown(quranCard, "reportsCardCheckpoint")->property("text").toString().startsWith("Checkpoint 50"));
        QVERIFY(!firstShown(window, "reportsCheckpointBanner"));   // the cards carry their own
        QVERIFY(QMetaObject::invokeMethod(firstShown(window, "reportsEndedToggle"), "clicked"));
        QTRY_VERIFY(firstShown(window, "reportsCard_" + oldId));
        // A card opens its horizon on Week: Monday to Sunday by day.
        QObject *reportsPage = findByName(root.data(), "reportsPage");
        QVERIFY(QMetaObject::invokeMethod(quranCard, "open"));
        QTRY_VERIFY(firstShown(window, "horizonReportView"));
        QVERIFY(!firstShown(window, "reportsCard_" + quranId));
        QVERIFY(firstShown(window, "reportsCheckpointBanner"));
        // Range and Show by are neutral segmented controls; Current is neutral.
        QVERIFY(firstShown(window, "horizonRangeControl") && firstShown(window, "horizonShowByControl"));
        QVERIFY(firstShown(window, "horizonRange_week")->property("selected").toBool());
        if (QObject *current = firstShown(window, "horizonReportCurrent"))
            QCOMPARE(current->property("role").toString(), QString("neutral"));
        QCOMPARE(shownWithRole(firstShown(window, "horizonReportView"), "primary"), 0);
        QObject *view = firstShown(window, "horizonReportView");
        // The page sends the range kind only; the server resolves the week.
        QTRY_COMPARE(lastRequest(daemon, "report.series").value("params").toObject(),
                     (QJsonObject{{"horizon_id", quranId}, {"range", "week"}}));
        QTRY_VERIFY(firstShown(window, "horizonHoursChart"));
        // Its label, previous / next (null: disabled) and Show by come from the answer.
        QCOMPARE(firstShown(window, "horizonReportPeriod")->property("text").toString(), QString("12–18 May 2031"));
        QVERIFY(firstShown(window, "horizonReportPrev")->property("enabled").toBool());
        QVERIFY(!firstShown(window, "horizonReportNext")->property("enabled").toBool());
        QVERIFY(firstShown(window, "horizonStrip"));
        {
            // The server's running: false days are dimmed, running ones are not.
            auto *strip = qobject_cast<QQuickItem *>(firstShown(window, "horizonStrip"));
            const QJsonArray days = series.value("days").toArray();
            QList<qreal> opacities;
            for (QQuickItem *child : strip->childItems())
                if (child->property("square").isValid()) opacities.append(child->opacity());
            QCOMPARE(opacities.size(), days.size());
            for (int i = 0; i < days.size(); ++i)
                QCOMPARE(opacities.at(i) < 1.0, days.at(i).toObject().value("running").toBool() == false);
        }
        QVERIFY(firstShown(window, "horizonHourChart"));
        // Line charts only (item 14): no bar chart anywhere in the report.
        QVERIFY(!firstShown(window, "dayChart"));
        for (const char *line : {"horizonHoursChart", "horizonHourChart"})
            QVERIFY2(firstShown(window, line)->property("asLine").toBool(), line);
        // Hours per day: one dot per bucket in its state colour, floor and
        // standard as stepped reference lines.
        {
            QObject *hoursChart = firstShown(window, "horizonHoursChart");
            const QJsonArray periodRows = series.value("periods").toArray();
            const QStringList dots = hoursChart->property("dotColours").toStringList();
            const QVariantList targets = hoursChart->property("targets").toList();
            const QVariantList floors = hoursChart->property("floors").toList();
            QCOMPARE(dots.size(), periodRows.size());
            QCOMPARE(targets.size(), periodRows.size());
            for (int i = 0; i < periodRows.size(); ++i) {
                const QJsonObject p = periodRows.at(i).toObject();
                if (!p.value("colour").toString().isEmpty())
                    QCOMPARE(QColor(dots.at(i)), stateTint(p.value("over").toBool() ? "over" : p.value("colour").toString()));
                if (p.value("target").isDouble()) QCOMPARE(targets.at(i).toDouble(), p.value("target").toDouble());
                if (p.value("floor").isDouble()) QCOMPARE(floors.at(i).toDouble(), p.value("floor").toDouble());
            }
            QVERIFY(std::any_of(periodRows.cbegin(), periodRows.cend(), [](const QJsonValue &p) { return !p.toObject().value("colour").toString().isEmpty(); }));
            // Bars carry the server's labels; a future bar (null minutes) has no dot value.
            const QVariantList points = hoursChart->property("series").toMap().value("points").toList();
            QVERIFY(points.at(3).toMap().value("value").isNull());
            QVERIFY(!points.at(0).toMap().value("value").isNull());
            QVariant label;
            QVERIFY(QMetaObject::invokeMethod(view, "barLabel", Q_RETURN_ARG(QVariant, label),
                                              Q_ARG(QVariant, view->property("periods").toList().at(0))));
            QCOMPARE(label.toString(), QString("Mon 12 May"));
        }
        // Goal trends: the day goal's three days as a line; the week goal's
        // one period as a lone dot with its value and labelled standard.
        const QJsonArray seriesGoals = series.value("goals").toArray();
        const QString dayGoalId = seriesGoals.at(0).toObject().value("id").toString();
        const QString weekGoalId = seriesGoals.at(1).toObject().value("id").toString();
        QVERIFY(firstShown(window, "horizonTrend_" + dayGoalId));
        QObject *single = firstShown(window, "horizonTrend_" + weekGoalId);
        QVERIFY(single && !firstShown(window, "horizonTrendSingle_" + weekGoalId));
        QVERIFY(single->property("summaryText").toString().startsWith("1 period so far"));
        QCOMPARE(single->property("series").toMap().value("points").toList().size(), 1);
        QCOMPARE(single->property("targets").toList().first().toDouble(), 280.0);
        {
            // The day goal's points and their states are the server's goal_buckets.
            QObject *dayTrend = firstShown(window, "horizonTrend_" + dayGoalId);
            const QJsonArray points = series.value("goal_buckets").toArray().at(0).toObject().value("points").toArray();
            const QStringList dots = dayTrend->property("dotColours").toStringList();
            QCOMPARE(dots.size(), points.size());
            QCOMPARE(QColor(dots.at(0)), stateTint("yellow"));
            QCOMPARE(QColor(dots.at(1)), stateTint("over"));
        }
        // Every goal row says what it counts: the server's Counts text.
        const QVariantMap trend = firstShown(window, "horizonTrend_" + dayGoalId)->property("series").toMap();
        QVERIFY2(trend.value("name").toString().startsWith("Counts: Quran"), qPrintable(trend.value("name").toString()));
        QVERIFY(single->property("series").toMap().value("name").toString().startsWith("Counts: Quran"));
        QVERIFY(!firstShown(window, "horizonHoursEmpty"));
        // One time format on the axes.
        for (const auto &[minutes, text] : std::vector<std::pair<int, QString>>{
                 {0, "0"}, {45, "45m"}, {60, "1h"}, {90, "1h 30m"}, {135, "2h 15m"}}) {
            QVariant axis;
            QVERIFY(QMetaObject::invokeMethod(view, "minutesText", Q_RETURN_ARG(QVariant, axis), Q_ARG(QVariant, minutes)));
            QCOMPARE(axis.toString(), text);
        }
        // Show by on Week: Day only.
        QVERIFY(firstShown(window, "horizonShowBy_day")->property("selected").toBool());
        for (const char *off : {"horizonShowBy_hour", "horizonShowBy_week", "horizonShowBy_month"})
            QVERIFY2(!firstShown(window, off)->property("enabled").toBool(), off);
        // A click on a dot selects its bucket: its goals, its sessions (a
        // day) and its hours under the chart, read by its own report.series.
        auto clickBar = [&](int index, bool twice) {
            auto *column = qobject_cast<QQuickItem *>(findChildShown(firstShown(window, "horizonHoursChart"), QString("linePoint_%1").arg(index)));
            QVERIFY(column);
            const QPoint at = column->mapToScene(QPointF(column->width() / 2, column->height() / 2)).toPoint();
            if (twice) QTest::mouseDClick(window, Qt::LeftButton, {}, at);
            else QTest::mouseClick(window, Qt::LeftButton, {}, at);
        };
        clickBar(1, false);
        QTRY_COMPARE(lastRequest(daemon, "report.series").value("params").toObject(),
                     (QJsonObject{{"horizon_id", quranId}, {"from", "2031-05-13"}, {"to", "2031-05-13"}, {"interval", "day"}}));
        QTRY_VERIFY(firstShown(window, "horizonBucketDetails"));
        QCOMPARE(view->property("selected").toMap().value("from").toString(), QString("2031-05-13"));
        QCOMPARE(firstShown(window, "horizonHoursChart")->property("selectedIndex").toInt(), 1);
        QCOMPARE(firstShown(window, "horizonTrend_" + dayGoalId)->property("selectedIndex").toInt(), 1);
        QTRY_VERIFY(firstShown(window, "horizonBucketSessions"));
        QVERIFY(findChildShown(firstShown(window, "horizonBucketSessions"), "horizonSession_s-timed"));
        QVERIFY(firstShown(window, "horizonBucketHours"));
        QObject *bucketDay = firstShown(window, "horizonBucketGoal_" + dayGoalId);
        QVERIFY(bucketDay);
        QCOMPARE(findChildShown(bucketDay, "goalMeterAmount")->property("text").toString(), QString("2h 40m / 1h 00m"));
        QVERIFY(firstShown(window, "horizonBucketGoal_" + weekGoalId));   // the week around the day
        QCOMPARE(backend.horizonSeries().value("minutes").toInt(), 210);   // the page's own series stays
        // A second click clears it; Esc clears it too.
        clickBar(1, false);
        QTRY_VERIFY(!firstShown(window, "horizonBucketDetails"));
        QVERIFY(backend.horizonBucket().isEmpty());
        clickBar(0, false);
        QTRY_VERIFY(firstShown(window, "horizonBucketDetails"));
        QTest::keyClick(window, Qt::Key_Escape);
        QTRY_VERIFY(!firstShown(window, "horizonBucketDetails"));
        // Month by week: the server's bucket labels, "*" on partial ones,
        // the Show by choices it allows, and the day goal summed per week
        // with the server's state.
        QVERIFY(QMetaObject::invokeMethod(firstShown(window, "horizonRange_month"), "clicked"));
        QTRY_COMPARE(lastRequest(daemon, "report.series").value("params").toObject(),
                     (QJsonObject{{"horizon_id", quranId}, {"range", "month"}}));
        QTRY_COMPARE(firstShown(window, "horizonReportPeriod")->property("text").toString(), QString("May 2031"));
        QTRY_VERIFY(firstShown(window, "horizonShowBy_week")->property("enabled").toBool());
        QVERIFY(!firstShown(window, "horizonShowBy_month")->property("enabled").toBool());
        QVERIFY(!firstShown(window, "horizonShowBy_hour")->property("enabled").toBool());
        QVERIFY(!firstShown(window, "horizonReportPrev")->property("enabled").toBool());   // null prev
        QVERIFY(!firstShown(window, "horizonReportNext")->property("enabled").toBool());
        QVERIFY(QMetaObject::invokeMethod(firstShown(window, "horizonShowBy_week"), "clicked"));
        QTRY_COMPARE(lastRequest(daemon, "report.series").value("params").toObject(),
                     (QJsonObject{{"horizon_id", quranId}, {"range", "month"}, {"show_by", "week"}}));
        QTRY_VERIFY(firstShown(window, "horizonShowBy_week")->property("selected").toBool());
        {
            QObject *hoursChart = firstShown(window, "horizonHoursChart");
            QTRY_COMPARE(hoursChart->property("series").toMap().value("points").toList().size(), 5);
            QStringList labels;
            for (const QVariant &bar : view->property("periods").toList()) {
                QVariant label;
                QVERIFY(QMetaObject::invokeMethod(view, "barLabel", Q_RETURN_ARG(QVariant, label), Q_ARG(QVariant, bar)));
                labels << label.toString();
            }
            QCOMPARE(labels, (QStringList{"1–4 May*", "5–11 May", "12–18 May", "19–25 May", "26–31 May*"}));
            QObject *dayTrend = firstShown(window, "horizonTrend_" + dayGoalId);
            const QVariantList points = dayTrend->property("series").toMap().value("points").toList();
            QCOMPARE(points.size(), 2);
            QCOMPARE(points.at(0).toMap().value("value").toDouble(), 210.0);
            QVERIFY(points.at(1).toMap().value("value").isNull());
            QCOMPARE(dayTrend->property("targets").toList().first().toDouble(), 420.0);
            QVERIFY(dayTrend->property("series").toMap().value("name").toString().startsWith("Counts: Quran (as sent)"));
            QCOMPARE(QColor(dayTrend->property("dotColours").toStringList().first()), stateTint("yellow"));
        }
        // Double-clicking a day bar opens that Day.
        QVERIFY(QMetaObject::invokeMethod(firstShown(window, "horizonRange_week"), "clicked"));
        QTRY_COMPARE(lastRequest(daemon, "report.series").value("params").toObject(),
                     (QJsonObject{{"horizon_id", quranId}, {"range", "week"}}));
        QTRY_VERIFY(firstShown(window, "horizonHoursChart"));
        QTRY_VERIFY(view->property("series").isValid() && !view->property("series").isNull());
        clickBar(2, true);
        QTRY_COMPARE(view->property("range").toString(), QString("day"));
        QCOMPARE(view->property("anchor").toString(), QString("2031-05-14"));
        QTRY_COMPARE(lastRequest(daemon, "report.series").value("params").toObject(),
                     (QJsonObject{{"horizon_id", quranId}, {"range", "day"}, {"anchor", "2031-05-14"}}));
        QTRY_VERIFY(firstShown(window, "horizonShowBy_hour")->property("selected").toBool());
        QVERIFY(!firstShown(window, "horizonShowBy_day")->property("enabled").toBool());
        QVERIFY(QMetaObject::invokeMethod(firstShown(window, "horizonRange_week"), "clicked"));
        QTRY_COMPARE(lastRequest(daemon, "report.series").value("params").toObject(),
                     (QJsonObject{{"horizon_id", quranId}, {"range", "week"}}));
        QTRY_VERIFY(firstShown(window, "horizonReviewsEmpty"));   // no review of this horizon yet
        QCOMPARE(firstShown(window, "horizonReportPeriod")->property("text").toString().isEmpty(), false);
        // Previous: the server's prev.from as the anchor (the week before,
        // where nothing was counted).
        QTRY_VERIFY(firstShown(window, "horizonReportPrev")->property("enabled").toBool());
        QVERIFY(QMetaObject::invokeMethod(firstShown(window, "horizonReportPrev"), "clicked"));
        QTRY_COMPARE(lastRequest(daemon, "report.series").value("params").toObject(),
                     (QJsonObject{{"horizon_id", quranId}, {"range", "week"}, {"anchor", "2031-05-05"}}));
        QTRY_COMPARE(firstShown(window, "horizonReportPeriod")->property("text").toString(), QString("5–11 May 2031"));
        for (const char *empty : {"horizonHoursEmpty", "horizonTrendEmpty", "horizonStripEmpty", "horizonHourEmpty",
                                  "horizonCheckpointEmpty", "horizonReviewsEmpty"})
            QTRY_VERIFY2(firstShown(window, empty), empty);
        QVERIFY(!firstShown(window, "horizonHoursChart"));
        QVERIFY(!firstShown(window, "horizonHourChart"));
        // Block: the server's block, its label, no stepping (null prev / next);
        // Show by Day, Week or Month (default Week).
        QVERIFY(QMetaObject::invokeMethod(firstShown(window, "horizonRange_block"), "clicked"));
        QTRY_COMPARE(lastRequest(daemon, "report.series").value("params").toObject(),
                     (QJsonObject{{"horizon_id", quranId}, {"range", "block"}}));
        QTRY_VERIFY(firstShown(window, "horizonReportPeriod")->property("text").toString().startsWith("Block 1"));
        QVERIFY(!firstShown(window, "horizonReportPrev")->property("enabled").toBool());
        QVERIFY(!firstShown(window, "horizonReportNext")->property("enabled").toBool());
        QVERIFY(firstShown(window, "horizonShowBy_week")->property("selected").toBool());
        QVERIFY(!firstShown(window, "horizonShowBy_hour")->property("enabled").toBool());
        QVERIFY(QMetaObject::invokeMethod(firstShown(window, "horizonShowBy_month"), "clicked"));
        QTRY_COMPARE(lastRequest(daemon, "report.series").value("params").toObject(),
                     (QJsonObject{{"horizon_id", quranId}, {"range", "block"}, {"show_by", "month"}}));
        // All: no stepping.
        QVERIFY(QMetaObject::invokeMethod(firstShown(window, "horizonRange_all"), "clicked"));
        QTRY_COMPARE(lastRequest(daemon, "report.series").value("params").toObject(),
                     (QJsonObject{{"horizon_id", quranId}, {"range", "all"}}));
        QVERIFY(!firstShown(window, "horizonReportPrev"));
        QVERIFY(!firstShown(window, "horizonReportNext"));
        // Day: the server's default day; previous / next from its answer.
        QVERIFY(QMetaObject::invokeMethod(firstShown(window, "horizonRange_day"), "clicked"));
        QTRY_COMPARE(lastRequest(daemon, "report.series").value("params").toObject(),
                     (QJsonObject{{"horizon_id", quranId}, {"range", "day"}}));
        QTRY_VERIFY(firstShown(window, "horizonShowBy_hour")->property("selected").toBool());
        QVERIFY(!firstShown(window, "horizonReportNext")->property("enabled").toBool());
        QVERIFY(QMetaObject::invokeMethod(firstShown(window, "horizonReportPrev"), "clicked"));
        QTRY_COMPARE(lastRequest(daemon, "report.series").value("params").toObject(),
                     (QJsonObject{{"horizon_id", quranId}, {"range", "day"}, {"anchor", "2031-05-13"}}));
        // The Day view: that day's sessions (time, task / project, minutes,
        // note), each goal's meter, the hour of day as a line; no bar chart.
        QTRY_VERIFY(firstShown(window, "horizonSessionsList"));
        QVERIFY(!firstShown(window, "horizonHoursChart"));
        QVERIFY(!firstShown(window, "horizonSessionsEmpty"));
        QObject *timed = firstShown(window, "horizonSession_s-timed");
        QVERIFY(timed && firstShown(window, "horizonSession_s-log"));
        QCOMPARE(findChildShown(timed, "horizonSessionTime")->property("text").toString(), QString("07:00"));
        QCOMPARE(findChildShown(timed, "horizonSessionTitle")->property("text").toString(), QString("Memorise  ·  Quran"));
        QCOMPARE(findChildShown(timed, "horizonSessionNote")->property("text").toString(), QString("Juz 3 review"));
        QVERIFY(!findChildShown(timed, "horizonSessionMinutes")->property("text").toString().isEmpty());
        QCOMPARE(findChildShown(firstShown(window, "horizonSession_s-log"), "horizonSessionTime")->property("text").toString(), QString("—"));
        for (const QJsonValue &goal : series.value("goals").toArray()) {
            QObject *meter = firstShown(window, "goalMeter_" + goal.toObject().value("id").toString());
            QVERIFY(meter);
            QVERIFY(findChildShown(meter, "goalMeterTitle")->property("text").toString().startsWith("Counts: Quran"));
        }
        QVERIFY(firstShown(window, "horizonHourChart"));
        QVERIFY(firstShown(window, "horizonStrip"));
        QTRY_VERIFY(firstShown(window, "horizonReportNext")->property("enabled").toBool());
        QVERIFY(QMetaObject::invokeMethod(firstShown(window, "horizonReportNext"), "clicked"));
        QTRY_COMPARE(lastRequest(daemon, "report.series").value("params").toObject().value("anchor").toString(), QString("2031-05-14"));
        // Custom: the server's default first, then any from / to (it clips
        // them); previous / next send the server's from and to back.
        QVERIFY(QMetaObject::invokeMethod(firstShown(window, "horizonRange_custom"), "clicked"));
        QTRY_COMPARE(lastRequest(daemon, "report.series").value("params").toObject(),
                     (QJsonObject{{"horizon_id", quranId}, {"range", "custom"}}));
        QVERIFY(firstShown(window, "horizonCustomRange"));
        QTRY_COMPARE(firstShown(window, "horizonCustomFrom")->property("text").toString(), QString("2031-05-01"));
        firstShown(window, "horizonCustomFrom")->setProperty("text", "2031-05-06");
        firstShown(window, "horizonCustomTo")->setProperty("text", "2031-05-03");   // reversed: swapped
        QVERIFY(QMetaObject::invokeMethod(firstShown(window, "horizonCustomApply"), "clicked"));
        QTRY_COMPARE(lastRequest(daemon, "report.series").value("params").toObject(),
                     (QJsonObject{{"horizon_id", quranId}, {"range", "custom"}, {"from", "2031-05-03"}, {"to", "2031-05-06"}}));
        QTRY_VERIFY(firstShown(window, "horizonReportNext")->property("enabled").toBool());
        QVERIFY(QMetaObject::invokeMethod(firstShown(window, "horizonReportNext"), "clicked"));
        QTRY_COMPARE(lastRequest(daemon, "report.series").value("params").toObject(),
                     (QJsonObject{{"horizon_id", quranId}, {"range", "custom"}, {"from", "2031-05-11"}, {"to", "2031-05-14"}}));
        QTRY_VERIFY(!firstShown(window, "horizonReportNext")->property("enabled").toBool());
        QTRY_VERIFY(firstShown(window, "horizonReportPrev")->property("enabled").toBool());
        QVERIFY(QMetaObject::invokeMethod(firstShown(window, "horizonReportPrev"), "clicked"));
        QTRY_COMPARE(lastRequest(daemon, "report.series").value("params").toObject(),
                     (QJsonObject{{"horizon_id", quranId}, {"range", "custom"}, {"from", "2031-05-01"}, {"to", "2031-05-04"}}));
        QTRY_VERIFY(!firstShown(window, "horizonReportPrev")->property("enabled").toBool());
        // Remembered per horizon while the app runs: back and in again
        // restores Custom; another horizon opens on its own (Week).
        QVERIFY(QMetaObject::invokeMethod(firstShown(window, "horizonReportBack"), "clicked"));
        QTRY_VERIFY(firstShown(window, "reportsCard_" + quranId));
        QCOMPARE(reportsPage->property("memory").toMap().value(quranId).toMap().value("range").toString(), QString("custom"));
        const QString healthId = cards.at(2).toObject().value("horizon").toObject().value("id").toString();
        QVERIFY(QMetaObject::invokeMethod(firstShown(window, "reportsCard_" + healthId), "open"));
        QTRY_VERIFY(firstShown(window, "horizonReportView"));
        QCOMPARE(firstShown(window, "horizonReportView")->property("range").toString(), QString("week"));
        QTRY_COMPARE(lastRequest(daemon, "report.series").value("params").toObject().value("horizon_id").toString(), healthId);
        QVERIFY(QMetaObject::invokeMethod(firstShown(window, "horizonRange_month"), "clicked"));
        QVERIFY(QMetaObject::invokeMethod(firstShown(window, "horizonReportBack"), "clicked"));
        QTRY_VERIFY(firstShown(window, "reportsCard_" + quranId));
        QVERIFY(QMetaObject::invokeMethod(firstShown(window, "reportsCard_" + quranId), "open"));
        QTRY_VERIFY(firstShown(window, "horizonReportView"));
        view = firstShown(window, "horizonReportView");
        QCOMPARE(view->property("range").toString(), QString("custom"));
        QTRY_COMPARE(lastRequest(daemon, "report.series").value("params").toObject(),
                     (QJsonObject{{"horizon_id", quranId}, {"range", "custom"}, {"from", "2031-05-01"}, {"to", "2031-05-04"}}));
        QVERIFY(QMetaObject::invokeMethod(firstShown(window, "horizonReportBack"), "clicked"));
        QTRY_VERIFY(firstShown(window, "reportsCard_" + healthId));
        QVERIFY(QMetaObject::invokeMethod(firstShown(window, "reportsCard_" + healthId), "open"));
        QTRY_COMPARE(firstShown(window, "horizonReportView")->property("range").toString(), QString("month"));
        QVERIFY(QMetaObject::invokeMethod(firstShown(window, "horizonReportBack"), "clicked"));
        QTRY_VERIFY(firstShown(window, "reportsCard_" + quranId));
        // From the Horizons page: Block opens its current block; Report
        // opens where it was left.
        QVERIFY(QMetaObject::invokeMethod(root.data(), "openHorizonReport", Q_ARG(QVariant, QVariant(quranId)), Q_ARG(QVariant, QVariant("block"))));
        QCOMPARE(reportsPage->property("openId").toString(), quranId);
        QTRY_VERIFY(firstShown(window, "horizonReportView"));
        QCOMPARE(firstShown(window, "horizonReportView")->property("range").toString(), QString("block"));
        QMetaObject::invokeMethod(reportsPage, "closeHorizon");
        // The checkpoint page: one card per goal, the horizon decision at
        // the final checkpoint, keep by default; Adjust opens the goal's
        // tier in place; Save waits for renew/end and a valid tier.
        QVERIFY(QMetaObject::invokeMethod(root.data(), "openCheckpointFor", Q_ARG(QVariant, QVariant("<id:2>"))));
        QCOMPARE(root->property("page").toInt(), 11);
        QTRY_VERIFY(firstShown(window, "checkpointGoal_<id:6>"));
        QVERIFY(firstShown(window, "checkpointGoal_<id:7>"));
        QVERIFY(firstShown(window, "checkpointHorizonDecision"));
        QVERIFY(firstShown(window, "checkpointDecision_<id:6>_keep")->property("selected").toBool());
        QVERIFY(!firstShown(window, "checkpointTier_<id:6>"));
        QVERIFY(firstShown(window, "checkpointFocus_<id:4>"));   // the horizon's derived projects
        QObject *save = firstShown(window, "checkpointSave");
        QVERIFY(save && !save->property("enabled").toBool());
        QVERIFY(QMetaObject::invokeMethod(firstShown(window, "checkpointDecision_<id:7>_replace"), "clicked"));
        QVERIFY(QMetaObject::invokeMethod(firstShown(window, "checkpointDecision_<id:6>_adjust"), "clicked"));
        QTRY_VERIFY(firstShown(window, "checkpointTier_<id:6>"));
        QCOMPARE(firstShown(window, "checkpointTierFloor_<id:6>")->property("text").toString(), QString("30"));
        QCOMPARE(firstShown(window, "checkpointTierTarget_<id:6>")->property("text").toString(), QString("60"));
        QCOMPARE(firstShown(window, "checkpointTierCeiling_<id:6>")->property("text").toString(), QString());
        QVERIFY(QMetaObject::invokeMethod(firstShown(window, "checkpointHorizonDecision_end"), "clicked"));
        QTRY_VERIFY(save->property("enabled").toBool());
        // The tier is sent as typed; the server judges it.
        QObject *target = firstShown(window, "checkpointTierTarget_<id:6>");
        target->setProperty("text", "75");
        QMetaObject::invokeMethod(target, "textEdited");
        QObject *ceiling = firstShown(window, "checkpointTierCeiling_<id:6>");
        ceiling->setProperty("text", "120");
        QMetaObject::invokeMethod(ceiling, "textEdited");
        QTRY_VERIFY(save->property("enabled").toBool());
        QVERIFY(QMetaObject::invokeMethod(save, "clicked"));
        QTRY_COMPARE(requestCount(daemon, "checkpoint.review"), 4);
        params = lastRequest(daemon, "checkpoint.review").value("params").toObject();
        QCOMPARE(params.value("horizon_id").toString(), QString("<id:2>"));
        QCOMPARE(params.value("checkpoint").toInt(), 40);
        QCOMPARE(params.value("horizon_decision").toString(), QString("end"));
        QCOMPARE(params.value("decisions").toArray(),
                 (QJsonArray{QJsonObject{{"goal_id", "<id:6>"}, {"decision", "adjust"}, {"floor", 30.0}, {"target", 75.0}, {"ceiling", 120.0}},
                             QJsonObject{{"goal_id", "<id:7>"}, {"decision", "replace"}}}));
        QVERIFY(!params.contains("renew_length_days") && !params.contains("renew_open"));
        // Past reviews: each goal's decision with its label and kind; edit
        // inline (a recorded tier is kept), delete behind a confirm.
        QTRY_VERIFY(firstShown(window, "checkpointHistory"));
        QTRY_VERIFY(firstShown(window, "checkpointReviewDecision_<id:6>"));
        QCOMPARE(firstShown(window, "checkpointReviewDecision_<id:6>")->property("text").toString(),
                 QString("Career  ·  Growth  ·  Adjust  45 / 90 / —  —  Harder"));
        QVERIFY(QMetaObject::invokeMethod(firstShown(window, "checkpointReviewEdit_<id:9>"), "clicked"));
        QTRY_VERIFY(firstShown(window, "checkpointReviewEditNote_<id:9>"));
        firstShown(window, "checkpointReviewEditNote_<id:9>")->setProperty("text", "Renewed after a good season");
        QVERIFY(QMetaObject::invokeMethod(firstShown(window, "checkpointReviewEditHorizon_<id:9>_renew"), "clicked"));
        firstShown(window, "checkpointReviewEditLength_<id:9>")->setProperty("text", "60");
        QVERIFY(QMetaObject::invokeMethod(firstShown(window, "checkpointReviewSave_<id:9>"), "clicked"));
        QTRY_COMPARE(requestCount(daemon, "checkpoint.edit"), 3);
        params = lastRequest(daemon, "checkpoint.edit").value("params").toObject();
        QCOMPARE(params.value("note").toString(), QString("Renewed after a good season"));
        QCOMPARE(params.value("horizon_decision").toString(), QString("renew"));
        QCOMPARE(params.value("renew_length_days").toInt(), 60);
        QCOMPARE(params.value("decisions").toArray(),
                 (QJsonArray{QJsonObject{{"goal_id", "<id:6>"}, {"decision", "adjust"}, {"note", "Harder"}, {"floor", 45.0}, {"target", 90.0}},
                             QJsonObject{{"goal_id", "<id:7>"}, {"decision", "end"}}}));
        const int removes = requestCount(daemon, "checkpoint.remove");
        // Delete is in the review's Edit form only, destructive, and asks first.
        QTRY_VERIFY(firstShown(window, "checkpointReviewEdit_<id:8>"));
        QVERIFY(!firstShown(window, "checkpointReviewDelete_<id:8>"));
        QVERIFY(QMetaObject::invokeMethod(firstShown(window, "checkpointReviewEdit_<id:8>"), "clicked"));
        QTRY_VERIFY(firstShown(window, "checkpointReviewDelete_<id:8>"));
        QCOMPARE(firstShown(window, "checkpointReviewDelete_<id:8>")->property("role").toString(), QString("destructive"));
        QVERIFY(QMetaObject::invokeMethod(firstShown(window, "checkpointReviewDelete_<id:8>"), "clicked"));
        QTRY_VERIFY(firstShown(window, "checkpointReviewDeleteDialog_<id:8>Confirm"));
        QCOMPARE(requestCount(daemon, "checkpoint.remove"), removes);
        QVERIFY(QMetaObject::invokeMethod(firstShown(window, "checkpointReviewDeleteDialog_<id:8>Confirm"), "clicked"));
        QTRY_COMPARE(requestCount(daemon, "checkpoint.remove"), removes + 1);
        // Nothing due: the Checkpoint entry goes; Reports and Horizons stay.
        state->status["checkpoints_due"] = 0;
        backend.reload();
        QTRY_VERIFY(!firstShown(window, "checkpointSidebarItem"));
        QVERIFY(firstShown(window, "reportsSidebarItem"));
        QVERIFY(firstShown(window, "horizonsSidebarItem"));
    }
    void settleDaysAndOutcomeTestReachTheProtocol() {
        QTemporaryDir dir; Backend b(nullptr, fake(dir)); QSignalSpy spy(&b, &Backend::requestFinished);
        b.reload(); QTRY_COMPARE(spy.size(), 4);
        b.setSettleDays(61);   // out of range: never sent
        b.setSettleDays(14);
        b.saveItem({{"id", "t1"}, {"title", "Exam"}, {"project_id", "quran"}, {"repeat", "none"}, {"outcome_test", true}});
        QTRY_COMPARE_WITH_TIMEOUT(offlineRequests(dir).size(), 2, 3000);
        const auto requests = offlineRequests(dir);
        QCOMPARE(requests[0].value("method").toString(), QString("config.set"));
        QCOMPARE(requests[0].value("params").toObject().value("settle_days").toInt(), 14);
        QCOMPARE(requests[1].value("method").toString(), QString("item.edit"));
        QCOMPARE(requests[1].value("params").toObject().value("outcome_test").toBool(), true);
    }
    void goalEditorsAndHistoryInCliFallback() {
        QTemporaryDir dir;
        fake(dir);
        const QString program = dir.filePath("goals-cli");
        write(program, R"SH(#!/bin/sh
cd "$(dirname "$0")"
case "$1 $2" in
  "goal list") cat goals.json ;;
  "goal history") cat history.json ;;
  "horizon list") cat horizons.json ;;
  "horizon show") cat horizon.json ;;
  "item list") printf '[]\n' ;;
  *) exec ./salah "$@" ;;
esac
)SH");
        QFile::setPermissions(program, QFile::ReadOwner | QFile::WriteOwner | QFile::ExeOwner);
        auto goal = goalRows().at(4).toObject();
        goal["target"] = 4.25;
        goal["starts_on"] = goal.value("progress").toObject().value("from");
        auto progress = goal.value("progress").toObject();
        progress["error"] = "sum_overflow";
        progress["value"] = QJsonValue::Null;
        progress["state"] = "none";
        goal["progress"] = progress;
        write(dir.filePath("goals.json"), QJsonDocument(QJsonArray{goal}).toJson());
        const auto writeHorizon = [&] {
            write(dir.filePath("horizons.json"), QJsonDocument(QJsonArray{goalsHorizonView(1)}).toJson());
            write(dir.filePath("horizon.json"), QJsonDocument(QJsonObject{{"horizon", goalsHorizonView(1)}, {"checkpoints", QJsonArray{}},
                                                                          {"due", QJsonArray{}}, {"goals", QJsonArray{goal}}}).toJson());
        };
        writeHorizon();
        auto history = rpcFixture("goals_history").value("result").toArray();
        auto overflow = history.first().toObject();
        overflow["error"] = "sum_overflow";
        overflow["value"] = QJsonValue::Null;
        history[0] = overflow;
        write(dir.filePath("history.json"), QJsonDocument(history).toJson());

        Backend backend(nullptr, program, 3000, daemon_path(dir));
        backend.reload();
        waitForBackendIdle(backend);
        QVERIFY(backend.offlineMode());
        Theme theme(dir.path());
        QQmlEngine engine;
        engine.rootContext()->setContextProperty("backend", &backend);
        engine.rootContext()->setContextProperty("theme", &theme);
        QQmlComponent component(&engine, QUrl("qrc:/qml/Main.qml"));
        QScopedPointer<QObject> root(component.create());
        QVERIFY2(root, qPrintable(component.errorString()));
        auto *window = qobject_cast<QQuickWindow *>(root.data());
        QVERIFY(window);
        window->resize(1280, 1040);
        window->show();
        QVERIFY(QMetaObject::invokeMethod(window, "showPage", Q_ARG(QVariant, QVariant("goals"))));
        QCOMPARE(window->property("page").toInt(), 12);
        QTRY_COMPARE(backend.goals().size(), 1);
        QTRY_VERIFY(firstShown(window, "horizonEdit_h1"));
        QVERIFY(QMetaObject::invokeMethod(firstShown(window, "horizonEdit_h1"), "clicked"));
        QTRY_VERIFY(firstShown(window, "goalRow_g5"));
        QCOMPARE(firstShown(window, "goalValue")->property("text").toString(), QString("Sum too large"));
        QVERIFY(!firstShown(window, "goalRemoveButton"));   // only in the goal's Edit form
        QVERIFY(QMetaObject::invokeMethod(firstShown(window, "goalEditButton"), "clicked"));
        QCOMPARE(firstShown(window, "goalTargetField")->property("text").toString(), QString("4.25"));
        // Delete is destructive and asks first.
        QTRY_VERIFY(firstShown(window, "goalRemoveButton"));
        QCOMPARE(firstShown(window, "goalRemoveButton")->property("role").toString(), QString("destructive"));
        QCOMPARE(firstShown(window, "goalEditSave")->property("role").toString(), QString("primary"));
        QVERIFY(QMetaObject::invokeMethod(firstShown(window, "goalRemoveButton"), "clicked"));
        QTRY_VERIFY(firstShown(window, "goalRemoveConfirm"));
        QCOMPARE(firstShown(window, "goalRemoveConfirm")->property("role").toString(), QString("destructive"));
        QVERIFY(QMetaObject::invokeMethod(firstShown(window, "goalConfirmKeep"), "clicked"));
        QTRY_VERIFY(!firstShown(window, "goalRemoveConfirm"));
        shotWindow(window, "goals-full-target.png");
        QVERIFY(QMetaObject::invokeMethod(firstShown(window, "goalEditSave"), "clicked"));
        waitForBackendIdle(backend);
        QVERIFY(offlineRequests(dir).isEmpty());

        QVERIFY(QMetaObject::invokeMethod(firstShown(window, "goalRow_g5"), "toggleHistory"));
        QTRY_COMPARE(backend.goalHistory().size(), 2);
        auto *overflowRow = qobject_cast<QQuickItem *>(firstShown(window, "goalHistoryRow_0"));
        QVERIFY(overflowRow);
        QCOMPARE(findItemByName(overflowRow, "goalHistoryValue")->property("text").toString(), QString("Sum too large"));
        // A tier edit keeps the id: a reloaded list keeps the history open.
        goal["floor"] = 2.0;
        write(dir.filePath("goals.json"), QJsonDocument(QJsonArray{goal}).toJson());
        writeHorizon();
        backend.loadGoals();
        backend.loadHorizons();
        QTRY_COMPARE(backend.goals().first().toMap().value("floor").toDouble(), 2.0);
        QCOMPARE(backend.goalHistoryId(), QString("g5"));
        QTRY_VERIFY(firstShown(window, "goalHistoryRow_1"));
        shotWindow(window, "goals-cli-history.png");

        // After the mutation, Goals reads authoritative progress again.
        goal["target"] = 8.0;
        write(dir.filePath("goals.json"), QJsonDocument(QJsonArray{goal}).toJson());
        writeHorizon();
        QVERIFY(QMetaObject::invokeMethod(firstShown(window, "horizonAddGoal_h1"), "clicked"));
        QTRY_VERIFY(firstShown(window, "horizonGoalForm_h1"));
        auto *form = firstShown(window, "horizonGoalForm_h1");
        QVERIFY(form);
        QVERIFY(QMetaObject::invokeMethod(firstShown(window, "goalScopeAllWork"), "clicked"));   // all work is explicit
        form->setProperty("metricChoices", QVariantList{QVariantMap{{"id", "focus"}, {"name", "Focus"}}});
        QTRY_VERIFY(firstShown(window, "goalWhat_focus"));
        QVERIFY(QMetaObject::invokeMethod(firstShown(window, "goalWhat_focus"), "clicked"));
        firstShown(window, "goalNewTarget")->setProperty("text", "8");
        QVERIFY(firstShown(window, "goalAddButton")->property("enabled").toBool());
        form->setProperty("metricChoices", QVariantList{});
        QCOMPARE(form->property("metricId").toString(), QString("focus"));
        QVERIFY(!firstShown(window, "goalAddButton")->property("enabled").toBool());
        QVERIFY(hasVisualText(window, "Focus is unavailable. Choose another metric or Minutes."));
        QVERIFY(QMetaObject::invokeMethod(firstShown(window, "goalNewTarget"), "accepted"));
        QVERIFY(offlineRequests(dir).isEmpty());
        shotWindow(window, "goals-unavailable-metric.png");
        QVERIFY(QMetaObject::invokeMethod(firstShown(window, "goalWhat_minutes"), "clicked"));
        QVERIFY(firstShown(window, "goalAddButton")->property("enabled").toBool());
        QVERIFY(QMetaObject::invokeMethod(firstShown(window, "goalAddButton"), "clicked"));
        QTRY_COMPARE(backend.goals().first().toMap().value("target").toDouble(), 8.0);
        QCOMPARE(offlineRequests(dir).size(), 1);
        QVERIFY(!offlineRequests(dir).first().value("params").toObject().contains("metric_id"));
        QCOMPARE(offlineRequests(dir).first().value("params").toObject().value("horizon_id").toString(), QString("h1"));

        // A task editor offers no goal form: goals are added in a horizon.
        window->setProperty("page", 0);
        QVERIFY(QMetaObject::invokeMethod(window, "openEntry", Q_ARG(QVariant, "<id:4>")));
        QTRY_VERIFY(firstShown(window, "goalOpenHorizons"));
        QVERIFY(!firstShown(window, "goalAddToggle"));
    }

    void goalsReloadAtClockBoundary() {
        QTemporaryDir dir;
        FakeDaemon daemon(daemon_path(dir));
        if (!daemon.ok()) QSKIP("AF_UNIX unavailable in sandbox");
        auto state = goalsState();
        daemon.setHandler(trackingHandler(state));
        Backend backend(nullptr, fake(dir), 3000, daemon_path(dir));
        backend.reload();
        waitForBackendIdle(backend);
        QTRY_COMPARE(backend.todayDay(), QString("2031-05-14"));
        Theme theme(dir.path());
        QQmlEngine engine;
        engine.rootContext()->setContextProperty("backend", &backend);
        engine.rootContext()->setContextProperty("theme", &theme);
        QQmlComponent component(&engine, QUrl("qrc:/qml/Main.qml"));
        QScopedPointer<QObject> root(component.create());
        QVERIFY2(root, qPrintable(component.errorString()));
        root->setProperty("page", 12);   // Horizons, the home of goals
        QTRY_VERIFY(!backend.goals().isEmpty());
        backend.loadGoalHistory("g1");
        QTRY_COMPARE(backend.goalHistory().size(), 2);
        const int reads = requestCount(daemon, "goals.list");
        const int historyReads = requestCount(daemon, "goals.history");
        state->day["day"] = "2031-05-15";
        daemon.notifyClock("2031-05-15");
        QTRY_COMPARE(backend.todayDay(), QString("2031-05-15"));
        QTRY_COMPARE(requestCount(daemon, "goals.list"), reads + 1);
        QTRY_COMPARE(requestCount(daemon, "goals.history"), historyReads + 1);
        QCOMPARE(lastRequest(daemon, "goals.history").value("params").toObject().value("to").toString(), QString("2031-05-15"));
        daemon.notifyClock("2031-05-15");
        waitForBackendIdle(backend);
        QCOMPARE(requestCount(daemon, "goals.list"), reads + 1);
    }

    // The open-ended horizon "Goals" (h1) holding goalsState's goals.
    static QJsonObject goalsHorizonView(int goalCount) {
        QJsonObject view = careerView();
        view["id"] = "h1";
        view["name"] = "Goals";
        view["start_day"] = "2031-05-01";
        view["length_days"] = QJsonValue::Null;
        view["ends_on"] = QJsonValue::Null;
        view["day"] = 14;
        view["block"] = 1;
        view["starts_in"] = QJsonValue::Null;
        view["position"] = 0;
        view["goal_count"] = goalCount;
        view["projects"] = QJsonArray{QJsonObject{{"id", "quran"}, {"name", "Quran"}, {"color", "#4c8bf5"},
                                                  {"via_goal_ids", QJsonArray{"g2", "g6"}}}};
        return view;
    }
    static FakeDaemon::Handler goalsHorizonHandler(std::shared_ptr<TrackingState> state) {
        const auto tracking = trackingHandler(state);
        return [state, tracking](const QJsonObject &request, QLocalSocket *socket, FakeDaemon *server) {
            const QString method = request.value("method").toString();
            if (method == "horizon.list")
                server->respond(socket, request, QJsonArray{goalsHorizonView(int(state->goals.size()))});
            else if (method == "horizon.get")
                server->respond(socket, request, QJsonObject{{"horizon", goalsHorizonView(int(state->goals.size()))},
                                                             {"checkpoints", QJsonArray{}}, {"due", QJsonArray{}},
                                                             {"goals", state->goals}});
            else if (method == "horizon.colours") server->respond(socket, request, QJsonArray{});
            else tracking(request, socket, server);
        };
    }
    // Goals live in their horizon: the Goals name opens Horizons, a card
    // shows its goals against their tiers, Edit lists them with history,
    // inline edit, end and an Add goal form; the project, epic and task
    // editors list the goals that count them and link to Horizons.
    void goalsLiveInHorizonsAndEditors() {
        QTemporaryDir dir; FakeDaemon daemon(dir.filePath("salah.sock")); if (!daemon.ok()) QSKIP("AF_UNIX unavailable in sandbox");
        auto state = goalsState();
        state->backlog = backlogRows();
        daemon.setHandler(goalsHorizonHandler(state));
        Backend backend(nullptr, QString(), 3000, daemon_path(dir));
        Theme theme(dir.path());
        QQmlEngine engine; engine.rootContext()->setContextProperty("backend", &backend);
        engine.rootContext()->setContextProperty("theme", &theme);
        QQmlComponent component(&engine, QUrl::fromLocalFile(QStringLiteral(TEST_SOURCE_DIR "/../src/qml/Main.qml")));
        QScopedPointer<QObject> root(component.create()); QVERIFY2(root, qPrintable(component.errorString()));
        auto *window = qobject_cast<QQuickWindow *>(root.data()); QVERIFY(window);
        window->setWidth(1440); window->setHeight(900); window->show();
        backend.reload();
        waitForBackendIdle(backend);
        QTRY_COMPARE_WITH_TIMEOUT(backend.goals().size(), 6, 3000);
        QTRY_COMPARE_WITH_TIMEOUT(backend.epics().size(), 5, 3000);

        // No Goals entry or page: the name opens Horizons, as does its sidebar entry.
        QVERIFY(!findByName(root.data(), "goalsSidebarItem"));
        QVERIFY(!findByName(root.data(), "goalsPage"));
        QVERIFY(QMetaObject::invokeMethod(root.data(), "showPage", Q_ARG(QVariant, QVariant("goals"))));
        QCOMPARE(root->property("page").toInt(), 12);
        root->setProperty("page", 0);
        auto *sidebarItem = qobject_cast<QQuickItem *>(findByName(root.data(), "horizonsSidebarItem")); QVERIFY(sidebarItem);
        QTest::mouseClick(window, Qt::LeftButton, {}, sidebarItem->mapToScene(QPointF(sidebarItem->width() / 2, sidebarItem->height() / 2)).toPoint());
        QCOMPARE(root->property("page").toInt(), 12);
        QTRY_VERIFY(firstShown(window, "horizonListItem_h1"));
        QTRY_VERIFY(firstShown(window, "horizonDetail_h1"));   // the only horizon, selected
        // View: each goal against its tiers, no actions.
        QTRY_VERIFY(firstShown(window, "goalMeter_g1"));
        QVERIFY(firstShown(window, "goalMeter_g6"));
        QVERIFY(!firstShown(window, "goalRow_g1"));
        QCOMPARE(findChildShown(firstShown(window, "goalMeter_g2"), "goalMeterTitle")->property("text").toString(), QString("Counts: Study"));   // what it counts (item 11)
        QCOMPARE(findChildShown(firstShown(window, "goalMeter_g1"), "goalMeterAmount")->property("text").toString(), QString("1h 02m / 1h 00m"));
        QVERIFY(firstShown(window, "horizonGoalsTitle_h1")->property("text").toString().startsWith("6 goals"));
        shotWindow(window, "horizons-goals-view.png");

        // Edit: every row names its scope and kind; history, inline edit, end.
        QVERIFY(QMetaObject::invokeMethod(firstShown(window, "horizonEdit_h1"), "clicked"));
        QTRY_COMPARE_WITH_TIMEOUT(visualNamed(window, "goalRow_g1").size(), 1, 3000);
        QCOMPARE(visualNamed(window, "goalRow_g6").size(), 1);
        auto titleOf = [&](const QString &id) {
            return findItemByName(visualNamed(window, "goalRow_" + id).value(0), "goalTitle")->property("text").toString();
        };
        auto subtitleOf = [&](const QString &id) {
            return findItemByName(visualNamed(window, "goalRow_" + id).value(0), "goalSubtitle")->property("text").toString();
        };
        QCOMPARE(titleOf("g1"), QString("All work"));
        QCOMPARE(titleOf("g2"), QString("Counts: Study"));
        QCOMPARE(titleOf("g3"), QString("Counts: Book"));
        QCOMPARE(titleOf("g4"), QString("Counts: Read"));
        QCOMPARE(subtitleOf("g1"), QString("Minutes  ·  Day  ·  at least 1h 00m"));
        QCOMPARE(subtitleOf("g6"), QString("Distractions  ·  Week  ·  at most 3 times"));
        auto valueOf = [&](const QString &id) {
            return findItemByName(visualNamed(window, "goalRow_" + id).value(0), "goalValue")->property("text").toString();
        };
        QCOMPARE(valueOf("g1"), QString("1h 02m"));
        QCOMPARE(valueOf("g5"), QString("4.4"));
        QCOMPARE(valueOf("g6"), QString("3 times"));
        QVERIFY(findItemByName(visualNamed(window, "goalRow_g1").value(0), "goalMet")->property("visible").toBool());
        QVERIFY(!findItemByName(visualNamed(window, "goalRow_g1").value(0), "goalHistoryButton"));   // the row is the link
        QVERIFY(QMetaObject::invokeMethod(visualNamed(window, "goalRow_g1").value(0), "toggleHistory"));
        QTRY_COMPARE_WITH_TIMEOUT(backend.goalHistory().size(), 2, 3000);
        QTRY_VERIFY_WITH_TIMEOUT(!visualNamed(window, "goalHistoryRow_1").isEmpty(), 3000);
        QCOMPARE(visualNamed(window, "goalHistorySummary").value(0)->property("text").toString(), QString("Met in 1 of 2 periods"));
        QCOMPARE(lastRequest(daemon, "goals.history").value("params").toObject().value("id").toString(), QString("g1"));
        shotWindow(window, "horizons-goals-edit.png");

        QVERIFY(QMetaObject::invokeMethod(visualNamed(window, "goalRow_g2").value(0), "toggleHistory"));
        QVERIFY(QMetaObject::invokeMethod(findItemByName(visualNamed(window, "goalRow_g2").value(0), "goalEditButton"), "clicked"));
        QObject *field = findItemByName(visualNamed(window, "goalRow_g2").value(0), "goalTargetField"); QVERIFY(field);
        QCOMPARE(field->property("text").toString(), QString("50"));
        field->setProperty("text", "55");
        QVERIFY(QMetaObject::invokeMethod(findItemByName(visualNamed(window, "goalRow_g2").value(0), "goalEditSave"), "clicked"));
        QTRY_VERIFY_WITH_TIMEOUT(!lastRequest(daemon, "goal.edit").isEmpty(), 3000);
        QJsonObject params = lastRequest(daemon, "goal.edit").value("params").toObject();
        QCOMPARE(params.value("id").toString(), QString("g2"));
        QCOMPARE(params.value("target").toDouble(), 55.0);
        QVERIFY(!params.contains("floor") && !params.contains("ceiling") && !params.contains("kind"));
        QTRY_COMPARE(backend.goals().at(1).toMap().value("target").toDouble(), 55.0);
        QCOMPARE(backend.goalHistoryId(), QString("g2"));
        QTRY_COMPARE(lastRequest(daemon, "goals.history").value("params").toObject().value("id").toString(), QString("g2"));
        QTRY_VERIFY(firstShown(window, "goalHistoryRow_1"));
        // Ending lives in the goal's Edit form and asks first.
        QVERIFY(!findItemByName(visualNamed(window, "goalRow_g3").value(0), "goalEndButton")->property("visible").toBool());
        QVERIFY(QMetaObject::invokeMethod(findItemByName(visualNamed(window, "goalRow_g3").value(0), "goalEditButton"), "clicked"));
        QVERIFY(QMetaObject::invokeMethod(findItemByName(visualNamed(window, "goalRow_g3").value(0), "goalEndButton"), "clicked"));
        QCOMPARE(requestCount(daemon, "goal.end"), 0);
        QVERIFY(QMetaObject::invokeMethod(findItemByName(visualNamed(window, "goalRow_g3").value(0), "goalEndConfirm"), "clicked"));
        QTRY_VERIFY_WITH_TIMEOUT(!lastRequest(daemon, "goal.end").isEmpty(), 3000);
        QCOMPARE(lastRequest(daemon, "goal.end").value("params").toObject().value("id").toString(), QString("g3"));
        // The Edit form adds an all-work goal to its horizon: explicit, sent as all_work.
        QVERIFY(QMetaObject::invokeMethod(firstShown(window, "horizonAddGoal_h1"), "clicked"));
        QTRY_VERIFY(firstShown(window, "horizonGoalForm_h1"));
        QVERIFY(QMetaObject::invokeMethod(firstShown(window, "goalScopeAllWork"), "clicked"));   // all work is explicit
        QVERIFY(QMetaObject::invokeMethod(firstShown(window, "goalPeriod_week"), "clicked"));
        QVERIFY(QMetaObject::invokeMethod(firstShown(window, "goalWhat_focus"), "clicked"));
        QObject *add = firstShown(window, "goalAddButton"); QVERIFY(add);
        QVERIFY(!add->property("enabled").toBool());
        QObject *newTarget = firstShown(window, "goalNewTarget"); QVERIFY(newTarget);
        newTarget->setProperty("text", "4");
        QTRY_VERIFY(add->property("enabled").toBool());
        shotWindow(window, "horizons-goal-form.png");
        QVERIFY(QMetaObject::invokeMethod(add, "clicked"));
        QTRY_VERIFY_WITH_TIMEOUT(!lastRequest(daemon, "goal.add").isEmpty(), 3000);
        params = lastRequest(daemon, "goal.add").value("params").toObject();
        QCOMPARE(params.value("horizon_id").toString(), QString("h1"));
        QCOMPARE(params.value("period").toString(), QString("week"));
        QCOMPARE(params.value("metric_id").toString(), QString("focus"));
        QCOMPARE(params.value("direction").toString(), QString("at_least"));
        QVERIFY(!params.contains("project_id") && !params.contains("include") && !params.contains("kind"));
        QVERIFY(params.value("all_work").toBool());
        QVERIFY(QMetaObject::invokeMethod(firstShown(window, "horizonFormCancel"), "clicked"));
        QTRY_VERIFY(firstShown(window, "horizonDetail_h1"));

        // The project editor lists the goals that count it and links to Horizons.
        root->setProperty("page", 3);
        QObject *settings = findByName(root.data(), "settingsPage"); QVERIFY(settings);
        settings->setProperty("section", "projects");
        QObject *projectsPane = findByName(root.data(), "projectsSettings"); QVERIFY(projectsPane);
        QVERIFY(QMetaObject::invokeMethod(projectsPane, "startEdit", Q_ARG(QVariant, backend.projects().first())));
        auto shown = [&](const QString &name) {
            int count = 0;
            for (QObject *object : visualNamed(window, name))
                if (qobject_cast<QQuickItem *>(object)->isVisible()) ++count;
            return count;
        };
        QTRY_COMPARE_WITH_TIMEOUT(shown("goalRow_g2"), 1, 3000);
        QCOMPARE(shown("goalRow_g6"), 1);   // Quran's distractions limit
        QCOMPARE(shown("goalRow_g1"), 0);   // all-work goals are not a project's
        QVERIFY(subtitleOf("g6").startsWith("Goals  ·  "));   // its horizon
        QCOMPARE(shown("goalAddToggle"), 0);
        QCOMPARE(shown("goalForm"), 0);
        QCOMPARE(shown("goalOpenHorizons"), 1);
        auto *flick = findByName(projectsPane, "projectEditorFlick");
        if (flick) flick->setProperty("contentY", 400);
        shotWindow(window, "goals-project-editor.png");
        QVERIFY(QMetaObject::invokeMethod(firstShown(window, "goalOpenHorizons"), "clicked"));
        QCOMPARE(root->property("page").toInt(), 12);

        // The epic page and the task editor have the section as well.
        root->setProperty("epicId", "e-juz");
        QVERIFY(QMetaObject::invokeMethod(root.data(), "openEpic", Q_ARG(QVariant, QVariant("e-juz"))));
        QTRY_COMPARE_WITH_TIMEOUT(shown("goalRow_g3"), 1, 3000);
        window->setHeight(1250);  // the whole page, goals included
        shotWindow(window, "goals-epic-page.png");
        window->setHeight(900);
        root->setProperty("page", 0);
        QVERIFY(QMetaObject::invokeMethod(root.data(), "openEntry", Q_ARG(QVariant, QVariant("dhikr"))));
        QTRY_COMPARE_WITH_TIMEOUT(shown("goalRow_g4"), 1, 3000);
        shotWindow(window, "goals-task-editor.png");
        // From the task editor, Open Horizons closes it.
        QVERIFY(QMetaObject::invokeMethod(firstShown(window, "goalOpenHorizons"), "clicked"));
        QCOMPARE(root->property("page").toInt(), 12);
        QTRY_VERIFY(!root->property("entryVisible").toBool());
        QVERIFY2(backend.error().isEmpty(), qPrintable(backend.error()));
        window->hide();
    }

    // Item 11: choosing what a goal counts is obvious. Counts is open from
    // the start, a new goal starts with its horizon's projects, nothing is
    // silently all work, and every goal and horizon says what it counts.
    void goalCountsAreChosenNeverSilentlyAllWork() {
        QTemporaryDir dir; FakeDaemon daemon(daemon_path(dir)); if (!daemon.ok()) QSKIP("AF_UNIX unavailable in sandbox");
        auto state = goalsState();
        applyStatusHorizons(*state, rpcFixture("status_horizon").value("result").toObject());
        const QJsonObject quranDetail = rpcFixture("horizon_get").value("result").toObject();
        const QJsonObject quranView = quranDetail.value("horizon").toObject();
        const QJsonObject quranGoal = quranDetail.value("goals").toArray().first().toObject();
        const QJsonArray careerGoals{
            careerGoal(quranGoal, "cg1", QJsonArray{QJsonObject{{"kind", "project"}, {"id", "quran"}, {"label", "Quran"}, {"project_id", "quran"}},
                                                    QJsonObject{{"kind", "epic"}, {"id", "e-x"}, {"label", "Side quest"}, {"project_id", "study"}}},
                       QJsonValue::Null)};
        QJsonObject allWorkGoal = careerGoal(quranGoal, "hw1", QJsonArray{}, QJsonValue::Null);
        allWorkGoal["horizon_id"] = "h4";
        allWorkGoal["scope"] = QJsonObject{{"include", QJsonArray{}}, {"all_work", true}, {"shared", false},
            {"exclude", QJsonArray{QJsonObject{{"kind", "project"}, {"id", "fitness"}, {"label", "Fitness"}, {"project_id", "fitness"}}}}};
        allWorkGoal["counts_text"] = "All work except Fitness";
        QJsonObject career = careerView();
        career["goal_count"] = 1;
        QJsonObject empty = careerView();
        empty["id"] = "h3"; empty["name"] = "Health"; empty["position"] = 2; empty["goal_count"] = 0;
        empty["projects"] = QJsonArray{};
        QJsonObject wide = careerView();
        wide["id"] = "h4"; wide["name"] = "Everything"; wide["position"] = 3; wide["goal_count"] = 1;
        wide["projects"] = QJsonArray{QJsonObject{{"id", "quran"}, {"name", "Quran"}, {"color", "#4c8bf5"}, {"via_goal_ids", QJsonArray{"hw1"}}},
                                      QJsonObject{{"id", "study"}, {"name", "Study"}, {"color", "#9b59b6"}, {"via_goal_ids", QJsonArray{"hw1"}}}};
        const auto tracking = trackingHandler(state);
        daemon.setHandler([&](const QJsonObject &request, QLocalSocket *socket, FakeDaemon *server) {
            const QString method = request.value("method").toString();
            const QString id = request.value("params").toObject().value("id").toString();
            const auto detail = [](const QJsonObject &view, const QJsonArray &goals) {
                return QJsonObject{{"horizon", view}, {"checkpoints", QJsonArray{}}, {"due", QJsonArray{}}, {"goals", goals}};
            };
            if (method == "horizon.list") server->respond(socket, request, QJsonArray{quranView, career, empty, wide});
            else if (method == "horizon.get")
                server->respond(socket, request, id == "h2" ? detail(career, careerGoals) : id == "h3" ? detail(empty, {})
                                               : id == "h4" ? detail(wide, QJsonArray{allWorkGoal}) : quranDetail);
            else if (method == "horizon.colours") server->respond(socket, request, QJsonArray{});
            else if (method.startsWith("horizon.")) server->respond(socket, request, mutationOk(request));
            else tracking(request, socket, server);
        });
        Backend backend(nullptr, fake(dir), 3000, daemon_path(dir));
        backend.reload();
        waitForBackendIdle(backend);
        backend.loadHorizons();
        QTRY_COMPARE(backend.horizonDetails().size(), 4);

        Theme theme(dir.path());
        QQmlEngine engine;
        engine.rootContext()->setContextProperty("backend", &backend);
        engine.rootContext()->setContextProperty("theme", &theme);
        QQmlComponent component(&engine, QUrl("qrc:/qml/Main.qml"));
        QScopedPointer<QObject> root(component.create());
        QVERIFY2(root, qPrintable(component.errorString()));
        auto *window = qobject_cast<QQuickWindow *>(root.data());
        window->resize(1280, 1300);
        window->show();
        QVERIFY(QMetaObject::invokeMethod(root.data(), "showPage", Q_ARG(QVariant, QVariant("horizons"))));
        QTRY_VERIFY(firstShown(window, "horizonListItem_h2"));
        const auto choose = [&](const QString &id) {
            QVERIFY(QMetaObject::invokeMethod(firstShown(window, "horizonListItem_" + id), "choose"));
            QTRY_VERIFY(firstShown(window, "horizonDetail_" + id));
        };
        const auto edit = [&](const QString &id) {
            choose(id);
            QVERIFY(QMetaObject::invokeMethod(firstShown(window, "horizonEdit_" + id), "clicked"));
            QTRY_VERIFY(firstShown(window, "horizonEditor_" + id));
        };
        const auto leave = [&] {
            QVERIFY(QMetaObject::invokeMethod(firstShown(window, "horizonFormCancel"), "clicked"));
            QTRY_VERIFY(!firstShown(window, "horizonFormCancel"));
        };
        // Scroll the page so the goal form is in the screenshot.
        const auto scrollTo = [](QObject *object) {
            QTest::qWait(200);   // the page lays out the opened form first
            auto *item = qobject_cast<QQuickItem *>(object);
            QQuickItem *flick = item ? item->parentItem() : nullptr;
            while (flick && !flick->inherits("QQuickFlickable")) flick = flick->parentItem();
            if (!flick) return;
            auto *content = flick->property("contentItem").value<QQuickItem *>();
            const qreal top = item->mapToItem(content, QPointF(0, 0)).y() - 120;
            const qreal most = flick->property("contentHeight").toReal() - flick->height();
            flick->setProperty("contentY", qMax<qreal>(0, qMin(top, most)));
        };

        // The detail shows the horizon's stored projects as chips; none yet says so.
        choose("h2");
        QTRY_VERIFY(firstShown(window, "horizonProjectChip_h2_quran"));
        QCOMPARE(firstShown(window, "horizonProjectChip_h2_quran")->property("text").toString(), QString("Quran"));
        QCOMPARE(firstShown(window, "horizonProjectChip_h2_study")->property("text").toString(), QString("Study"));
        QCOMPARE(firstShown(window, "horizonProjectChip_h2_quran")->property("tint").value<QColor>(), QColor("#4c8bf5"));
        QVERIFY(!firstShown(window, "horizonNoProjects_h2"));
        QCOMPARE(visualNamed(window, "horizonProjects_h2").size(), 1);
        QVERIFY(!hasVisualText(window, "Projects: Quran  ·  Study"));
        shotWindow(window, "horizon-card-projects.png");
        choose("h3");
        QVERIFY(firstShown(window, "horizonNoProjects_h3"));
        // An all-work goal's horizon still lists its own projects; the goal says all work.
        choose("h4");
        QTRY_VERIFY(firstShown(window, "horizonProjectChip_h4_quran"));
        QVERIFY(!firstShown(window, "horizonProjectChip_h4_all"));
        QCOMPARE(findChildShown(firstShown(window, "goalMeter_hw1"), "goalMeterTitle")->property("text").toString(),
                 QString("All work except Fitness"));

        // Every goal row says what it counts.
        edit("h2");
        QTRY_VERIFY(firstShown(window, "goalRow_cg1"));
        QCOMPARE(findChildShown(firstShown(window, "goalRow_cg1"), "goalTitle")->property("text").toString(),
                 QString("Counts: Quran + Side quest"));
        // Editing a goal down to nothing counted disables Save until All work is on.
        QObject *row = firstShown(window, "goalRow_cg1");
        QVERIFY(QMetaObject::invokeMethod(findChildShown(row, "goalEditButton"), "clicked"));
        QTRY_VERIFY(findChildShown(row, "goalScopeOption_include_quran"));
        QVERIFY(findChildShown(row, "goalEditSave")->property("enabled").toBool());
        QVERIFY(QMetaObject::invokeMethod(findChildShown(row, "goalScopeOption_include_quran"), "clicked"));
        // A removed epic is not offered: it stays a removable chip above the list.
        QVERIFY(QMetaObject::invokeMethod(findChildShown(row, "goalScopeChip_include_e-x"), "clicked"));
        QTRY_VERIFY(!findChildShown(row, "goalEditSave")->property("enabled").toBool());
        QVERIFY(findChildShown(row, "goalScopeHint"));
        QVERIFY(QMetaObject::invokeMethod(findChildShown(row, "goalScopeAllWork"), "clicked"));
        QTRY_VERIFY(findChildShown(row, "goalEditSave")->property("enabled").toBool());
        QVERIFY(!findChildShown(row, "goalScopeHint"));
        QVERIFY(QMetaObject::invokeMethod(findChildShown(row, "goalEditCancel"), "clicked"));
        leave();
        // The existing all-work goal edits with All work already on.
        edit("h4");
        QTRY_VERIFY(firstShown(window, "goalRow_hw1"));
        QCOMPARE(findChildShown(firstShown(window, "goalRow_hw1"), "goalTitle")->property("text").toString(),
                 QString("All work except Fitness"));
        QObject *wideRow = firstShown(window, "goalRow_hw1");
        QVERIFY(QMetaObject::invokeMethod(findChildShown(wideRow, "goalEditButton"), "clicked"));
        QTRY_VERIFY(findChildShown(wideRow, "goalScopeAllWork"));
        QVERIFY(findChildShown(wideRow, "goalScopeAllWork")->property("selected").toBool());
        QVERIFY(findChildShown(wideRow, "goalScopeChip_exclude_fitness"));
        QVERIFY(findChildShown(wideRow, "goalEditSave")->property("enabled").toBool());
        leave();

        // A new goal: Counts is open and starts with every project of the
        // horizon (not the other goals' Counts); projects outside it wait
        // behind "Other project…".
        edit("h2");
        QVERIFY(QMetaObject::invokeMethod(firstShown(window, "horizonAddGoal_h2"), "clicked"));
        QTRY_VERIFY(firstShown(window, "horizonGoalForm_h2"));
        QObject *form = firstShown(window, "horizonGoalForm_h2");
        QVERIFY(findChildShown(form, "goalScopeChooser_include"));
        QVERIFY(!findChildShown(form, "goalScopeChoose_include"));
        QVERIFY(findChildShown(form, "goalScopeChoose_exclude"));   // Except stays compact
        QVERIFY(!findChildShown(form, "goalScopeChooser_exclude"));
        QVERIFY(findChildShown(form, "goalScopeOption_include_quran")->property("selected").toBool());
        QVERIFY(findChildShown(form, "goalScopeOption_include_study")->property("selected").toBool());
        QVERIFY(!findChildShown(form, "goalScopeOption_include_fitness"));
        QVERIFY(findChildShown(form, "goalScopeOption_include_e-juz"));   // epics and routines under each project
        QVERIFY(!findChildShown(form, "goalScopeHint"));
        QVERIFY(!findChildShown(form, "goalScopeOutsideNote"));
        QObject *add = findChildShown(form, "goalAddButton");
        QVERIFY(!add->property("enabled").toBool());   // no target yet
        findChildShown(form, "goalNewTarget")->setProperty("text", "45");
        QTRY_VERIFY(add->property("enabled").toBool());
        scrollTo(form);
        shotWindow(window, "goal-form-with-siblings.png");
        // Neither Counts nor All work: Add is disabled and a hint says why.
        QVERIFY(QMetaObject::invokeMethod(findChildShown(form, "goalScopeOption_include_quran"), "clicked"));
        QVERIFY(QMetaObject::invokeMethod(findChildShown(form, "goalScopeOption_include_study"), "clicked"));
        QTRY_VERIFY(!add->property("enabled").toBool());
        QCOMPARE(findChildShown(form, "goalScopeHint")->property("text").toString(),
                 QString("Choose what this goal counts, or turn on All work."));
        QVERIFY(QMetaObject::invokeMethod(findChildShown(form, "goalAddButton"), "clicked"));
        const int adds = requestCount(daemon, "goal.add");
        QVERIFY(QMetaObject::invokeMethod(findChildShown(form, "goalNewTarget"), "accepted"));
        waitForBackendIdle(backend);
        QCOMPARE(requestCount(daemon, "goal.add"), adds);
        // All work on: enabled, Counts hidden, Except visible.
        QVERIFY(QMetaObject::invokeMethod(findChildShown(form, "goalScopeAllWork"), "clicked"));
        QTRY_VERIFY(add->property("enabled").toBool());
        QVERIFY(!findChildShown(form, "goalScopeChooser_include"));
        QVERIFY(findChildShown(form, "goalScopeExcept"));
        QVERIFY(!findChildShown(form, "goalScopeHint"));
        // Off again: back to nothing chosen; one project enables Add.
        QVERIFY(QMetaObject::invokeMethod(findChildShown(form, "goalScopeAllWork"), "clicked"));
        QTRY_VERIFY(!add->property("enabled").toBool());
        QVERIFY(QMetaObject::invokeMethod(findChildShown(form, "goalScopeOption_include_study"), "clicked"));
        QTRY_VERIFY(add->property("enabled").toBool());
        // An outside project: Other project… shows it; picking it says the
        // server adds it to the horizon.
        QVERIFY(QMetaObject::invokeMethod(findChildShown(form, "goalScopeOther_include"), "clicked"));
        QTRY_VERIFY(findChildShown(form, "goalScopeOption_include_fitness"));
        QVERIFY(QMetaObject::invokeMethod(findChildShown(form, "goalScopeOption_include_fitness"), "clicked"));
        QTRY_VERIFY(findChildShown(form, "goalScopeOutsideNote"));
        QCOMPARE(findChildShown(form, "goalScopeOutsideNote")->property("text").toString(),
                 QString("Fitness is not on this horizon yet: saving adds it to the horizon's projects."));
        QVERIFY(!findChildShown(form, "goalScopeOther_include"));   // stays open while one is chosen
        scrollTo(form);
        shotWindow(window, "goal-form-outside-project.png");
        QVERIFY(QMetaObject::invokeMethod(add, "clicked"));
        QTRY_COMPARE(requestCount(daemon, "goal.add"), adds + 1);
        QJsonObject params = lastRequest(daemon, "goal.add").value("params").toObject();
        QCOMPARE(params.value("horizon_id").toString(), QString("h2"));
        QCOMPARE(params.value("include").toArray(),
                 (QJsonArray{QJsonObject{{"project_id", "study"}}, QJsonObject{{"project_id", "fitness"}}}));
        QVERIFY(!params.contains("all_work"));
        QTRY_VERIFY(!firstShown(window, "horizonGoalForm_h2"));
        leave();

        // A horizon without projects starts empty: the user must choose.
        edit("h3");
        QTRY_VERIFY(firstShown(window, "horizonAddGoal_h3"));
        QVERIFY(QMetaObject::invokeMethod(firstShown(window, "horizonAddGoal_h3"), "clicked"));
        QTRY_VERIFY(firstShown(window, "horizonGoalForm_h3"));
        form = firstShown(window, "horizonGoalForm_h3");
        add = findChildShown(form, "goalAddButton");
        findChildShown(form, "goalNewTarget")->setProperty("text", "30");
        QVERIFY(findChildShown(form, "goalScopeChooser_include"));
        QVERIFY(findChildShown(form, "goalScopeOther_include"));
        for (const char *name : {"goalScopeOption_include_quran", "goalScopeOption_include_study", "goalScopeOption_include_fitness"})
            QVERIFY2(!findChildShown(form, name), name);
        QVERIFY(findChildShown(form, "goalScopeHint"));
        QVERIFY(!add->property("enabled").toBool());
        scrollTo(form);
        shotWindow(window, "goal-form-empty-horizon.png");
        // An explicit All work is sent as `all_work: true`, the not-work
        // prefill left to the server; never a silent all work.
        QVERIFY(QMetaObject::invokeMethod(findChildShown(form, "goalScopeAllWork"), "clicked"));
        QTRY_VERIFY(add->property("enabled").toBool());
        QVERIFY(QMetaObject::invokeMethod(add, "clicked"));
        QTRY_COMPARE(requestCount(daemon, "goal.add"), adds + 2);
        params = lastRequest(daemon, "goal.add").value("params").toObject();
        QCOMPARE(params.value("horizon_id").toString(), QString("h3"));
        QVERIFY(params.value("all_work").toBool());
        QVERIFY(!params.contains("include") && !params.contains("exclude"));
    }
    void themeFallbackAndAccent() {
        QTemporaryDir dir; Theme fallback(dir.path()); QCOMPARE(fallback.accent(),QString("#FFD60A")); QCOMPARE(fallback.accentForeground(),QString("black"));
        QDir(dir.path()).mkpath("theme"); write(dir.filePath("theme/colors.toml"),"accent = \"#112233\"\n"); Theme themed(dir.path()); QCOMPARE(themed.accent(),QString("#112233")); QCOMPARE(themed.accentForeground(),QString("white"));
    }
    void translatorFallback() {
        QTemporaryDir dir; Translator t(dir.filePath("language"),dir.path()); QCOMPARE(t.language(),QString("en")); QVERIFY(t.translate("Main","Missing").isNull());
        write(dir.filePath("language"),"pt-BR\n"); write(dir.filePath("en.json"),R"({"Save":"Save"})"); write(dir.filePath("pt.json"),R"({"Save":"Guardar"})"); Translator pt(dir.filePath("language"),dir.path()); QCOMPARE(pt.translate("Main","Save"),QString("Guardar"));
    }
};
QTEST_MAIN(SalahAppTests)
#include "salah_app_tests.moc"
