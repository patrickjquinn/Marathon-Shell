#include "harness.h"
#include <bb/cascades/ActionItem>
#include <bb/cascades/ActionSet>
#include <bb/cascades/ComponentDefinition>
#include <bb/cascades/NavigationPane>
#include <bb/cascades/Sheet>
#include <bb/cascades/TabbedPane>
#include <bb/system/SystemDialog>
#include <bb/system/SystemListDialog>
#include <bb/system/SystemPrompt>
#include <bb/system/SystemToast>
#include <QAccessible>
#include <QSignalSpy>
#include <QStyleHints>

using namespace bb::system;

class TestPanes : public QObject {
    Q_OBJECT

    // What is on screen under a text or an accessible name.
    static QQuickItem *find(const QString &text, QQuickItem *in = window()->contentItem()) {
        if (!in->isVisible())
            return nullptr;
        const auto children = in->childItems();
        for (qsizetype i = children.size() - 1; i >= 0; --i)
            if (QQuickItem *found = find(text, children[i]))
                return found;
        const auto *named = QAccessible::queryAccessibleInterface(in);
        const bool  match = in->property("text").toString() == text ||
            (named && named->text(QAccessible::Name) == text);
        return match ? in : nullptr;
    }

    static void tapOn(const QString &text) {
        QQuickItem *item = find(text);
        QVERIFY2(item, qPrintable(text));
        tap(item->mapRectToScene(item->boundingRect()).center().toPoint());
        QTest::qWait(300);
    }

  private Q_SLOTS:
    void initTestCase() {
        QAccessible::setActive(true);
    }

    void pushPopAndDestroy() {
        auto *nav = load<NavigationPane>(R"(NavigationPane { id: nav; property string log: ""
            onTopChanged: log += "top" + count() + ";"; onPushTransitionEnded: log += "pushed;"
            onPopTransitionEnded: { log += "popped;"; page.destroy() }
            Page { objectName: "first"; titleBar: TitleBar { title: "First" } }
            attachedObjects: ComponentDefinition { objectName: "definition"; Page { titleBar: TitleBar { title: "Second" } } } })");
        nav->setProperty("log", "");
        QPointer<Page> second = qobject_cast<Page *>(
            nav->findChild<ComponentDefinition *>("definition")->createObject());
        nav->push(second);
        QCOMPARE(nav->top(), second.data());
        QTRY_COMPARE(nav->property("log").toString(), QStringLiteral("top2;pushed;"));
        QVERIFY(find("Second"));
        QVERIFY(!find("First"));
        QTest::keyClick(window(), Qt::Key_Escape);
        QTRY_VERIFY(!second);
        QCOMPARE(nav->property("log").toString(), QStringLiteral("top2;pushed;top1;popped;"));
        QVERIFY(find("First"));
    }

    void navigateToDropsPages() {
        auto *nav =
            load<NavigationPane>("NavigationPane { property int gone: 0; "
                                 "onNavigateToTransitionEnded: gone = pages.length; Page {} }");
        Page *first = nav->top();
        nav->push(Page::create());
        nav->push(Page::create());
        QCOMPARE(nav->count(), 3);
        QCOMPARE(nav->navigateTo(first).size(), 2);
        QCOMPARE(nav->top(), first);
        QTRY_COMPARE(nav->property("gone").toInt(), 2);
    }

    void aPagesOwnBackButton() {
        auto *nav = load<NavigationPane>(R"(NavigationPane { id: nav; property int asked: 0; Page {}
            attachedObjects: ComponentDefinition { objectName: "definition"
                Page { paneProperties: NavigationPaneProperties { backButton: ActionItem { title: "Leave"; onTriggered: ++nav.asked } } } } })");
        nav->push(qobject_cast<Page *>(
            nav->findChild<ComponentDefinition *>("definition")->createObject()));
        QTest::qWait(300);
        tapOn("Leave");
        QCOMPARE(nav->property("asked").toInt(), 1);
        QCOMPARE(nav->count(), 2);
    }

    void theEdgeGesturePops() {
        auto *nav = load<NavigationPane>("NavigationPane { Page { Container {} } }");
        nav->push(Page::create().content(Container::create()));
        QTest::qWait(300);
        drag({4, 600}, {600, 600});
        QTRY_COMPARE(nav->count(), 1);
        nav->push(Page::create().content(Container::create()));
        QTest::qWait(300);
        drag({4, 600}, {60, 600});
        QTest::qWait(300);
        QCOMPARE(nav->count(), 2);
    }

    void actionsByPlacement() {
        auto *page = load<Page>(R"(Page { property string log: ""; actions: [
            ActionItem { title: "Main"; ActionBar.placement: ActionBarPlacement.Signature; onTriggered: log += title },
            ActionItem { title: "Bar"; ActionBar.placement: ActionBarPlacement.OnBar; onTriggered: log += title },
            ActionItem { title: "Deep"; onTriggered: log += title },
            DeleteActionItem { onTriggered: log += title } ] })");
        QVERIFY(find("Main") && find("Bar") && !find("Deep"));
        tapOn("Main");
        tapOn("Bar");
        tapOn("More");
        QVERIFY(find("Delete"));
        tapOn("Deep");
        QVERIFY(!find("Deep"));
        QCOMPARE(page->property("log").toString(), QStringLiteral("MainBarDeep"));
        // More than fit go to the menu.
        for (int i = 0; i < 6; ++i)
            page->addAction(ActionItem::create().title(QStringLiteral("Extra%1").arg(i)),
                            ActionBarPlacement::OnBar);
        QTest::qWait(50);
        QVERIFY(!find("Extra5"));
        tapOn("More");
        QVERIFY(find("Extra5"));
        QTest::keyClick(window(), Qt::Key_Escape);
        QTest::qWait(50);
        QVERIFY(!find("Extra5"));
    }

    void contextMenu() {
        auto *page = load<Page>(
            R"(Page { property string log: ""; Container { Container { objectName: "c"; preferredWidth: 300; preferredHeight: 300
            contextActions: ActionSet { title: "Thing"; ActionItem { title: "Edit"; onTriggered: log = "edit" } } } } })");
        const QPoint at = centre(page->findChild<Control *>("c"));
        QTest::touchEvent(window(), finger()).press(0, at);
        QTest::qWait(QGuiApplication::styleHints()->mousePressAndHoldInterval() + 200);
        QTest::touchEvent(window(), finger()).release(0, at);
        QTest::qWait(250);
        QVERIFY(find("Thing"));
        tapOn("Edit");
        QTRY_COMPARE(page->property("log").toString(), QStringLiteral("edit"));
    }

    void applicationMenu() {
        load<NavigationPane>(R"(NavigationPane { Page {} Menu.definition: MenuDefinition {
            settingsAction: SettingsActionItem {} helpAction: HelpActionItem {} actions: ActionItem { title: "Mine" } } })");
        tapOn("More");
        QVERIFY(find("Settings") && find("Help") && find("Mine"));
        QTest::keyClick(window(), Qt::Key_Escape);
    }

    void tabs() {
        auto *pane =
            load<TabbedPane>(R"(TabbedPane { property int changes: 0; onActiveTabChanged: ++changes
            Tab { title: "One"; Page { titleBar: TitleBar { title: "Page one" } } }
            Tab { title: "Two"; delegateActivationPolicy: TabDelegateActivationPolicy.ActivatedWhileSelected
                delegate: Delegate { Page { titleBar: TitleBar { title: "Page two" } } } } })");
        QVERIFY(find("Page one") && !find("Page two"));
        QVERIFY(!pane->at(1)->pane());
        tapOn("Tabs");
        tapOn("Two");
        QVERIFY(find("Page two") && !find("Page one"));
        QCOMPARE(pane->activeTab()->title(), QStringLiteral("Two"));
        pane->setShowTabsOnActionBar(true);
        QTest::qWait(50);
        tapOn("One");
        QVERIFY(find("Page one"));
        QTRY_VERIFY(!pane->at(1)->pane());
    }

    void sheet() {
        auto *page = load<Page>(
            R"(Page { property string log: ""; attachedObjects: Sheet { objectName: "sheet"
            onOpened: log += "opened;"; onClosed: log += "closed;"
            Page { titleBar: TitleBar { title: "Sheet"; dismissAction: ActionItem { title: "Cancel"; onTriggered: sheet.close() } } }
            id: sheet } })");
        page->findChild<Sheet *>("sheet")->open();
        QTRY_COMPARE(page->property("log").toString(), QStringLiteral("opened;"));
        QVERIFY(find("Sheet"));
        tapOn("Cancel");
        QTRY_COMPARE(page->property("log").toString(), QStringLiteral("opened;closed;"));
        QVERIFY(!find("Sheet"));
    }

    void segmentedTitleBar() {
        auto *page = load<Page>(
            R"(Page { property string log: ""; titleBar: TitleBar { kind: TitleBarKind.Segmented
            options: [ Option { text: "All"; value: "all" }, Option { text: "Some"; value: "some"; selected: true } ]
            onSelectedValueChanged: log += selectedValue + ";" } })");
        QCOMPARE(page->property("log").toString(), QStringLiteral("some;"));
        tapOn("All");
        QCOMPARE(page->titleBar()->selectedIndex(), 0);
        QCOMPARE(page->property("log").toString(), QStringLiteral("some;all;"));
    }

    void shortcuts() {
        auto *page = load<Page>(R"(Page { property string log: ""
            shortcuts: [ Shortcut { key: "x"; onTriggered: log += "x" }, SystemShortcut { type: SystemShortcuts.CreateNew; onTriggered: log += "new" } ]
            actions: ActionItem { title: "A"; shortcuts: Shortcut { key: "a" } onTriggered: log += "a" }
            Container { TextField { objectName: "field" } } })");
        for (const char key : {'x', 'c', 'a'})
            QTest::keyClick(window(), key);
        QCOMPARE(page->property("log").toString(), QStringLiteral("xnewa"));
        page->findChild<TextField *>("field")->requestFocus();
        QTest::keyClick(window(), 'x');
        QCOMPARE(page->property("log").toString(), QStringLiteral("xnewa"));
        QCOMPARE(page->findChild<TextField *>("field")->text(), QStringLiteral("x"));
    }

    void dialogs() {
        load<Page>("Page {}");
        SystemDialog dialog("Yes", "No");
        QSignalSpy   finished(&dialog, SIGNAL(finished(bb::system::SystemUiResult::Type)));
        dialog.setTitle("Sure?");
        dialog.show();
        QTest::qWait(30);
        QVERIFY(find("Sure?"));
        tapOn("Yes");
        QCOMPARE(finished.size(), 1);
        QCOMPARE(dialog.result(), SystemUiResult::ConfirmButtonSelection);
        dialog.show();
        QTest::keyClick(window(), Qt::Key_Escape);
        QCOMPARE(dialog.result(), SystemUiResult::CancelButtonSelection);

        SystemPrompt prompt;
        prompt.inputField()->setDefaultText("ab");
        prompt.show();
        QTest::qWait(30);
        QTest::keyClick(window(), 'c');
        QTest::keyClick(window(), Qt::Key_Return);
        QCOMPARE(prompt.result(), SystemUiResult::ConfirmButtonSelection);
        QCOMPARE(prompt.inputFieldTextEntry(), QStringLiteral("abc"));

        SystemListDialog list;
        list.appendHeader("H");
        list.appendItem("first", true, true);
        list.appendItem("second");
        list.show();
        QTest::qWait(30);
        tapOn("second");
        tapOn("OK");
        QCOMPARE(list.selectedIndices(), QList<int>{1});
    }

    void toastGoesByItself() {
        load<Page>("Page {}");
        SystemToast toast;
        QSignalSpy  finished(&toast, SIGNAL(finished(bb::system::SystemUiResult::Type)));
        toast.setBody("hello");
        toast.button()->setLabel("Undo");
        toast.show();
        QTest::qWait(30);
        tapOn("Undo");
        QCOMPARE(toast.result(), SystemUiResult::ButtonSelection);
        toast.button()->setLabel({});
        toast.show();
        QTRY_COMPARE_WITH_TIMEOUT(finished.size(), 2, 5000);
        QCOMPARE(toast.result(), SystemUiResult::TimeOut);
    }
};

CASCADES_TEST_MAIN(TestPanes)
#include "tst_panes.moc"
