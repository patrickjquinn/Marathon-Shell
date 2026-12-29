#include "harness.h"
#include <bb/ApplicationInfo>
#include <bb/ImageData>
#include <bb/PixelFormat>
#include <bb/data/JsonDataAccess>
#include <bb/data/SqlDataAccess>
#include <bb/data/XmlDataAccess>
#include <bb/system/InvokeManager>
#include <bb/system/InvokeRequest>
#include <bb/system/InvokeTargetReply>
#include <QDir>
#include <QSignalSpy>

using namespace bb::data;

class TestData : public QObject {
    Q_OBJECT

  private Q_SLOTS:
    void json() {
        JsonDataAccess json;
        const auto data = json.loadFromBuffer(QByteArray("{\"a\": [1, {\"b\": \"c\"}]}")).toMap();
        QVERIFY(!json.hasError());
        QCOMPARE(data["a"].toList()[1].toMap()["b"].toString(), QStringLiteral("c"));
        json.save(data, "data/test.json");
        QCOMPARE(json.load("data/test.json").toMap(), data);
        json.loadFromBuffer(QStringLiteral("{"));
        QVERIFY(json.hasError());
        json.load("nowhere.json");
        QCOMPARE(json.error().errorType(), DataAccessErrorType::SourceNotFound);
    }

    void xml() {
        XmlDataAccess xml;
        const auto    data =
            xml.loadFromBuffer(QStringLiteral("<r><i n='1'>x</i><i n='2'/><j>y</j></r>")).toMap();
        QCOMPARE(data[".root"].toString(), QStringLiteral("r"));
        QCOMPARE(data["i"].toList().size(), 2);
        QCOMPARE(data["i"].toList()[0].toMap()[".data"].toString(), QStringLiteral("x"));
        QCOMPARE(data["j"].toString(), QStringLiteral("y"));
        QCOMPARE(
            xml.loadFromBuffer(QStringLiteral("<r><i>1</i><i>2</i></r>"), "/r/i").toList().size(),
            2);
        QString text;
        xml.saveToBuffer(QVariantMap{{".root", "r"}, {"a", QVariantList{1, 2}}}, &text);
        QCOMPARE(xml.loadFromBuffer(text).toMap()["a"].toList(), (QVariantList{"1", "2"}));
    }

    void sql() {
        SqlDataAccess sql("data/test.db");
        QVERIFY(!sql.hasError());
        sql.execute("CREATE TABLE t (id INTEGER, name TEXT)");
        sql.execute("INSERT INTO t VALUES (?, ?)", QVariantList{1, "one"});
        sql.execute("INSERT INTO t VALUES (:id, :name)", QVariantMap{{"id", 2}, {"name", "two"}});
        const auto rows = sql.execute("SELECT * FROM t ORDER BY id").toList();
        QCOMPARE(rows.size(), 2);
        QCOMPARE(rows[1].toMap()["name"].toString(), QStringLiteral("two"));
        sql.execute("SELECT * FROM missing");
        QVERIFY(sql.hasError());
    }

    void dataSource() {
        auto *page = load<Page>(
            R"(Page { property string seen; attachedObjects: DataSource { id: source; source: "ASSETSitems.xml"; type: DataSourceType.Xml; query: "/root/header"
            onDataLoaded: seen = data.title } onCreationCompleted: source.load() })");
        QTRY_COMPARE(page->property("seen").toString(), QStringLiteral("Fruit"));
    }

    void theAppsOwnDirectory() {
        QCOMPARE(QDir::homePath(), QDir::currentPath() + QStringLiteral("/data"));
        QVERIFY(QFile::exists("app/native/assets/items.xml"));
        QVERIFY(QFileInfo("shared/documents").isSymLink());
        QCOMPARE(bb::ApplicationInfo().version(), QStringLiteral("1.2.3.4"));
        QCOMPARE(bb::ApplicationInfo().title(), QStringLiteral("Test app"));
    }

    void pixels() {
        const unsigned char bytes[] = {255, 0, 0, 255, 0, 255, 0, 255};
        const auto          data =
            bb::ImageData::fromPixels(bytes, bb::PixelFormat::RGBA_Premultiplied, 2, 1, 8);
        const QImage image = Image(data).toQImage();
        QCOMPARE(image.size(), QSize(2, 1));
        QCOMPARE(image.pixelColor(0, 0), QColor(Qt::red));
        QCOMPARE(image.pixelColor(1, 0), QColor(Qt::green));
    }

    void aRequestNothingTakesFails() {
        bb::system::InvokeManager manager;
        bb::system::InvokeRequest request;
        request.setTarget("com.example.nothing");
        request.setAction("bb.action.VIEW");
        bb::system::InvokeTargetReply *reply = manager.invoke(request);
        QSignalSpy                     finished(reply, SIGNAL(finished()));
        QTRY_COMPARE(finished.size(), 1);
        QCOMPARE(reply->error(), bb::system::InvokeReplyError::NoTarget);
    }
};

CASCADES_TEST_MAIN(TestData)
#include "tst_data.moc"
