#include <QClipboard>
#include <QDir>
#include <QFile>
#include <QGuiApplication>
#include <QMimeData>
#include <QProcess>
#include <QQmlApplicationEngine>
#include <QQuickWindow>
#include <QSocketNotifier>
#include <QTemporaryDir>
#include <QWaylandKeymap>
#include <QWaylandQuickCompositor>
#include <QWaylandQuickItem>
#include <QWaylandQuickOutput>
#include <QWaylandSeat>
#include <QWaylandXdgShell>
#include <QTest>
#include <qpa/qwindowsysteminterface.h>

#include <cstring>
#include <unistd.h>
#include <wayland-server-core.h>

#include "src/wayland/keyboardmodifiers.h"
#include "src/wayland/sharedclipboard.h"
#include "src/wayland/symcontrol.h"

namespace {
    // Evdev + 8, as the Q25's keyboard reports them.
    constexpr quint32 kSym   = 100 + 8;
    constexpr quint32 kA     = 30 + 8;
    constexpr quint32 kAlt   = 56 + 8;
    constexpr quint32 kC     = 46 + 8;
    constexpr quint32 kE     = 18 + 8;
    constexpr quint32 kH     = 35 + 8;
    constexpr quint32 kShift = 42 + 8;
    constexpr quint32 kV     = 47 + 8;
    constexpr quint32 kW     = 17 + 8;
    constexpr quint32 kX     = 45 + 8;

    class Compositor : public QWaylandQuickCompositor {
      public:
        SharedClipboard  *clipboard = nullptr;
        KeyboardModifiers modifiers;
        SymControl        symControl;

      protected:
        void retainedSelectionReceived(QMimeData *data) override {
            clipboard->take(data);
        }

        bool eventFilter(QObject *watched, QEvent *event) override {
            return modifiers.filter(watched, event, defaultSeat()) ||
                symControl.filter(watched, event, defaultSeat()) ||
                QWaylandQuickCompositor::eventFilter(watched, event);
        }
    };
} // namespace

// The Q25's Sym key as Ctrl in a Qt app, through a Qt compositor with the
// Q25's keymap, as WaylandCompositor's window filter applies it.
class TestSymControl : public QObject {
    Q_OBJECT

    QTemporaryDir m_runtime;
    QTemporaryDir m_xkb;
    Compositor   *m_compositor = nullptr;
    QQuickWindow *m_window     = nullptr;
    QProcess      m_app;
    QString       m_printed;

    QString       fieldText() const {
        const qsizetype start = m_printed.lastIndexOf(QLatin1String("TEXT["));
        if (start < 0)
            return {};
        const qsizetype end = m_printed.indexOf(QLatin1String("]END"), start);
        return end < 0 ? QString() : m_printed.mid(start + 5, end - start - 5);
    }

    void setField(const QString &text) {
        m_printed.clear();
        m_app.write(("SET " + text + "\n").toUtf8());
        QTRY_VERIFY(m_printed.contains("TEXT[" + text + "]END"));
    }

    // The scan code as the keyboard sends it; Qt's compositor gives the event
    // its key and modifiers from the keymap.
    void key(QEvent::Type type, quint32 code) {
        QWindowSystemInterface::handleExtendedKeyEvent(m_window, type, 0, Qt::NoModifier, code, 0,
                                                       0);
        wl_display_flush_clients(m_compositor->display());
    }

    void tap(quint32 code) {
        key(QEvent::KeyPress, code);
        key(QEvent::KeyRelease, code);
    }

    void withSym(const QList<quint32> &codes) {
        key(QEvent::KeyPress, kSym);
        for (quint32 code : codes)
            tap(code);
        key(QEvent::KeyRelease, kSym);
    }

  private slots:
    void initTestCase() {
        qputenv("XDG_RUNTIME_DIR", m_runtime.path().toLocal8Bit());
        QVERIFY(QDir(m_xkb.path()).mkpath(QStringLiteral("symbols")));
        QVERIFY(QFile::copy(QStringLiteral(Q25_XKB_SYMBOLS), m_xkb.filePath("symbols/q25")));
        qputenv("XKB_CONFIG_EXTRA_PATH", m_xkb.path().toLocal8Bit());
        QWindowSystemInterface::setSynchronousWindowSystemEvents(true);

        const QByteArray socket = "marathon-test-symcontrol";
        m_compositor            = new Compositor;
        m_compositor->setParent(this);
        m_compositor->setSocketName(socket);
        auto *xdgShell = new QWaylandXdgShell(m_compositor);
        m_compositor->create();
        m_compositor->clipboard = new SharedClipboard(m_compositor);
        QWaylandKeymap *keymap  = m_compositor->defaultSeat()->keymap();
        keymap->setRules(QStringLiteral("evdev"));
        keymap->setModel(QStringLiteral("pc105"));
        keymap->setLayout(QStringLiteral("q25"));
        keymap->setVariant(QStringLiteral("printed"));
        m_window = new QQuickWindow;
        new QWaylandQuickOutput(m_compositor, m_window);
        m_window->resize(400, 200);
        m_window->show();
        m_window->requestActivate();
        m_window->installEventFilter(m_compositor);

        auto *item = new QWaylandQuickItem(m_window->contentItem());
        item->setSize(QSizeF(400, 200));
        connect(xdgShell, &QWaylandXdgShell::toplevelCreated, item,
                [item](QWaylandXdgToplevel *toplevel, QWaylandXdgSurface *surface) {
                    item->setSurface(surface->surface());
                    toplevel->sendMaximized(QSize(400, 200));
                    item->takeFocus();
                });

        QProcessEnvironment env = QProcessEnvironment::systemEnvironment();
        env.insert("WAYLAND_DISPLAY", QString::fromLatin1(socket));
        env.insert("QT_QPA_PLATFORM", "wayland");
        env.insert("QT_WAYLAND_SHELL_INTEGRATION", "xdg-shell");
        env.insert("QT_QUICK_BACKEND", "software");
        env.insert("QT_WAYLAND_DISABLE_WINDOWDECORATION", "1");
        env.insert("QT_FORCE_STDERR_LOGGING", "1");
        m_app.setProcessEnvironment(env);
        m_app.setProcessChannelMode(QProcess::MergedChannels);
        connect(&m_app, &QProcess::readyRead, this,
                [this]() { m_printed += QString::fromUtf8(m_app.readAll()); });
        m_app.start(QCoreApplication::applicationFilePath(), {QStringLiteral("--app")});
        QTRY_VERIFY2(m_printed.contains(QLatin1String("FOCUSED")), qPrintable(m_printed));
    }

    void cleanupTestCase() {
        m_app.kill();
        m_app.waitForFinished();
    }

    void lettersTypeWithoutSym() {
        setField(QString());
        tap(kC);
        tap(kA);
        QTRY_COMPARE(fieldText(), QStringLiteral("ca"));
    }

    // BlackBerry's Alt and Shift in an app: a tap holds for the next key,
    // a second locks, a third unlocks; held, they hold.
    void altHeldTypesDigits() {
        setField(QString());
        key(QEvent::KeyPress, kAlt);
        tap(kW);
        tap(kE);
        key(QEvent::KeyRelease, kAlt);
        tap(kW);
        QTRY_COMPARE(fieldText(), QStringLiteral("12w"));
        QCOMPARE(m_compositor->modifiers.alt(), KeyboardModifiers::Off);
    }

    void altTappedTypesOneDigit() {
        setField(QString());
        tap(kAlt);
        QTRY_COMPARE(m_compositor->modifiers.alt(), KeyboardModifiers::Latched);
        tap(kW);
        QTRY_COMPARE(m_compositor->modifiers.alt(), KeyboardModifiers::Off);
        tap(kW);
        QTRY_COMPARE(fieldText(), QStringLiteral("1w"));
    }

    void altTappedTwiceLocks() {
        setField(QString());
        tap(kAlt);
        tap(kAlt);
        QTRY_COMPARE(m_compositor->modifiers.alt(), KeyboardModifiers::Locked);
        tap(kW);
        tap(kE);
        QTRY_COMPARE(fieldText(), QStringLiteral("12"));
        QCOMPARE(m_compositor->modifiers.alt(), KeyboardModifiers::Locked);
        tap(kAlt);
        QTRY_COMPARE(m_compositor->modifiers.alt(), KeyboardModifiers::Off);
        tap(kW);
        QTRY_COMPARE(fieldText(), QStringLiteral("12w"));
    }

    void shiftTappedCapitalisesOneLetter() {
        setField(QString());
        tap(kShift);
        QTRY_COMPARE(m_compositor->modifiers.shift(), KeyboardModifiers::Latched);
        tap(kA);
        tap(kA);
        QTRY_COMPARE(fieldText(), QStringLiteral("Aa"));
        QCOMPARE(m_compositor->modifiers.shift(), KeyboardModifiers::Off);
        tap(kShift);
        tap(kShift);
        QTRY_COMPARE(m_compositor->modifiers.shift(), KeyboardModifiers::Locked);
        tap(kA);
        tap(kShift);
        tap(kA);
        QTRY_COMPARE(fieldText(), QStringLiteral("AaAa"));
        QCOMPARE(m_compositor->modifiers.shift(), KeyboardModifiers::Off);
    }

    void symACopiesAll() {
        setField(QStringLiteral("hunter2"));
        withSym({kA, kC});
        QTRY_COMPARE(QGuiApplication::clipboard()->text(), QStringLiteral("hunter2"));
        QCOMPARE(fieldText(), QStringLiteral("hunter2"));
    }

    void symVPastes() {
        QGuiApplication::clipboard()->setText(QStringLiteral("my wifi password"));
        setField(QString());
        withSym({kV});
        QTRY_COMPARE(fieldText(), QStringLiteral("my wifi password"));
    }

    void symXCuts() {
        setField(QStringLiteral("cut me"));
        withSym({kA, kX});
        QTRY_COMPARE(fieldText(), QString());
        QTRY_COMPARE(QGuiApplication::clipboard()->text(), QStringLiteral("cut me"));
    }

    // As Android reads keys, with no modifiers: Sym is up while Ctrl and the
    // letter are down, and down again after while it is still held.
    void appKeysCarryCtrlWithoutSym() {
        setField(QStringLiteral("abc"));
        m_printed.clear();
        withSym({kC});
        const auto keys = [this]() {
            QStringList       out;
            const QStringList lines = m_printed.split(u'\n');
            for (const QString &line : lines) {
                const qsizetype at = line.indexOf(QLatin1String("KEY"));
                if (at >= 0)
                    out << line.mid(at + 3).trimmed();
            }
            return out.join(u' ');
        };
        QTRY_COMPARE(keys(), QStringLiteral("+108 -108 +37 +54 -54 -37 +108 -108"));
    }

    void symShiftVAsksForTheHistory() {
        int asked                                 = 0;
        m_compositor->symControl.historyRequested = [&asked] { ++asked; };
        setField(QStringLiteral("abc"));
        key(QEvent::KeyPress, kSym);
        key(QEvent::KeyPress, kShift);
        tap(kV);
        key(QEvent::KeyRelease, kShift);
        key(QEvent::KeyRelease, kSym);
        tap(kX);
        QTRY_COMPARE(fieldText(), QStringLiteral("abcx"));
        QCOMPARE(asked, 1);
        m_compositor->symControl.historyRequested = nullptr;
    }

    void symKeepsItsOwnKeysAfterACopy() {
        setField(QStringLiteral("abc"));
        // Sym+H is Home: the cursor moves, nothing is typed.
        withSym({kA, kC, kH});
        tap(kX);
        QTRY_COMPARE(fieldText(), QStringLiteral("xabc"));
    }
};

// --app: a Qt Wayland client with one focused TextEdit. It prints its text
// and takes "SET <text>" lines on stdin, the cursor left at the end.
int main(int argc, char **argv) {
    if (argc == 2 && std::strcmp(argv[1], "--app") == 0) {
        QGuiApplication       app(argc, argv);
        QQmlApplicationEngine engine;
        engine.loadData(R"(
            import QtQuick
            Window {
                width: 400; height: 200; visible: true
                TextEdit {
                    objectName: "field"
                    anchors.fill: parent
                    focus: true
                    onActiveFocusChanged: if (activeFocus) console.info("FOCUSED")
                    onTextChanged: console.info("TEXT[" + text + "]END")
                    Keys.onPressed: (event) => {
                        console.info("KEY+" + event.nativeScanCode);
                        event.accepted = false;
                    }
                    Keys.onReleased: (event) => {
                        console.info("KEY-" + event.nativeScanCode);
                        event.accepted = false;
                    }
                }
            }
        )");
        QObject        *field = engine.rootObjects().constFirst()->findChild<QObject *>("field");
        QSocketNotifier input(STDIN_FILENO, QSocketNotifier::Read);
        QObject::connect(&input, &QSocketNotifier::activated, field, [field]() {
            char       line[4096];
            const auto n = read(STDIN_FILENO, line, sizeof(line) - 1);
            if (n <= 0)
                return;
            QString text = QString::fromUtf8(line, n).chopped(1);
            if (!text.startsWith(QLatin1String("SET ")))
                return;
            text = text.mid(4);
            field->setProperty("text", text);
            field->setProperty("cursorPosition", text.size());
            std::printf("TEXT[%s]END\n", text.toUtf8().constData());
            std::fflush(stdout);
        });
        return QGuiApplication::exec();
    }
    QGuiApplication app(argc, argv);
    TestSymControl  test;
    return QTest::qExec(&test, argc, argv);
}

#include "test_symcontrol.moc"
