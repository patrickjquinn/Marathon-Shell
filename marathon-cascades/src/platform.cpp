#include <bb/application.h>
#include <bb/device/device.h>
#include <bb/platform/notification.h>
#include "runtime.h"

#include <QDBusConnection>
#include <QDBusMessage>
#include <QDBusPendingCallWatcher>
#include <QDBusPendingReply>
#include <QDir>
#include <QFile>
#include <QGuiApplication>
#include <QHash>
#include <QInputDevice>
#include <QScreen>
#include <QUuid>

namespace bb::platform {

    namespace {
        // The notifications of this run, by key.
        QHash<QString, uint> &shown() {
            static QHash<QString, uint> ids;
            return ids;
        }

        QDBusMessage call(const QString &method) {
            return QDBusMessage::createMethodCall(QStringLiteral("org.freedesktop.Notifications"),
                                                  QStringLiteral("/org/freedesktop/Notifications"),
                                                  QStringLiteral("org.freedesktop.Notifications"),
                                                  method);
        }

        void close(uint id) {
            QDBusConnection::sessionBus().asyncCall(call(QStringLiteral("CloseNotification"))
                                                    << id);
        }
    }

    Notification::Notification(QObject *parent)
        : Notification(QUuid::createUuid().toString(), parent) {}

    Notification::Notification(const QString &key, QObject *parent)
        : QObject(parent)
        , m_key(key) {}

    void Notification::notify() {
        const bb::ApplicationInfo app;
        QDBusMessage              message = call(QStringLiteral("Notify"));
        QVariantMap               hints{{QStringLiteral("desktop-entry"), app.id()}};
        if (!category().isEmpty())
            hints.insert(QStringLiteral("category"), category());
        const QUrl icon = cascades::Runtime::resolve(iconUrl());
        message << app.title() << shown().value(m_key)
                << (icon.isEmpty() ? app.id() : icon.toString()) << title() << body()
                << QStringList{QStringLiteral("default"), QString()} << hints << -1;
        auto *watcher =
            new QDBusPendingCallWatcher(QDBusConnection::sessionBus().asyncCall(message), this);
        connect(watcher, &QDBusPendingCallWatcher::finished, this, [this, watcher] {
            const QDBusPendingReply<uint> reply = *watcher;
            watcher->deleteLater();
            if (reply.isError()) {
                qCWarning(lcCascades).noquote() << "cannot notify:" << reply.error().message();
                Q_EMIT error(NotificationError::Internal);
            } else {
                shown().insert(m_key, reply.value());
            }
        });
    }

    void Notification::deleteFromInbox() {
        deleteFromInbox(m_key);
    }

    void Notification::deleteFromInbox(const QString &key) {
        if (const uint id = shown().take(key))
            close(id);
    }

    void Notification::deleteAllFromInbox() {
        const auto ids = std::exchange(shown(), {});
        for (const uint id : ids)
            close(id);
    }

    void Notification::clearEffects() {
        cascades::Runtime::unsupported("Notification::clearEffects (the shell ends sounds itself)");
    }

    void Notification::clearEffectsForAll() {
        cascades::Runtime::unsupported("Notification::clearEffects (the shell ends sounds itself)");
    }

}

namespace bb::device {

    DisplayInfo::DisplayInfo(QObject *parent)
        : QObject(parent) {
        connect(QGuiApplication::primaryScreen(), &QScreen::geometryChanged, this,
                [this] { Q_EMIT pixelSizeChanged(pixelSize()); });
    }

    DisplayInfo::DisplayInfo(int, QObject *parent)
        : DisplayInfo(parent) {}

    QSize DisplayInfo::pixelSize() const {
        return QGuiApplication::primaryScreen()->size();
    }

    QSizeF DisplayInfo::physicalSize() const {
        return QGuiApplication::primaryScreen()->physicalSize();
    }

    QSizeF DisplayInfo::resolution() const {
        const QScreen *screen = QGuiApplication::primaryScreen();
        return QSizeF(screen->physicalDotsPerInchX(), screen->physicalDotsPerInchY()) / 0.0254;
    }

    DisplayAspectType::Type DisplayInfo::aspectType() const {
        const QSize size = pixelSize();
        return size.width() == size.height() ? DisplayAspectType::Square :
            size.width() > size.height()     ? DisplayAspectType::Landscape :
                                               DisplayAspectType::Portrait;
    }

    QString HardwareInfo::modelName() const {
        QFile model(QStringLiteral("/proc/device-tree/model"));
        return model.open(QIODevice::ReadOnly) ?
            QString::fromUtf8(model.readAll()).remove(QChar::Null) :
            QSysInfo::prettyProductName();
    }

    QString HardwareInfo::deviceName() const {
        return QSysInfo::machineHostName();
    }

    bool HardwareInfo::isPhysicalKeyboardDevice() const {
        const auto devices = QInputDevice::devices();
        return std::any_of(devices.begin(), devices.end(), [](const QInputDevice *device) {
            return device->type() == QInputDevice::DeviceType::Keyboard;
        });
    }

    void VibrationController::start(int, int) {
        cascades::Runtime::unsupported("VibrationController");
    }

}
