#include <bb/data/dataaccess.h>
#include "runtime.h"

#include <QFile>
#include <QJsonDocument>
#include <QNetworkReply>
#include <QSqlError>
#include <QSqlQuery>
#include <QSqlRecord>
#include <QUuid>
#include <QXmlStreamReader>
#include <QXmlStreamWriter>

namespace bb::data {

    namespace {
        const QString Text = QStringLiteral(".data");
        const QString Root = QStringLiteral(".root");

        // A second child of a name makes a list of them.
        void add(QVariantMap *to, const QString &name, const QVariant &value) {
            const auto there = to->find(name);
            if (there == to->end()) {
                to->insert(name, value);
            } else if (there->metaType() == QMetaType::fromType<QVariantList>()) {
                *there = there->toList() << value;
            } else {
                *there = QVariantList{*there, value};
            }
        }

        QVariant readElement(QXmlStreamReader &xml) {
            QVariantMap map;
            QString     text;
            for (const QXmlStreamAttribute &attribute : xml.attributes())
                map.insert(attribute.name().toString(), attribute.value().toString());
            while (!xml.atEnd()) {
                switch (xml.readNext()) {
                    case QXmlStreamReader::StartElement: {
                        const QString name = xml.name().toString();
                        add(&map, name, readElement(xml));
                        break;
                    }
                    case QXmlStreamReader::Characters:
                        if (!xml.isWhitespace())
                            text += xml.text();
                        break;
                    case QXmlStreamReader::EndElement:
                        if (map.isEmpty())
                            return text;
                        if (!text.isEmpty())
                            map.insert(Text, text);
                        return map;
                    default: break;
                }
            }
            return map;
        }

        void writeElement(QXmlStreamWriter &xml, const QString &name, const QVariant &value) {
            if (value.metaType() == QMetaType::fromType<QVariantList>()) {
                for (const QVariant &item : value.toList())
                    writeElement(xml, name, item);
                return;
            }
            const QVariantMap map = value.toMap();
            if (map.isEmpty()) {
                xml.writeTextElement(name, value.toString());
                return;
            }
            xml.writeStartElement(name);
            for (const auto &[key, child] : map.asKeyValueRange())
                if (key == Text)
                    xml.writeCharacters(child.toString());
                else if (key != Root)
                    writeElement(xml, key, child);
            xml.writeEndElement();
        }

        bool openForWriting(QFile *file) {
            return file->open(QIODevice::WriteOnly | QIODevice::Truncate);
        }
    }

    // --- JSON ---

    QVariant JsonDataAccess::load(const QString &fileName) {
        QFile file(fileName);
        if (!file.open(QIODevice::ReadOnly)) {
            fail(DataAccessErrorType::SourceNotFound, file.errorString());
            return {};
        }
        return load(&file);
    }

    QVariant JsonDataAccess::load(QIODevice *device) {
        return loadFromBuffer(device->readAll());
    }

    QVariant JsonDataAccess::loadFromBuffer(const QString &json) {
        return loadFromBuffer(json.toUtf8());
    }

    QVariant JsonDataAccess::loadFromBuffer(const QByteArray &json) {
        clearError();
        QJsonParseError     problem;
        const QJsonDocument document = QJsonDocument::fromJson(json, &problem);
        if (problem.error != QJsonParseError::NoError)
            fail(DataAccessErrorType::OperationFailure, problem.errorString());
        return document.toVariant();
    }

    void JsonDataAccess::save(const QVariant &data, const QString &fileName) {
        QFile file(fileName);
        if (!openForWriting(&file)) {
            fail(DataAccessErrorType::ConnectionFailure, file.errorString());
            return;
        }
        save(data, &file);
    }

    void JsonDataAccess::save(const QVariant &data, QIODevice *device) {
        QByteArray json;
        saveToBuffer(data, &json);
        if (!hasError() && device->write(json) != json.size())
            fail(DataAccessErrorType::OperationFailure, device->errorString());
    }

    void JsonDataAccess::saveToBuffer(const QVariant &data, QByteArray *json) {
        clearError();
        const QJsonDocument document = QJsonDocument::fromVariant(data);
        if (document.isNull())
            fail(DataAccessErrorType::OperationFailure, QStringLiteral("not a map or a list"));
        *json = document.toJson();
    }

    void JsonDataAccess::saveToBuffer(const QVariant &data, QString *json) {
        QByteArray bytes;
        saveToBuffer(data, &bytes);
        *json = QString::fromUtf8(bytes);
    }

    // --- XML ---

    QVariant XmlDataAccess::load(const QString &fileName, const QString &xpath) {
        QFile file(fileName);
        if (!file.open(QIODevice::ReadOnly)) {
            fail(DataAccessErrorType::SourceNotFound, file.errorString());
            return {};
        }
        return load(&file, xpath);
    }

    QVariant XmlDataAccess::load(QIODevice *device, const QString &xpath) {
        return loadFromBuffer(device->readAll(), xpath);
    }

    QVariant XmlDataAccess::loadFromBuffer(const QString &xml, const QString &xpath) {
        return loadFromBuffer(xml.toUtf8(), xpath);
    }

    QVariant XmlDataAccess::loadFromBuffer(const QByteArray &bytes, const QString &xpath) {
        clearError();
        QXmlStreamReader xml(bytes);
        if (!xml.readNextStartElement()) {
            fail(DataAccessErrorType::OperationFailure, xml.errorString());
            return {};
        }
        const QString name = xml.name().toString();
        QVariant      data = readElement(xml);
        if (xml.hasError()) {
            fail(DataAccessErrorType::OperationFailure, xml.errorString());
            return {};
        }
        // Steps by name, "/root/item"; the rest of XPath is not there.
        QStringList steps = xpath.split(u'/', Qt::SkipEmptyParts);
        if (!steps.isEmpty() && steps.takeFirst() != name)
            return {};
        for (const QString &step : std::as_const(steps)) {
            if (step.contains(u'[') || step.contains(u'@'))
                fail(DataAccessErrorType::OperationFailure,
                     QStringLiteral("unsupported XPath: ") + xpath);
            data = data.toMap().value(step);
        }
        if (xpath.isEmpty())
            if (QVariantMap map = data.toMap(); !map.isEmpty()) {
                map.insert(Root, name);
                return map;
            }
        return data;
    }

    void XmlDataAccess::save(const QVariant &data, const QString &fileName) {
        QByteArray xml;
        saveToBuffer(data, &xml);
        QFile file(fileName);
        if (!openForWriting(&file) || file.write(xml) != xml.size())
            fail(DataAccessErrorType::ConnectionFailure, file.errorString());
    }

    void XmlDataAccess::saveToBuffer(const QVariant &data, QByteArray *bytes) {
        clearError();
        QXmlStreamWriter xml(bytes);
        xml.setAutoFormatting(true);
        xml.writeStartDocument();
        writeElement(xml, data.toMap().value(Root, QStringLiteral("root")).toString(), data);
        xml.writeEndDocument();
    }

    void XmlDataAccess::saveToBuffer(const QVariant &data, QString *xml) {
        QByteArray bytes;
        saveToBuffer(data, &bytes);
        *xml = QString::fromUtf8(bytes);
    }

    // --- SQL ---

    SqlDataAccess::SqlDataAccess(const QString &dbFileName, QObject *parent)
        : SqlDataAccess(dbFileName, QUuid::createUuid().toString(), parent) {}

    SqlDataAccess::SqlDataAccess(const QString &dbFileName, const QString &connection, QObject *) {
        m_owned    = !QSqlDatabase::contains(connection);
        m_database = m_owned ? QSqlDatabase::addDatabase(QStringLiteral("QSQLITE"), connection) :
                               QSqlDatabase::database(connection);
        if (m_owned)
            m_database.setDatabaseName(dbFileName);
        if (!m_database.isOpen() && !m_database.open())
            fail(DataAccessErrorType::ConnectionFailure, m_database.lastError().text());
    }

    SqlDataAccess::~SqlDataAccess() {
        if (!m_owned)
            return;
        const QString name = m_database.connectionName();
        m_database         = {};
        QSqlDatabase::removeDatabase(name);
    }

    QVariant SqlDataAccess::run(QSqlQuery &query) {
        if (!query.exec()) {
            fail(DataAccessErrorType::OperationFailure, query.lastError().text());
            return {};
        }
        if (!query.isSelect())
            return query.numRowsAffected();
        QVariantList rows;
        while (query.next()) {
            const QSqlRecord record = query.record();
            QVariantMap      row;
            for (int i = 0; i < record.count(); ++i)
                row.insert(record.fieldName(i), record.value(i));
            rows << row;
        }
        return rows;
    }

    QVariant SqlDataAccess::execute(const QString &text) {
        return execute(text, QVariantList());
    }

    QVariant SqlDataAccess::execute(const QString &text, const QVariantList &values) {
        clearError();
        QSqlQuery query(m_database);
        query.prepare(text);
        for (const QVariant &value : values)
            query.addBindValue(value);
        return run(query);
    }

    QVariant SqlDataAccess::execute(const QString &text, const QVariantMap &values) {
        clearError();
        QSqlQuery query(m_database);
        query.prepare(text);
        for (const auto &[name, value] : values.asKeyValueRange())
            query.bindValue(name.startsWith(u':') ? name : u':' + name, value);
        return run(query);
    }

    QVariant SqlDataAccess::executeBatch(const QString &text, const QVariantList &batches) {
        QVariantList results;
        for (const QVariant &batch : batches) {
            results << (batch.metaType() == QMetaType::fromType<QVariantMap>() ?
                            execute(text, batch.toMap()) :
                            execute(text, batch.toList()));
            if (hasError())
                break;
        }
        return results;
    }

    SqlConnection::SqlConnection(const QString &dbFileName, QObject *parent)
        : QObject(parent)
        , m_access(new SqlDataAccess(dbFileName)) {}

    SqlConnection::SqlConnection(const QString &dbFileName, const QString &connection,
                                 QObject *parent)
        : QObject(parent)
        , m_access(new SqlDataAccess(dbFileName, connection)) {}

    SqlConnection::~SqlConnection() {
        delete m_access;
    }

    DataAccessReply SqlConnection::executeAndWait(const QString &query, int id) {
        const QVariant result = m_access->execute(query);
        return {id, result, m_access->error()};
    }

    DataAccessReply SqlConnection::executeAndWait(const QString &query, const QVariantList &values,
                                                  int id) {
        const QVariant result = m_access->execute(query, values);
        return {id, result, m_access->error()};
    }

    DataAccessReply SqlConnection::executeAndWait(const QString &query, const QVariantMap &values,
                                                  int id) {
        const QVariant result = m_access->execute(query, values);
        return {id, result, m_access->error()};
    }

    template <typename Run>
    void SqlConnection::later(int id, Run run) {
        QMetaObject::invokeMethod(
            this,
            [this, id, run] {
                if (!m_running)
                    return;
                const QVariant result = run();
                Q_EMIT reply({id, result, m_access->error()});
            },
            Qt::QueuedConnection);
    }

    void SqlConnection::execute(const QString &query, int id) {
        later(id, [this, query] { return m_access->execute(query); });
    }

    void SqlConnection::execute(const QString &query, const QVariantList &values, int id) {
        later(id, [this, query, values] { return m_access->execute(query, values); });
    }

    void SqlConnection::execute(const QString &query, const QVariantMap &values, int id) {
        later(id, [this, query, values] { return m_access->execute(query, values); });
    }

    void SqlConnection::executeBatch(const QString &query, const QVariantList &batches, int id) {
        later(id, [this, query, batches] { return m_access->executeBatch(query, batches); });
    }

    // --- DataSource ---

    void DataSource::parse(const QByteArray &bytes) {
        QVariant        data;
        DataAccessError problem;
        if (type() == DataSourceType::Xml) {
            XmlDataAccess xml;
            data    = xml.loadFromBuffer(bytes, query());
            problem = xml.error();
        } else {
            JsonDataAccess json;
            data    = json.loadFromBuffer(bytes);
            problem = json.error();
        }
        if (problem.isError())
            Q_EMIT error(problem.errorType(), problem.errorMessage());
        else
            Q_EMIT dataLoaded(data);
    }

    void DataSource::load() {
        const QUrl url = cascades::Runtime::resolve(source(), this);
        if (type() == DataSourceType::Sql) {
            auto *connection = new SqlConnection(url.toLocalFile(), this);
            connect(connection, &SqlConnection::reply, this,
                    [this, connection](const DataAccessReply &reply) {
                        connection->deleteLater();
                        if (reply.hasError())
                            Q_EMIT error(reply.errorType(), reply.errorMessage());
                        else
                            Q_EMIT dataLoaded(reply.result());
                    });
            connection->execute(query());
            return;
        }
        if (!url.isLocalFile()) {
            QNetworkReply *reply = m_network.get(QNetworkRequest(url));
            connect(reply, &QNetworkReply::finished, this, [this, reply] {
                reply->deleteLater();
                if (reply->error() != QNetworkReply::NoError)
                    Q_EMIT error(DataAccessErrorType::ConnectionFailure, reply->errorString());
                else
                    parse(reply->readAll());
            });
            return;
        }
        QMetaObject::invokeMethod(
            this,
            [this, url] {
                QFile file(url.toLocalFile());
                if (!file.open(QIODevice::ReadOnly))
                    Q_EMIT error(DataAccessErrorType::SourceNotFound, file.errorString());
                else
                    parse(file.readAll());
            },
            Qt::QueuedConnection);
    }

}
