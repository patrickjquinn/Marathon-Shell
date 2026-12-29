#ifndef BB_SYSTEM_INVOKE_H
#define BB_SYSTEM_INVOKE_H

#include <bb/cascades/action.h>
#include <bb/global.h>
#include <QStringList>
#include <QVariantMap>

namespace bb::system {

    BB_ENUM(InvokeReplyError, None, NotConnected, NoTarget, BadRequest, Target, TargetNotOwned,
            Internal);
    BB_ENUM(ApplicationStartupMode, LaunchApplication, InvokeApplication, InvokeCard, InvokeViewer,
            InvokeHeadless);

    class BB_EXPORT InvokeTarget {
        Q_GADGET
      public:
        enum Type {
            Unspecified = 0,
            Application = 1,
            Card        = 2,
            Viewer      = 4,
            Service     = 8,
            Headless    = 16,
            Self        = 32
        };
        Q_DECLARE_FLAGS(Types, Type)
        Q_FLAG(Types)
    };

    // What one app asks another to do, by BlackBerry 10's action names.
    class BB_EXPORT InvokeRequest {
        Q_GADGET
        Q_PROPERTY(QString target READ target WRITE setTarget)
        Q_PROPERTY(QString action READ action WRITE setAction)
        Q_PROPERTY(QString mimeType READ mimeType WRITE setMimeType)
        Q_PROPERTY(QUrl uri READ uri WRITE setUri)
        Q_PROPERTY(QByteArray data READ data WRITE setData)
        Q_PROPERTY(QVariantMap metadata READ metadata WRITE setMetadata)

      public:
        InvokeRequest() = default;
        QString target() const {
            return m_target;
        }
        void setTarget(const QString &target) {
            m_target = target;
        }
        QString action() const {
            return m_action;
        }
        void setAction(const QString &action) {
            m_action = action;
        }
        QString mimeType() const {
            return m_mimeType;
        }
        void setMimeType(const QString &mimeType) {
            m_mimeType = mimeType;
        }
        QUrl uri() const {
            return m_uri;
        }
        void setUri(const QUrl &uri) {
            m_uri = uri;
        }
        void setUri(const QString &uri) {
            m_uri = QUrl(uri);
        }
        void setUri(const char *uri) {
            m_uri = QUrl(QString::fromUtf8(uri));
        }
        QByteArray data() const {
            return m_data;
        }
        void setData(const QByteArray &data) {
            m_data = data;
        }
        QVariantMap metadata() const {
            return m_metadata;
        }
        void setMetadata(const QVariantMap &metadata) {
            m_metadata = metadata;
        }
        QString source() const {
            return {};
        }
        // The kinds of app to choose among; Marathon has one kind.
        void setTargetTypes(InvokeTarget::Types) {}

      private:
        QString     m_target, m_action, m_mimeType;
        QUrl        m_uri;
        QByteArray  m_data;
        QVariantMap m_metadata;
    };

    class BB_EXPORT InvokeReply : public QObject {
        Q_OBJECT
        Q_PROPERTY(bb::system::InvokeReplyError::Type error READ error CONSTANT)
      public:
        explicit InvokeReply(QObject *parent = nullptr)
            : QObject(parent) {}
        InvokeReplyError::Type error() const {
            return m_error;
        }
        int errorCode() const {
            return m_error;
        }
        bool isFinished() const {
            return m_finished;
        }
        void finish(InvokeReplyError::Type error);

      Q_SIGNALS:
        void finished();

      private:
        InvokeReplyError::Type m_error    = InvokeReplyError::None;
        bool                   m_finished = false;
    };

    class BB_EXPORT InvokeTargetReply : public InvokeReply {
        Q_OBJECT
      public:
        using InvokeReply::InvokeReply;
        QString target() const {
            return {};
        }
    };

    class BB_EXPORT CardDoneMessage {
        Q_GADGET
        Q_PROPERTY(QString reason READ reason WRITE setReason)
        Q_PROPERTY(QString data READ data WRITE setData)
        Q_PROPERTY(QString dataType READ dataType WRITE setDataType)
      public:
        QString reason() const {
            return m_reason;
        }
        void setReason(const QString &reason) {
            m_reason = reason;
        }
        QString data() const {
            return m_data;
        }
        void setData(const QString &data) {
            m_data = data;
        }
        QString dataType() const {
            return m_dataType;
        }
        void setDataType(const QString &type) {
            m_dataType = type;
        }

      private:
        QString m_reason, m_data, m_dataType;
    };

    class BB_EXPORT CardResizeMessage {
        Q_GADGET
    };

    // Opens links and files in the app that takes them, and shares through
    // Marathon's share sheet. Marathon has no cards: a card's request opens
    // the app itself.
    class BB_EXPORT InvokeManager : public QObject {
        Q_OBJECT
        Q_PROPERTY(bb::system::ApplicationStartupMode::Type startupMode READ startupMode CONSTANT)
      public:
        explicit InvokeManager(QObject *parent = nullptr);

        Q_INVOKABLE bb::system::InvokeTargetReply *invoke(const bb::system::InvokeRequest &request);
        ApplicationStartupMode::Type               startupMode() const;
        void                                       sendCardDone(const CardDoneMessage &message);
        void                                       closeChildCard();

      Q_SIGNALS:
        // The app was started, or brought forward, to open something.
        void invoked(const bb::system::InvokeRequest &request);
        void childCardDone(const bb::system::CardDoneMessage &message);
        void cardPooled(const bb::system::CardDoneMessage &message);
        void cardResizeRequested(const bb::system::CardResizeMessage &message);
    };

}

Q_DECLARE_METATYPE(bb::system::InvokeRequest)
Q_DECLARE_METATYPE(bb::system::CardDoneMessage)

#endif
