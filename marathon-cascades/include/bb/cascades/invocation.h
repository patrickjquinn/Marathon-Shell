#ifndef BB_CASCADES_INVOCATION_H
#define BB_CASCADES_INVOCATION_H

#include <bb/cascades/action.h>

namespace bb::cascades {

    class BB_EXPORT InvokeQuery : public BaseObject {
        Q_OBJECT
        BB_PROP(QString, mimeType, MimeType, {});
        BB_PROP(QString, invokeActionId, InvokeActionId, {});
        BB_PROP(QString, invokeTargetId, InvokeTargetId, {});
        BB_PROP(QVariant, data, DataVariant, {});
        BB_PROP(QUrl, uri, Uri, {});
        BB_PROP(QVariantMap, metadata, Metadata, {});
        BB_PROP(int, invokerIncluded, InvokerIncluded, 0);

      public:
        explicit InvokeQuery(QObject *parent = nullptr);
        void setData(const QByteArray &data) {
            setDataVariant(data);
        }
        void setUri(const QString &uri) {
            setUri(QUrl(uri));
        }
        // Applies the changes made since the query was armed.
        Q_INVOKABLE void updateQuery() {
            Q_EMIT updated();
        }

      Q_SIGNALS:
        void queryChanged();
        void updated();

        BB_BUILDER(InvokeQuery, BaseObject) {
            BB_BUILDER_BODY(BaseObject) BB_BUILD(mimeType, const QString &, setMimeType)
                BB_BUILD(invokeActionId, const QString &, setInvokeActionId)
                    BB_BUILD(invokeTargetId, const QString &, setInvokeTargetId)
                        BB_BUILD(data, const QByteArray &, setData)
                            BB_BUILD(uri, const QUrl &, setUri)
                                BB_BUILD(metadata, const QVariantMap &, setMetadata)
        };
        BB_BUILDER_END(InvokeQuery);
        BB_CREATE(InvokeQuery)
    };

    // A query ready to be sent off with trigger().
    class BB_EXPORT Invocation : public UIObject {
        Q_OBJECT
        Q_PROPERTY(bb::cascades::InvokeQuery *query READ query WRITE setQuery NOTIFY queryChanged)
      public:
        explicit Invocation(QObject *parent = nullptr);
        static Invocation *create(InvokeQuery *query);
        InvokeQuery       *query() const {
            return m_query;
        }
        void             setQuery(bb::cascades::InvokeQuery *query);
        Q_INVOKABLE void trigger(const QString &invokeActionId);
        void             componentComplete() override;

      Q_SIGNALS:
        void queryChanged(bb::cascades::InvokeQuery *query);
        void armed();
        void finished();
        void initFailed(int error);

      private:
        void         arm();
        InvokeQuery *m_query;
    };

    class BB_EXPORT InvokeHandler : public UIObject {
        Q_OBJECT
      public:
        explicit InvokeHandler(QObject *parent = nullptr)
            : UIObject(parent) {}
        // Sends the invocation that onInvoking prepared.
        Q_INVOKABLE void confirm() {
            Q_EMIT confirmed();
        }
        Q_INVOKABLE void cancel() {}

      Q_SIGNALS:
        void invoking();
        void confirmed();
    };

    // An action whose work another app does.
    class BB_EXPORT InvokeActionItem : public ActionItem {
        Q_OBJECT
        Q_PROPERTY(bb::cascades::InvokeQuery *query READ query WRITE setQuery NOTIFY queryChanged)
        BB_OBJECT_PROP(bb::cascades::InvokeHandler, handler, Handler);
        BB_PROP(QVariant, data, DataVariant, {});

      public:
        explicit InvokeActionItem(QObject *parent = nullptr);
        static InvokeActionItem *create(InvokeQuery *query);
        InvokeQuery             *query() const {
            return m_query;
        }
        void setQuery(bb::cascades::InvokeQuery *query);
        void trigger() override;

      Q_SIGNALS:
        void queryChanged(bb::cascades::InvokeQuery *query);

      private:
        void         send();
        InvokeQuery *m_query;
    };

}

#endif
