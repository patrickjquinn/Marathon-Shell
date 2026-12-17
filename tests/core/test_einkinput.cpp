#include "services/einkinput.h"

#include <QGuiApplication>
#include <QTest>
#include <QWindow>
#include <qpa/qwindowsysteminterface.h>

namespace {
    int  keys      = 0;
    int  refreshes = 0;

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
} // namespace marathon::eink

class TestEinkInput : public QObject {
    Q_OBJECT

    EinkInput *m_filter = nullptr;
    QWindow   *m_window = nullptr;

  private slots:
    void init() {
        keys      = 0;
        refreshes = 0;
        m_filter  = new EinkInput;
        qApp->installEventFilter(m_filter);
        m_window = new QWindow;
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
};

QTEST_MAIN(TestEinkInput)
#include "test_einkinput.moc"
