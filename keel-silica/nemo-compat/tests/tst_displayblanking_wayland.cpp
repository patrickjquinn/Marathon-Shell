// SPDX-FileCopyrightText: 2026 Patrick Quinn
// SPDX-License-Identifier: MIT
//
// DisplayBlanking on a compositor with zwp_idle_inhibit_manager_v1 and no
// MCE, as on Marathon: preventBlanking puts an idle inhibitor on each of the
// app's windows. The app (displayblankingclient) runs as its own process on
// Qt's Wayland platform against the compositor here.

#include <QGuiApplication>
#include <QProcess>
#include <QTemporaryDir>
#include <QTest>
#include <QWaylandCompositor>
#include <QWaylandIdleInhibitManagerV1>
#include <QWaylandOutput>
#include <QWaylandSurface>
#include <QWaylandXdgShell>
#include <QWindow>

#include <algorithm>

class tst_DisplayBlankingWayland : public QObject
{
    Q_OBJECT

    QTemporaryDir m_runtime;
    QWaylandCompositor m_compositor;
    QWindow m_screen;
    QProcess m_app;

    template<typename Predicate>
    int count(Predicate predicate) const
    {
        const QList<QWaylandSurface *> surfaces = m_compositor.surfaces();
        return int(std::count_if(surfaces.cbegin(), surfaces.cend(), predicate));
    }

    int inhibiting() const
    {
        return count([](const QWaylandSurface *surface) { return surface->inhibitsIdle(); });
    }

    void send(const QByteArray &command) { m_app.write(command + '\n'); }

private slots:
    void initTestCase()
    {
        qputenv("XDG_RUNTIME_DIR", m_runtime.path().toLocal8Bit());
        const QByteArray socket = "keel-test-display-blanking";
        m_compositor.setSocketName(socket);
        new QWaylandIdleInhibitManagerV1(&m_compositor);
        new QWaylandXdgShell(&m_compositor);
        m_compositor.create();
        new QWaylandOutput(&m_compositor, &m_screen);

        QProcessEnvironment env = QProcessEnvironment::systemEnvironment();
        env.insert(QStringLiteral("WAYLAND_DISPLAY"), QString::fromLatin1(socket));
        env.insert(QStringLiteral("QT_QPA_PLATFORM"), QStringLiteral("wayland"));
        env.insert(QStringLiteral("QT_WAYLAND_DISABLE_WINDOWDECORATION"), QStringLiteral("1"));
        env.insert(QStringLiteral("QT_WAYLAND_SHELL_INTEGRATION"), QStringLiteral("xdg-shell"));
        // No MCE: nemo-keepalive's calls fail, as on Marathon.
        env.insert(QStringLiteral("DBUS_SYSTEM_BUS_ADDRESS"), QStringLiteral("unix:path=/nonexistent/keel-no-bus"));
        m_app.setProcessEnvironment(env);
        m_app.setProcessChannelMode(QProcess::ForwardedErrorChannel);
        m_app.start(QStringLiteral(KEEL_DISPLAYBLANKING_CLIENT), {});
        QVERIFY(m_app.waitForStarted());
    }

    void cleanupTestCase()
    {
        m_app.closeWriteChannel();
        QVERIFY(m_app.waitForFinished());
    }

    void holdsTheScreenThroughTheWindow()
    {
        send("open");
        QTRY_VERIFY(count([](const QWaylandSurface *surface) { return surface->hasContent(); }) == 1);
        QCOMPARE(inhibiting(), 0);
        send("hold");
        QTRY_COMPARE(inhibiting(), 1);
        send("release");
        QTRY_COMPARE(inhibiting(), 0);
    }

    void holdsWindowsOpenedWhileHeld()
    {
        send("hold");
        QTRY_COMPARE(inhibiting(), 1);
        send("open");
        QTRY_COMPARE(inhibiting(), 2);
        send("release");
        QTRY_COMPARE(inhibiting(), 0);
    }

    // Qt gives a window a new wl_surface each time it is shown.
    void holdsAWindowShownAgain()
    {
        send("hold");
        QTRY_COMPARE(inhibiting(), 2);
        send("hide 0");
        QTRY_COMPARE(inhibiting(), 1);
        send("show 0");
        QTRY_COMPARE(inhibiting(), 2);
        send("release");
        QTRY_COMPARE(inhibiting(), 0);
    }
};

int main(int argc, char **argv)
{
    // The compositor's own window system; the app's is Wayland.
    qputenv("QT_QPA_PLATFORM", "offscreen");
    QGuiApplication app(argc, argv);
    tst_DisplayBlankingWayland test;
    return QTest::qExec(&test, argc, argv);
}

#include "tst_displayblanking_wayland.moc"
