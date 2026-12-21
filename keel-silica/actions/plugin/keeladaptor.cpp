// SPDX-FileCopyrightText: 2026 Patrick Quinn
// SPDX-License-Identifier: MIT

#include "keeladaptor.h"

#include "keelcall.h"
#include "keelcallertrust.h"
#include "keelregistry.h"

#include <QCoreApplication>
#include <QDBusConnection>
#include <QDBusConnectionInterface>
#include <QDBusReply>
#include <QDebug>
#include <QJsonArray>
#include <QJsonDocument>
#include <QJsonObject>

namespace {

QString compact(const QJsonValue &value)
{
    if (value.isObject())
        return QString::fromUtf8(QJsonDocument(value.toObject()).toJson(QJsonDocument::Compact));
    if (value.isArray())
        return QString::fromUtf8(QJsonDocument(value.toArray()).toJson(QJsonDocument::Compact));
    return QStringLiteral("{}");
}

QString errorName(const QString &code)
{
    return QStringLiteral("org.shipwright.Keel.Actions.Error.") + code;
}

} // namespace

KeelActionsAdaptor::KeelActionsAdaptor(KeelActionRegistry *registry)
    : QObject(registry)
    , m_registry(registry)
{
    m_idle.setSingleShot(true);
    bool ok = false;
    const int idleMs = qEnvironmentVariableIntValue("KEEL_ACTIONS_IDLE_MS", &ok);
    m_idle.setInterval(ok && idleMs > 0 ? idleMs : DefaultIdleMs);
    connect(&m_idle, &QTimer::timeout, this, [this]() {
        if (m_inFlight > 0) {
            m_idle.start();
            return;
        }
        qInfo("Keel.Actions: idle in headless mode, quitting");
        QCoreApplication::quit();
    });
    connect(registry, &KeelActionRegistry::activity, this, &KeelActionsAdaptor::touch);
    m_callers.setConnection(QDBusConnection::sessionBus());
    m_callers.setWatchMode(QDBusServiceWatcher::WatchForUnregistration);
    connect(&m_callers, &QDBusServiceWatcher::serviceUnregistered, this, [this](const QString &name) {
        m_callers.removeWatchedService(name);
        m_vouched.remove(name);
    });
    // app.show made the app an ordinary one: it no longer quits when idle.
    connect(registry, &KeelActionRegistry::headlessChanged, this, [this]() {
        if (!m_registry->headless())
            m_idle.stop();
    });
}

bool KeelActionsAdaptor::start()
{
    QDBusConnection bus = QDBusConnection::sessionBus();
    if (!bus.isConnected()) {
        qWarning("Keel.Actions: no session bus; actions are not served");
        return false;
    }
    if (!bus.registerObject(QString::fromLatin1(Path), this, QDBusConnection::ExportAllSlots)) {
        qWarning("Keel.Actions: cannot register %s", Path);
        return false;
    }
    const QString name = m_registry->appId();
    if (!m_registry->headless()) {
        // The instance this one replaced can hold the name until its
        // connection closes: queued, the name comes then.
        const QDBusReply<QDBusConnectionInterface::RegisterServiceReply> reply = bus.interface()->registerService(
            name, QDBusConnectionInterface::QueueService, QDBusConnectionInterface::DontAllowReplacement);
        if (reply.isValid() && reply.value() != QDBusConnectionInterface::ServiceNotRegistered)
            return true;
        qWarning().noquote() << "Keel.Actions: cannot own" << name << "on the session bus:" << reply.error().message();
        return false;
    }
    if (!bus.registerService(name)) {
        qWarning().noquote() << "Keel.Actions: cannot own" << name << "on the session bus:" << bus.lastError().message();
        if (m_registry->headless()) {
            // Another instance serves the name; this one has nothing to do.
            QMetaObject::invokeMethod(QCoreApplication::instance(), "quit", Qt::QueuedConnection);
        }
        return false;
    }
    touch();
    return true;
}

void KeelActionsAdaptor::touch()
{
    if (m_registry->headless())
        m_idle.start();
}

// Whether `sender` may say the person started a request (keelcallertrust.h).
// A sandboxed app cannot inspect the sender's process, so the shell answers,
// once per name.
bool KeelActionsAdaptor::speaksForPerson(const QString &sender)
{
    QDBusConnection bus = QDBusConnection::sessionBus();
    if (sender == bus.baseService())
        return true;
    if (KeelCallerTrust::inInitialPidNamespace()) {
        const QDBusReply<uint> pid = bus.interface()->servicePid(sender);
        return pid.isValid() && KeelCallerTrust::isTrusted(pid.value());
    }
    const auto known = m_vouched.constFind(sender);
    if (known != m_vouched.cend())
        return *known;
    // Watched before asking, so a name that leaves meanwhile is still forgotten.
    m_callers.addWatchedService(sender);
    QDBusMessage ask = QDBusMessage::createMethodCall(QStringLiteral("org.marathonos.Shell"),
                                                      QStringLiteral("/org/marathonos/Shell/Permissions"),
                                                      QStringLiteral("org.marathonos.Shell.Permissions1"),
                                                      QStringLiteral("SpeaksForPerson"));
    ask << sender;
    const QDBusReply<bool> vouched = bus.call(ask, QDBus::Block, ShellTimeoutMs);
    if (!vouched.isValid()) {
        qWarning().noquote() << "Keel.Actions: the shell cannot say whether" << sender
                             << "speaks for the person:" << vouched.error().message();
        m_callers.removeWatchedService(sender);
        return false;
    }
    m_vouched.insert(sender, vouched.value());
    return vouched.value();
}

// The options the app acts on, as far as the caller may give them:
// userInitiated only from a sender that speaks for the person, identified
// by the bus, never by the call.
QVariantMap KeelActionsAdaptor::trustedOptions(const QVariantMap &options, const QDBusMessage &message)
{
    QVariantMap out;
    if (!options.value(QStringLiteral("userInitiated")).toBool())
        return out;
    if (speaksForPerson(message.service())) {
        out.insert(QStringLiteral("userInitiated"), true);
    } else {
        qInfo().noquote() << "Keel.Actions: userInitiated from" << message.service()
                          << "is not believed: only Pilot, keel-mcp and the app itself may say the person started a request";
    }
    return out;
}

void KeelActionsAdaptor::answer(KeelCall *call, const QDBusMessage &message)
{
    ++m_inFlight;
    message.setDelayedReply(true);
    const auto send = [this, call, message]() {
        --m_inFlight;
        const QDBusMessage reply = call->succeeded()
            ? message.createReply(compact(call->jsonResult()))
            : message.createErrorReply(errorName(call->errorCode()), call->errorMessage());
        QDBusConnection::sessionBus().send(reply);
        call->deleteLater();
        touch();
    };
    if (call->isFinished())
        send();
    else
        connect(call, &KeelCall::completed, this, send);
}

QString KeelActionsAdaptor::Describe()
{
    touch();
    return compact(m_registry->effectiveManifest());
}

QString KeelActionsAdaptor::Invoke(const QString &action, const QString &arguments, const QVariantMap &options,
                                   const QDBusMessage &message)
{
    QJsonParseError error{};
    const QJsonDocument doc = QJsonDocument::fromJson(arguments.toUtf8(), &error);
    if (!doc.isObject()) {
        message.setDelayedReply(true);
        QDBusConnection::sessionBus().send(message.createErrorReply(
            errorName(KeelCall::InvalidArguments), QStringLiteral("arguments must be a JSON object")));
        return {};
    }
    answer(m_registry->invoke(action, doc.object().toVariantMap(), trustedOptions(options, message)), message);
    return {};
}

QString KeelActionsAdaptor::GetEntity(const QString &type, const QString &id, const QDBusMessage &message)
{
    answer(m_registry->getEntity(type, id), message);
    return {};
}

QString KeelActionsAdaptor::FindEntities(const QString &type, const QString &query, uint limit,
                                         const QDBusMessage &message)
{
    answer(m_registry->findEntities(type, query, static_cast<int>(qMin<uint>(limit, 1000))), message);
    return {};
}

QString KeelActionsAdaptor::GetContext()
{
    touch();
    return compact(m_registry->context());
}
