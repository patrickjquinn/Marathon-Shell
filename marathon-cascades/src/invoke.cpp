#include <bb/cascades/invocation.h>
#include <bb/system/clipboard.h>
#include <bb/system/invoke.h>
#include "runtime.h"

#include <QClipboard>
#include <QCoreApplication>
#include <QDBusConnection>
#include <QDBusMessage>
#include <QDBusPendingCallWatcher>
#include <QDBusPendingReply>
#include <QDBusUnixFileDescriptor>
#include <QDesktopServices>
#include <QFile>
#include <QFileInfo>
#include <QGuiApplication>
#include <QMetaMethod>
#include <QMimeData>
#include <QMimeDatabase>
#include <QTimer>

namespace bb::system {

    void InvokeReply::finish(InvokeReplyError::Type error) {
        m_error    = error;
        m_finished = true;
        Q_EMIT finished();
    }

    namespace {
        // Files and text go to the shell's share sheet, which offers the apps
        // that take them.
        void share(const InvokeRequest &request, InvokeTargetReply *reply) {
            QVariantList resources;
            QString      type = request.mimeType();
            const QUrl   uri  = cascades::Runtime::resolve(request.uri());
            if (uri.isLocalFile()) {
                QFile file(uri.toLocalFile());
                if (!file.open(QIODevice::ReadOnly)) {
                    qCWarning(lcCascades).noquote()
                        << "cannot share" << file.fileName() << file.errorString();
                    QTimer::singleShot(0, reply,
                                       [reply] { reply->finish(InvokeReplyError::BadRequest); });
                    return;
                }
                if (type.isEmpty() || type == u"application/octet-stream")
                    type = QMimeDatabase().mimeTypeForFile(file.fileName()).name();
                resources << QVariantMap{
                    {QStringLiteral("name"), QFileInfo(file).fileName()},
                    {QStringLiteral("type"), type},
                    {QStringLiteral("fileDescriptor"),
                     QVariant::fromValue(QDBusUnixFileDescriptor(file.handle()))}};
            } else {
                const QString text =
                    request.data().isEmpty() ? uri.toString() : QString::fromUtf8(request.data());
                resources << QVariantMap{{QStringLiteral("type"), QStringLiteral("text/plain")},
                                         {QStringLiteral("data"), text}};
                type = QStringLiteral("text/plain");
            }
            QDBusMessage call = QDBusMessage::createMethodCall(
                QStringLiteral("org.sailfishos.share"), QStringLiteral("/"),
                QStringLiteral("org.sailfishos.share"), QStringLiteral("share"));
            call << QVariantMap{{QStringLiteral("mimeType"), type},
                                {QStringLiteral("resources"), resources}};
            auto *watcher =
                new QDBusPendingCallWatcher(QDBusConnection::sessionBus().asyncCall(call), reply);
            QObject::connect(watcher, &QDBusPendingCallWatcher::finished, reply, [reply, watcher] {
                const QDBusPendingReply<> answer = *watcher;
                if (answer.isError())
                    qCWarning(lcCascades).noquote() << "cannot share:" << answer.error().message();
                reply->finish(answer.isError() ? InvokeReplyError::NoTarget :
                                                 InvokeReplyError::None);
            });
        }

        // The link that asks for the same as a request.
        QUrl linkFor(const InvokeRequest &request) {
            const QUrl uri = cascades::Runtime::resolve(request.uri());
            if (!uri.isEmpty() && uri.scheme() != u"pim")
                return uri;
            const QString data = QString::fromUtf8(request.data());
            if (data.startsWith(u"mailto:") || data.startsWith(u"tel:") ||
                data.startsWith(u"sms:") || data.startsWith(u"http"))
                return QUrl(data);
            if (request.target().contains(u"email") || request.action().contains(u"SENDEMAIL")) {
                QUrl mail(QStringLiteral("mailto:"));
                if (!data.isEmpty())
                    mail.setQuery(QStringLiteral("body=") +
                                  QString::fromUtf8(QUrl::toPercentEncoding(data)));
                return mail;
            }
            return {};
        }
    }

    InvokeManager::InvokeManager(QObject *parent)
        : QObject(parent) {
        // What the app was started to open, told once, to the first manager.
        static bool told = false;
        if (startupMode() == ApplicationStartupMode::LaunchApplication || std::exchange(told, true))
            return;
        InvokeRequest request;
        request.setAction(QStringLiteral("bb.action.OPEN"));
        const QString what = QCoreApplication::arguments().at(1);
        request.setUri(what.startsWith(u'/') ? QUrl::fromLocalFile(what) : QUrl(what));
        if (request.uri().isLocalFile())
            request.setMimeType(
                QMimeDatabase().mimeTypeForFile(request.uri().toLocalFile()).name());
        QMetaObject::invokeMethod(
            this, [this, request] { Q_EMIT invoked(request); }, Qt::QueuedConnection);
    }

    InvokeTargetReply *InvokeManager::invoke(const InvokeRequest &request) {
        auto *reply = new InvokeTargetReply(this);
        if (request.action() == u"bb.action.SHARE") {
            share(request, reply);
            return reply;
        }
        const QUrl link  = linkFor(request);
        const auto error = link.isEmpty()   ? InvokeReplyError::NoTarget :
            QDesktopServices::openUrl(link) ? InvokeReplyError::None :
                                              InvokeReplyError::NoTarget;
        if (error != InvokeReplyError::None)
            qCWarning(lcCascades).noquote() << "nothing on Marathon takes" << request.action()
                                            << request.target() << request.uri().toString();
        QTimer::singleShot(0, reply, [reply, error] { reply->finish(error); });
        return reply;
    }

    ApplicationStartupMode::Type InvokeManager::startupMode() const {
        return QCoreApplication::arguments().size() > 1 ?
            ApplicationStartupMode::InvokeApplication :
            ApplicationStartupMode::LaunchApplication;
    }

    void InvokeManager::sendCardDone(const CardDoneMessage &) {
        cascades::Runtime::unsupported("InvokeManager::sendCardDone (Marathon has no cards)");
    }

    void InvokeManager::closeChildCard() {
        cascades::Runtime::unsupported("InvokeManager::closeChildCard (Marathon has no cards)");
    }

    bool Clipboard::insert(const QString &type, const QByteArray &data) {
        QClipboard *clipboard = QGuiApplication::clipboard();
        auto       *mime      = new QMimeData;
        if (const QMimeData *there = clipboard->mimeData())
            for (const QString &format : there->formats())
                mime->setData(format, there->data(format));
        if (type == u"text/plain")
            mime->setText(QString::fromUtf8(data));
        else if (type == u"text/html")
            mime->setHtml(QString::fromUtf8(data));
        else
            mime->setData(type, data);
        clipboard->setMimeData(mime);
        return true;
    }

    QByteArray Clipboard::value(const QString &type) const {
        const QMimeData *mime = QGuiApplication::clipboard()->mimeData();
        if (!mime)
            return {};
        return type == u"text/plain" ? mime->text().toUtf8() : mime->data(type);
    }

    bool Clipboard::contains(const QString &type) const {
        const QMimeData *mime = QGuiApplication::clipboard()->mimeData();
        return mime && mime->hasFormat(type);
    }

    bool Clipboard::clear() {
        QGuiApplication::clipboard()->clear();
        return true;
    }

    bool Clipboard::remove(const QString &type) {
        const QMimeData *there = QGuiApplication::clipboard()->mimeData();
        if (!there || !there->hasFormat(type))
            return false;
        auto *mime = new QMimeData;
        for (const QString &format : there->formats())
            if (format != type)
                mime->setData(format, there->data(format));
        QGuiApplication::clipboard()->setMimeData(mime);
        return true;
    }

}

namespace bb::cascades {

    InvokeQuery::InvokeQuery(QObject *parent)
        : BaseObject(parent) {
        connect(this, &InvokeQuery::mimeTypeChanged, this, &InvokeQuery::queryChanged);
        connect(this, &InvokeQuery::invokeActionIdChanged, this, &InvokeQuery::queryChanged);
        connect(this, &InvokeQuery::invokeTargetIdChanged, this, &InvokeQuery::queryChanged);
        connect(this, &InvokeQuery::dataChanged, this, &InvokeQuery::queryChanged);
        connect(this, &InvokeQuery::uriChanged, this, &InvokeQuery::queryChanged);
    }

    namespace {
        bb::system::InvokeTargetReply *send(QObject *sender, const InvokeQuery *query,
                                            const QVariant &data) {
            bb::system::InvokeRequest request;
            request.setAction(query->invokeActionId());
            request.setTarget(query->invokeTargetId());
            request.setMimeType(query->mimeType());
            request.setUri(query->uri());
            const QVariant own = data.isValid() ? data : query->data();
            request.setData(own.metaType() == QMetaType::fromType<QByteArray>() ?
                                own.toByteArray() :
                                own.toString().toUtf8());
            return (new bb::system::InvokeManager(sender))->invoke(request);
        }
    }

    Invocation::Invocation(QObject *parent)
        : UIObject(parent)
        , m_query(new InvokeQuery(this)) {}

    Invocation *Invocation::create(InvokeQuery *query) {
        auto *invocation = new Invocation;
        // Armed once whoever made it can hear of it.
        QMetaObject::invokeMethod(
            invocation,
            [invocation, query] {
                invocation->setQuery(query);
                invocation->arm();
            },
            Qt::QueuedConnection);
        return invocation;
    }

    void Invocation::setQuery(InvokeQuery *query) {
        if (m_query == query)
            return;
        m_query = query;
        if (query && !query->parent())
            query->setParent(this);
        Q_EMIT queryChanged(query);
    }

    void Invocation::componentComplete() {
        UIObject::componentComplete();
        QMetaObject::invokeMethod(this, &Invocation::arm, Qt::QueuedConnection);
    }

    void Invocation::arm() {
        connect(m_query, &InvokeQuery::updated, this, &Invocation::armed);
        Q_EMIT armed();
    }

    void Invocation::trigger(const QString &invokeActionId) {
        if (!invokeActionId.isEmpty())
            m_query->setInvokeActionId(invokeActionId);
        connect(send(this, m_query, {}), &bb::system::InvokeReply::finished, this,
                &Invocation::finished);
    }

    InvokeActionItem::InvokeActionItem(QObject *parent)
        : ActionItem(parent)
        , m_query(new InvokeQuery(this)) {
        setTitle(tr("Share"));
        connect(this, &InvokeActionItem::handlerChanged, this, [this](InvokeHandler *handler) {
            if (handler)
                connect(handler, &InvokeHandler::confirmed, this, &InvokeActionItem::send);
        });
    }

    InvokeActionItem *InvokeActionItem::create(InvokeQuery *query) {
        auto *item = new InvokeActionItem;
        item->setQuery(query);
        return item;
    }

    void InvokeActionItem::setQuery(InvokeQuery *query) {
        if (m_query == query)
            return;
        m_query = query;
        if (query && !query->parent())
            query->setParent(this);
        Q_EMIT queryChanged(query);
    }

    void InvokeActionItem::trigger() {
        if (!isEnabled())
            return;
        // Handlers fill in what is to be shared.
        Q_EMIT triggered();
        if (handler())
            Q_EMIT handler()->invoking();
        else
            send();
    }

    void InvokeActionItem::send() {
        bb::cascades::send(this, m_query, data());
    }

}
