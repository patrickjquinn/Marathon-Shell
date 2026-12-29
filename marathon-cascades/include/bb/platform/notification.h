#ifndef BB_PLATFORM_NOTIFICATION_H
#define BB_PLATFORM_NOTIFICATION_H

#include <bb/global.h>
#include <bb/system/invoke.h>
#include <QDateTime>

namespace bb::platform {

    BB_ENUM(NotificationPriorityPolicy, Default, AlwaysAllow);
    BB_ENUM(NotificationError, None, Internal, InvalidParameter, Busy);

    // One entry in Marathon's Hub, by the desktop's notification service.
    class BB_EXPORT Notification : public QObject {
        Q_OBJECT
        BB_PROP(QString, title, Title, {});
        BB_PROP(QString, body, Body, {});
        BB_PROP(QString, category, Category, {});
        BB_PROP(QUrl, iconUrl, IconUrl, {});
        BB_PROP(QUrl, soundUrl, SoundUrl, {});
        BB_PROP(QDateTime, timestamp, Timestamp, {});
        BB_PROP(QString, type, Type, {});

      public:
        explicit Notification(QObject *parent = nullptr);
        // Notifications with one key replace each other.
        explicit Notification(const QString &key, QObject *parent = nullptr);
        QString key() const {
            return m_key;
        }
        void setKey(const QString &key) {
            m_key = key;
        }
        void setInvokeRequest(const bb::system::InvokeRequest &request) {
            m_request = request;
        }
        Q_INVOKABLE void notify();
        Q_INVOKABLE void deleteFromInbox();
        static void      deleteFromInbox(const QString &key);
        static void      deleteAllFromInbox();
        void             clearEffects();
        static void      clearEffectsForAll();

      Q_SIGNALS:
        void error(bb::platform::NotificationError::Type error);

      private:
        QString                   m_key;
        bb::system::InvokeRequest m_request;
    };

    class BB_EXPORT PlatformInfo : public QObject {
        Q_OBJECT
        Q_PROPERTY(QString osVersion READ osVersion CONSTANT)
      public:
        explicit PlatformInfo(QObject *parent = nullptr)
            : QObject(parent) {}
        // The Cascades level this library follows, not Marathon's version:
        // apps compare it to choose an API.
        Q_INVOKABLE QString osVersion() const {
            return QStringLiteral("10.3.3");
        }
    };

}

#endif
