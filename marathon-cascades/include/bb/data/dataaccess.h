#ifndef BB_DATA_DATAACCESS_H
#define BB_DATA_DATAACCESS_H

#include <bb/global.h>
#include <QIODevice>
#include <QNetworkAccessManager>
#include <QSqlDatabase>
#include <QVariantMap>

class QNetworkReply;

namespace bb::data {

    BB_ENUM(DataAccessErrorType, None, SourceNotFound, ConnectionFailure, OperationFailure);
    BB_ENUM(DataSourceType, Json, Xml, Sql);

    class BB_EXPORT DataAccessError {
        Q_GADGET
        Q_PROPERTY(QString errorMessage READ errorMessage)
      public:
        DataAccessError() = default;
        DataAccessError(DataAccessErrorType::Type type, const QString &message)
            : m_type(type)
            , m_message(message) {}
        DataAccessErrorType::Type errorType() const {
            return m_type;
        }
        QString errorMessage() const {
            return m_message;
        }
        bool isError() const {
            return m_type != DataAccessErrorType::None;
        }

      private:
        DataAccessErrorType::Type m_type = DataAccessErrorType::None;
        QString                   m_message;
    };

    class BB_EXPORT DataAccess {
      public:
        bool hasError() const {
            return m_error.isError();
        }
        DataAccessError error() const {
            return m_error;
        }

      protected:
        void fail(DataAccessErrorType::Type type, const QString &message) {
            m_error = {type, message};
        }
        void clearError() {
            m_error = {};
        }

      private:
        DataAccessError m_error;
    };

    // JSON in maps and lists.
    class BB_EXPORT JsonDataAccess : public DataAccess {
      public:
        QVariant load(const QString &fileName);
        QVariant load(QIODevice *device);
        QVariant loadFromBuffer(const QString &json);
        QVariant loadFromBuffer(const QByteArray &json);
        void     save(const QVariant &data, const QString &fileName);
        void     save(const QVariant &data, QIODevice *device);
        void     saveToBuffer(const QVariant &data, QString *json);
        void     saveToBuffer(const QVariant &data, QByteArray *json);
    };

    // XML in maps: an element's attributes and children by name, its text as
    // ".data", children of one name as a list.
    class BB_EXPORT XmlDataAccess : public DataAccess {
      public:
        QVariant load(const QString &fileName, const QString &xpath = {});
        QVariant load(QIODevice *device, const QString &xpath = {});
        QVariant loadFromBuffer(const QString &xml, const QString &xpath = {});
        QVariant loadFromBuffer(const QByteArray &xml, const QString &xpath = {});
        void     save(const QVariant &data, const QString &fileName);
        void     saveToBuffer(const QVariant &data, QString *xml);
        void     saveToBuffer(const QVariant &data, QByteArray *xml);
    };

    // An SQLite file, over Qt's own driver.
    class BB_EXPORT SqlDataAccess : public DataAccess {
      public:
        explicit SqlDataAccess(const QString &dbFileName, QObject *parent = nullptr);
        SqlDataAccess(const QString &dbFileName, const QString &connection,
                      QObject *parent = nullptr);
        ~SqlDataAccess();
        QVariant     execute(const QString &query);
        QVariant     execute(const QString &query, const QVariantList &values);
        QVariant     execute(const QString &query, const QVariantMap &values);
        QVariant     executeBatch(const QString &query, const QVariantList &batches);
        QSqlDatabase connection() const {
            return m_database;
        }

      private:
        QVariant     run(class QSqlQuery &query);
        QSqlDatabase m_database;
        bool         m_owned = false;
    };

    class BB_EXPORT DataAccessReply {
        Q_GADGET
      public:
        DataAccessReply() = default;
        DataAccessReply(int id, const QVariant &result, const DataAccessError &error)
            : m_id(id)
            , m_result(result)
            , m_error(error) {}
        int id() const {
            return m_id;
        }
        QVariant result() const {
            return m_result;
        }
        bool hasError() const {
            return m_error.isError();
        }
        DataAccessErrorType::Type errorType() const {
            return m_error.errorType();
        }
        QString errorMessage() const {
            return m_error.errorMessage();
        }

      private:
        int             m_id = 0;
        QVariant        m_result;
        DataAccessError m_error;
    };

    // SQL whose answers come by signal.
    class BB_EXPORT SqlConnection : public QObject {
        Q_OBJECT
      public:
        explicit SqlConnection(const QString &dbFileName, QObject *parent = nullptr);
        SqlConnection(const QString &dbFileName, const QString &connection,
                      QObject *parent = nullptr);
        ~SqlConnection() override;
        bool isRunning() const {
            return m_running;
        }
        // Queries not yet answered are dropped.
        void stop() {
            m_running = false;
        }
        DataAccessReply executeAndWait(const QString &query, int id = 0);
        DataAccessReply executeAndWait(const QString &query, const QVariantList &values,
                                       int id = 0);
        DataAccessReply executeAndWait(const QString &query, const QVariantMap &values, int id = 0);

      public Q_SLOTS:
        void execute(const QString &query, int id = 0);
        void execute(const QString &query, const QVariantList &values, int id = 0);
        void execute(const QString &query, const QVariantMap &values, int id = 0);
        void executeBatch(const QString &query, const QVariantList &batches, int id = 0);

      Q_SIGNALS:
        void reply(const bb::data::DataAccessReply &replyData);

      private:
        template <typename Run>
        void           later(int id, Run run);
        SqlDataAccess *m_access;
        bool           m_running = true;
    };

    // Loads JSON, XML or a query's rows, for QML.
    class BB_EXPORT DataSource : public QObject, public QQmlParserStatus {
        Q_OBJECT
        Q_INTERFACES(QQmlParserStatus)
        BB_PROP(QUrl, source, Source, {});
        BB_PROP(QString, query, Query, {});
        BB_PROP(bb::data::DataSourceType::Type, type, Type, DataSourceType::Json);
        BB_PROP(bool, remote, Remote, false);

      public:
        explicit DataSource(QObject *parent = nullptr)
            : QObject(parent) {}
        // The types are registered with the library's own.
        static void      registerQmlTypes() {}
        void             classBegin() override {}
        void             componentComplete() override {}
        Q_INVOKABLE void load();

      Q_SIGNALS:
        void dataLoaded(const QVariant &data);
        void error(int errorType, const QString &errorMessage);

      private:
        void                  parse(const QByteArray &bytes);
        QNetworkAccessManager m_network;
    };

}

Q_DECLARE_METATYPE(bb::data::DataAccessReply)

#endif
