#include "harness.h"
#include <bb/cascades/ArrayDataModel>
#include <bb/cascades/CustomListItem>
#include <bb/cascades/GroupDataModel>
#include <bb/cascades/Label>
#include <bb/cascades/ListView>
#include <bb/cascades/QListDataModel>
#include <bb/cascades/StandardListItem>
#include <bb/cascades/XmlDataModel>
#include <QSignalSpy>

namespace {
    QVariantMap person(const char *first, const char *last) {
        return {{"first", QString::fromLatin1(first)}, {"last", QString::fromLatin1(last)}};
    }
}

class TestLists : public QObject {
    Q_OBJECT
    int m_created = 0;

  public:
    Q_INVOKABLE void created() {
        ++m_created;
    }

  private Q_SLOTS:
    void arrayModel() {
        ArrayDataModel model;
        QSignalSpy     added(&model, SIGNAL(itemAdded(QVariantList)));
        QSignalSpy     removed(&model, SIGNAL(itemRemoved(QVariantList)));
        model.append(QVariant("a"));
        model.append(QVariantList{"b", "c"});
        model.insert(0, "z");
        QCOMPARE(model.size(), 4);
        QCOMPARE(model.data({0}).toString(), QStringLiteral("z"));
        QCOMPARE(added.size(), 2);
        QCOMPARE(added[1][0].toList(), QVariantList{0});
        model.removeAt(1);
        QCOMPARE(removed.size(), 1);
        QCOMPARE(model.value(1).toString(), QStringLiteral("b"));
        QVERIFY(!model.data({7}).isValid());
        model.clear();
        QVERIFY(model.isEmpty());
    }

    void groupModel() {
        GroupDataModel model(QStringList{"last", "first"});
        QSignalSpy     added(&model, SIGNAL(itemAdded(QVariantList)));
        model.insert(person("Grace", "Hopper"));
        model.insert(person("Ada", "Lovelace"));
        model.insert(person("Mary", "Hopper"));
        QCOMPARE(added.size(), 5);
        QCOMPARE(model.childCount({}), 2);
        QCOMPARE(model.data({0}).toString(), QStringLiteral("H"));
        QCOMPARE(model.itemType({0}), QStringLiteral("header"));
        QCOMPARE(model.itemType({0, 1}), QStringLiteral("item"));
        QCOMPARE(model.data({0, 0}).toMap()["first"].toString(), QStringLiteral("Grace"));
        QCOMPARE(model.find(QVariantList{"Lovelace"}), (QVariantList{1, 0}));
        QCOMPARE(model.after({0, 1}), (QVariantList{1, 0}));
        QCOMPARE(model.before({1, 0}), (QVariantList{0, 1}));
        model.setSortedAscending(false);
        QCOMPARE(model.data({0}).toString(), QStringLiteral("L"));
        model.setGrouping(ItemGrouping::None);
        QCOMPARE(model.childCount({}), 3);
        QCOMPARE(model.data({0}).toMap()["last"].toString(), QStringLiteral("Lovelace"));
        QVERIFY(model.remove(person("Ada", "Lovelace")));
        QCOMPARE(model.size(), 2);
    }

    void groupModelFullValueKeepsGroupsApart() {
        GroupDataModel model(QStringList{"last"});
        model.setGrouping(ItemGrouping::ByFullValue);
        model.insertList({person("a", "Hill"), person("b", "Hall"), person("c", "Hill")});
        QCOMPARE(model.childCount({}), 2);
        QCOMPARE(model.data({1}).toString(), QStringLiteral("Hill"));
        QCOMPARE(model.childCount({1}), 2);
        QVERIFY(model.updateItem({0, 0}, person("b", "Hull")));
        QCOMPARE(model.data({1}).toString(), QStringLiteral("Hull"));
    }

    void xmlModel() {
        XmlDataModel model;
        model.setSource(QUrl("asset:///items.xml"));
        QCOMPARE(model.childCount({}), 2);
        QCOMPARE(model.itemType({0}), QStringLiteral("header"));
        QCOMPARE(model.data({0}).toMap()["title"].toString(), QStringLiteral("Fruit"));
        QCOMPARE(model.data({0, 0}).toMap()["status"].toString(), QStringLiteral("3"));
        QCOMPARE(model.itemType({1}), QStringLiteral("item"));
    }

    void thousandsOfItemsShareAFewControls() {
        auto *list = qobject_cast<ListView *>(load<Page>(R"(Page { ListView {
            dataModel: ArrayDataModel { objectName: "model" }
            listItemComponents: ListItemComponent { type: ""
                Container { preferredHeight: 80; horizontalAlignment: HorizontalAlignment.Fill
                    onCreationCompleted: _test.created()
                    Label { objectName: "label"; text: ListItemData.n } } } } })",
                                                         this)
                                                  ->content());
        QVERIFY(list);
        QVariantList items;
        for (int i = 0; i < 5000; ++i)
            items << QVariantMap{{"n", i}};
        static_cast<ArrayDataModel *>(list->dataModel())->append(items);
        QTRY_VERIFY(list->liveItems() > 0);
        QVERIFY2(list->liveItems() < 40, qPrintable(QString::number(list->liveItems())));
        list->scrollToPosition(ScrollPosition::End, ScrollAnimation::None);
        const auto shows = [list](const QString &text) {
            for (Label *label : list->findChildren<Label *>("label"))
                if (label->text() == text && label->item()->isVisible())
                    return true;
            return false;
        };
        QTRY_VERIFY(shows("4999"));
        QVERIFY(!shows("0"));
        list->scrollToPosition(ScrollPosition::Beginning, ScrollAnimation::None);
        QTRY_VERIFY(shows("0"));
        QVERIFY(!shows("4999"));
        list->scrollToItem({2500}, ScrollAnimation::None);
        QTRY_VERIFY(shows("2500"));
        QVERIFY2(m_created < 60, qPrintable(QString::number(m_created)));
    }

    void typesHeadersAndTaps() {
        auto *page =
            load<Page>(R"(Page { property variant tapped: "none"; ListView { objectName: "list"
            dataModel: XmlDataModel { source: "ASSETSitems.xml" }
            onTriggered: tapped = indexPath.join(",") + ":" + dataModel.data(indexPath).title
            listItemComponents: [
                ListItemComponent { type: "header"; Header { title: ListItemData.title } },
                ListItemComponent { type: "item"; StandardListItem { title: ListItemData.title; description: ListItem.indexPath.length + "/" + ListItem.sectionSize } } ] } })");
        const auto items = page->findChildren<StandardListItem *>();
        QCOMPARE(items.size(), 3);
        StandardListItem *pear = nullptr;
        for (StandardListItem *item : items)
            if (item->title() == u"Pear")
                pear = item;
        QVERIFY(pear);
        QCOMPARE(pear->description(), QStringLiteral("2/2"));
        tap(pear);
        QCOMPARE(page->property("tapped").toString(), QStringLiteral("0,1:Pear"));
    }

    void itemTypeOfTheList() {
        auto *page = load<Page>(R"(Page { ListView { dataModel: ArrayDataModel { id: m }
            function itemType(data, indexPath) { return data.odd ? "odd" : "even" }
            onCreationCompleted: m.append([{ odd: true }, { odd: false }, { odd: true }])
            listItemComponents: [ ListItemComponent { type: "odd"; Label { objectName: "odd" } }, ListItemComponent { type: "even"; Label { objectName: "even" } } ] } })");
        QTRY_COMPARE(page->findChildren<Label *>("odd").size(), 2);
        QCOMPARE(page->findChildren<Label *>("even").size(), 1);
    }

    void selection() {
        auto *page = load<Page>(
            R"(Page { property string log: ""; ListView { objectName: "list"; dataModel: ArrayDataModel { id: m }
            onCreationCompleted: m.append(["a", "b", "c"])
            onSelectionChanged: log += (selected ? "+" : "-") + indexPath[0]
            listItemComponents: ListItemComponent { type: ""; Label { text: ListItemData + (ListItem.selected ? "*" : "") } } } })");
        auto *list = page->findChild<ListView *>("list");
        list->select({1});
        list->toggleSelection({2});
        QCOMPARE(list->selected(), QVariantList{1});
        QCOMPARE(list->selectionList().size(), 2);
        QVERIFY(list->isSelected({2}));
        QStringList texts;
        for (const Label *label : page->findChildren<Label *>())
            texts << label->text();
        QVERIFY(texts.contains("b*"));
        list->clearSelection();
        QCOMPARE(page->property("log").toString(), QStringLiteral("+1+2-1-2"));
    }

    void aButtonInAnItemKeepsItsTap() {
        auto *page = load<Page>(
            R"(Page { property int items: 0; property int buttons: 0; ListView { dataModel: ArrayDataModel { id: m }
            onCreationCompleted: m.append(["a"]); onTriggered: ++items
            listItemComponents: ListItemComponent { type: ""; Container { preferredHeight: 200; horizontalAlignment: HorizontalAlignment.Fill
                Button { objectName: "button"; text: "x"; onClicked: ++buttons } } } } })");
        QTRY_VERIFY(page->findChild<Control *>("button"));
        QTest::qWait(30);
        tap(page->findChild<Control *>("button"));
        QCOMPARE(page->property("buttons").toInt(), 1);
        QCOMPARE(page->property("items").toInt(), 0);
        tap({600, 190});
        QCOMPARE(page->property("items").toInt(), 1);
    }

    void aDragScrollsAndDoesNotTap() {
        auto *page = load<Page>(
            R"(Page { property int items: 0; ListView { objectName: "list"; dataModel: ArrayDataModel { id: m }
            onCreationCompleted: { for (var i = 0; i < 100; ++i) m.append({ title: "" + i }) } onTriggered: ++items } })");
        QTest::qWait(50);
        const auto title = [page] {
            QString top;
            qreal   least = 1e9;
            for (StandardListItem *item : page->findChildren<StandardListItem *>())
                if (item->item()->isVisible())
                    if (const qreal y = item->item()->mapToScene(QPointF()).y();
                        y > -40 && y < least) {
                        least = y;
                        top   = item->title();
                    }
            return top.toInt();
        };
        QCOMPARE(title(), 0);
        drag({300, 900}, {300, 300});
        QTRY_VERIFY(title() > 3);
        QCOMPARE(page->property("items").toInt(), 0);
    }

    void theModelMayChangeUnderTheList() {
        auto *page =
            load<Page>(R"(Page { ListView { objectName: "list"; dataModel: ArrayDataModel { id: m }
            onCreationCompleted: { for (var i = 0; i < 50; ++i) m.append({ n: i }) }
            listItemComponents: ListItemComponent { type: ""; Container { id: root; objectName: "item"; preferredHeight: 60
                onCreationCompleted: if (ListItemData.n == 3) root.ListItem.view.dataModel.clear() } } } })");
        auto *list = page->findChild<ListView *>("list");
        QTRY_COMPARE(list->liveItems(), 0);
        static_cast<ArrayDataModel *>(list->dataModel())
            ->append(QVariantList{QVariantMap{{"n", 9}}});
        QTRY_COMPARE(list->liveItems(), 1);
        delete page->findChild<Control *>("item");
        list->scroll(1, ScrollAnimation::None);
        list->invalidateLayout();
        QTest::qWait(30);
        delete list->dataModel();
        list->invalidateLayout();
        QTRY_COMPARE(list->liveItems(), 0);
    }

    void providerInCpp() {
        class Provider : public ListItemProvider {
          public:
            VisualNode *createItem(ListView *, const QString &) override {
                return Label::create();
            }
            void updateItem(ListView *, VisualNode *item, const QString &, const QVariantList &path,
                            const QVariant &data) override {
                static_cast<Label *>(item)->setText(data.toString() +
                                                    QString::number(path[0].toInt()));
            }
        };
        auto     *model = new QListDataModel<QString>(QList<QString>{"x", "y"});
        ListView *list  = ListView::create().dataModel(model).listItemProvider(new Provider);
        Application::instance()->setScene(Page::create().content(list));
        QTRY_COMPARE(list->liveItems(), 2);
        QCOMPARE(list->findChildren<Label *>().last()->text(), QStringLiteral("y1"));
        model->append("z");
        QTRY_COMPARE(list->liveItems(), 3);
    }
};

CASCADES_TEST_MAIN(TestLists)
#include "tst_lists.moc"
