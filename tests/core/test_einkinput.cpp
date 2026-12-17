#include "services/einkinput.h"

#include <QElapsedTimer>
#include <QGuiApplication>
#include <QTest>
#include <QWindow>
#include <qpa/qwindowsysteminterface.h>

namespace {
    int      keys      = 0;
    int      refreshes = 0;
    unsigned heldMs    = 0;

    class Window : public QWindow {
      public:
        int updates = 0;

      protected:
        bool event(QEvent *e) override {
            if (e->type() == QEvent::UpdateRequest)
                ++updates;
            return QWindow::event(e);
        }
    };

    void tap(QWindow *w, int key, const QString &text = {}) {
        QWindowSystemInterface::handleKeyEvent(w, QEvent::KeyPress, key, Qt::NoModifier, text);
        QWindowSystemInterface::handleKeyEvent(w, QEvent::KeyRelease, key, Qt::NoModifier, text);
        QWindowSystemInterface::flushWindowSystemEvents();
    }
} // namespace

namespace marathon::eink {
    void press(float, float) noexcept {}
    void motion(float, float) noexcept {}
    void release() noexcept {}
    void scroll() noexcept {}
    void key() noexcept {
        ++keys;
    }
    void refresh() noexcept {
        ++refreshes;
    }
    unsigned held_ms() noexcept {
        return heldMs;
    }
} // namespace marathon::eink

class TestEinkInput : public QObject {
    Q_OBJECT

    EinkInput *m_filter = nullptr;
    Window    *m_window = nullptr;

  private slots:
    void init() {
        keys      = 0;
        refreshes = 0;
        heldMs    = 0;
        m_filter  = new EinkInput;
        qApp->installEventFilter(m_filter);
        m_window = new Window;
        m_window->show();
    }

    void cleanup() {
        delete m_window;
        delete m_filter;
    }

    void textKeysAreTyping() {
        tap(m_window, Qt::Key_A, QStringLiteral("a"));
        tap(m_window, Qt::Key_Space, QStringLiteral(" "));
        tap(m_window, Qt::Key_Backspace, QStringLiteral("\b"));
        tap(m_window, Qt::Key_Return, QStringLiteral("\r"));
        tap(m_window, Qt::Key_Left);
        QCOMPARE(keys, 5);
    }

    void keysThatTypeNothingAreNot() {
        for (int key : {Qt::Key_PowerOff, Qt::Key_PowerDown, Qt::Key_Sleep, Qt::Key_WakeUp,
                        Qt::Key_VolumeUp, Qt::Key_VolumeDown, Qt::Key_VolumeMute, Qt::Key_Back,
                        Qt::Key_Shift, Qt::Key_Escape, Qt::Key_MediaPlay})
            tap(m_window, key);
        tap(m_window, Qt::Key_Escape, QStringLiteral("\x1b"));
        QCOMPARE(keys, 0);
    }

    void refreshKeyClears() {
        tap(m_window, Qt::Key_Refresh);
        tap(m_window, Qt::Key_Reload);
        QCOMPARE(refreshes, 2);
        QCOMPARE(keys, 0);
    }

    // After a wake or an unlock the updates asked for meanwhile go as one,
    // once the hold is over.
    void updatesWaitOutTheHold() {
        heldMs = 50;
        QEvent update(QEvent::UpdateRequest);
        QCoreApplication::sendEvent(m_window, &update);
        QCoreApplication::sendEvent(m_window, &update);
        QCOMPARE(m_window->updates, 0);
        heldMs = 0;
        QTRY_COMPARE(m_window->updates, 1);
        QTest::qWait(100);
        QCOMPARE(m_window->updates, 1);
        QCoreApplication::sendEvent(m_window, &update);
        QCOMPARE(m_window->updates, 2);
    }

    void updatesWaitForTheSceneToSettle() {
        heldMs = 30;
        QEvent update(QEvent::UpdateRequest);
        QCoreApplication::sendEvent(m_window, &update);
        heldMs = 0;
        for (int i = 0; i < 8; ++i) {
            QTest::qWait(20);
            QCoreApplication::sendEvent(m_window, &update);
            QCOMPARE(m_window->updates, 0);
        }
        QTRY_COMPARE(m_window->updates, 1);
    }

    void aBusySceneIsHeldNoLongerThanTheCap() {
        heldMs = 30;
        QEvent update(QEvent::UpdateRequest);
        QCoreApplication::sendEvent(m_window, &update);
        heldMs = 0;
        QElapsedTimer t;
        t.start();
        while (m_window->updates == 0 && t.elapsed() < 2000) {
            QCoreApplication::sendEvent(m_window, &update);
            QTest::qWait(10);
        }
        QCOMPARE(m_window->updates, 1);
        QVERIFY(t.elapsed() < 600);
    }

    void eachHeldWindowUpdates() {
        Window other;
        other.show();
        heldMs = 50;
        QEvent update(QEvent::UpdateRequest);
        QCoreApplication::sendEvent(m_window, &update);
        QCoreApplication::sendEvent(&other, &update);
        heldMs = 0;
        QTRY_COMPARE(m_window->updates, 1);
        QTRY_COMPARE(other.updates, 1);
    }
};

QTEST_MAIN(TestEinkInput)
#include "test_einkinput.moc"
