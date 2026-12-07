#include <QGuiApplication>
#include <QQuickItem>
#include <QQuickWindow>
#include <QSignalSpy>
#include <QTest>

#include "managers/marathoninputmethodengine.h"

// Focus on a text field shows the keyboard, except on a field whose own
// input method says when it shows (an Android app's, through Deckard's
// IME): Android binds an editor whenever one has focus, keyboard or not.
class TestFocusKeyboard : public QObject {
    Q_OBJECT

  private slots:
    void focusShowsKeyboard_data() {
        QTest::addColumn<bool>("inputMethodDecides");
        QTest::addColumn<int>("requests");
        QTest::newRow("a field") << false << 1;
        QTest::newRow("an Android app's editor") << true << 0;
    }

    void focusShowsKeyboard() {
        QFETCH(bool, inputMethodDecides);
        QFETCH(int, requests);
        MarathonInputMethodEngine engine(nullptr);
        QQuickWindow              window;
        auto                     *field = new QQuickItem(window.contentItem());
        field->setFlag(QQuickItem::ItemAcceptsInputMethod);
        engine.setInputMethodDecides(
            [=](QObject *object) { return inputMethodDecides && object == field; });
        QSignalSpy requested(&engine, &MarathonInputMethodEngine::keyboardRequested);
        window.show();
        QVERIFY(QTest::qWaitForWindowActive(&window));
        field->forceActiveFocus();
        QVERIFY(field->hasActiveFocus());
        QCOMPARE(requested.count(), requests);
    }
};

QTEST_MAIN(TestFocusKeyboard)
#include "test_focuskeyboard.moc"
