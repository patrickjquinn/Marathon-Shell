#include <QQmlComponent>
#include <QQmlEngine>
#include <QQuickItem>
#include <QQuickWindow>
#include <QTest>

#include "trackpadsteps.h"

// The trackpad inside an app (tools/marathon-app-runner/trackpadsteps.h):
// real wheel and key events through a window, as the shell's arrive.
class TestRunnerTrackpad : public QObject {
    Q_OBJECT

    QQmlEngine                                              m_engine;
    std::unique_ptr<QQuickWindow>                           m_window;
    QQuickItem                                             *m_flick     = nullptr;
    QQuickItem                                             *m_keys      = nullptr;
    bool                                                    m_selecting = false;
    ulong                                                   m_time      = 1000;
    std::unique_ptr<marathon::runner::TrackpadScrollFilter> m_filter;

    // The trackpad's scrolling as an app on the Q25 receives it: a wheel
    // with no phase (Qt's compositor offers wl_seat version 4).
    void swipe(int pixels) {
        const QPointF centre(100, 100);
        for (int i = 0; i < 4; ++i) {
            QWheelEvent event(centre, m_window->mapToGlobal(centre), QPoint(0, pixels),
                              QPoint(0, pixels * 12), Qt::NoButton, Qt::NoModifier,
                              Qt::NoScrollPhase, false);
            // Flickable reads velocity from the time between events.
            m_time += 16;
            event.setTimestamp(m_time);
            QCoreApplication::sendEvent(m_window.get(), &event);
        }
    }

    qreal contentY() const {
        return m_flick->property("contentY").toReal();
    }

  private slots:
    void init() {
        QQmlComponent component(&m_engine);
        component.setData(R"(
            import QtQuick
            Window {
                width: 200; height: 200; visible: true
                Flickable {
                    objectName: "flick"
                    anchors.fill: parent
                    contentHeight: 4000
                    boundsBehavior: Flickable.StopAtBounds
                }
                Item {
                    objectName: "keys"
                    focus: true
                    property var keys: []
                    property bool hasMenu: true
                    Keys.onPressed: event => {
                        keys = keys.concat([event.key]);
                        event.accepted = event.key !== Qt.Key_Menu || hasMenu;
                    }
                }
            })",
                          QUrl());
        m_window.reset(qobject_cast<QQuickWindow *>(component.create()));
        QVERIFY2(m_window, qPrintable(component.errorString()));
        QVERIFY(QTest::qWaitForWindowExposed(m_window.get()));
        m_flick = m_window->findChild<QQuickItem *>("flick");
        m_keys  = m_window->findChild<QQuickItem *>("keys");
        QVERIFY(m_flick && m_keys);
        m_keys->forceActiveFocus();
        m_selecting = false;
        m_filter    = std::make_unique<marathon::runner::TrackpadScrollFilter>(
            [this]() { return m_selecting; });
        m_window->installEventFilter(m_filter.get());
    }

    void cleanup() {
        m_window.reset();
        m_filter.reset();
    }

    void withNoSelectionTheTrackpadScrolls() {
        swipe(-40);
        QTRY_VERIFY(contentY() > 0);
    }

    void whileSelectingTheTrackpadDoesNotScroll() {
        m_selecting = true;
        swipe(-40);
        QTest::qWait(300);
        QCOMPARE(contentY(), 0.0);
    }

    void stepsAreArrowKeysToTheFocusedItem() {
        using marathon::runner::stepKey;
        QCOMPARE(stepKey(0, 1), int(Qt::Key_Down));
        QCOMPARE(stepKey(0, -1), int(Qt::Key_Up));
        QCOMPARE(stepKey(1, 0), int(Qt::Key_Right));
        QCOMPARE(stepKey(-1, 0), int(Qt::Key_Left));
        marathon::runner::sendKey(m_window.get(), stepKey(0, 1));
        marathon::runner::sendKey(m_window.get(), Qt::Key_Menu);
        const QVariantList keys = m_keys->property("keys").toList();
        QCOMPARE(keys, QVariantList({int(Qt::Key_Down), int(Qt::Key_Menu)}));
    }

    // The runner answers the shell's Menu with whether a menu took the key;
    // with none, the shell goes home.
    void menuSaysWhetherAPageTookIt() {
        QVERIFY(marathon::runner::sendKey(m_window.get(), Qt::Key_Menu));
        m_keys->setProperty("hasMenu", false);
        QVERIFY(!marathon::runner::sendKey(m_window.get(), Qt::Key_Menu));
        m_keys->setProperty("hasMenu", true);
        m_keys->setFocus(false);
        QVERIFY(!m_keys->hasActiveFocus());
        QVERIFY(!marathon::runner::sendKey(m_window.get(), Qt::Key_Menu));
    }
};

QTEST_MAIN(TestRunnerTrackpad)
#include "test_runnertrackpad.moc"
