#include "homeunlock.h"

#include <QDir>
#include <QFile>
#include <QGuiApplication>
#include <QQuickWindow>
#include <QtDebug>
#include <qpa/qplatformnativeinterface.h>
#include <cstdio>
#include <xf86drm.h>

HomeUnlock::HomeUnlock(const QStringList &command, QObject *parent)
    : QObject(parent)
    , m_command(command) {
    m_process.setProcessChannelMode(QProcess::ForwardedErrorChannel);
    connect(&m_process, &QProcess::stateChanged, this, &HomeUnlock::busyChanged);
    connect(&m_process, &QProcess::finished, this, [this](int code, QProcess::ExitStatus status) {
        if (status == QProcess::NormalExit && code == 0)
            emit opened();
        else
            emit rejected();
    });
}

void HomeUnlock::submit(const QString &pin) {
    if (busy())
        return;
    m_process.start(m_command.first(), m_command.mid(1));
    m_process.write(pin.toUtf8() + '\n');
    m_process.closeWriteChannel();
}

// After the frame on screen now, which is the splash's.
void HomeUnlock::release() const {
    auto *window = qobject_cast<QQuickWindow *>(QGuiApplication::topLevelWindows().value(0));
    // Qt's documented flag combination, outside the enum's listed values.
    // NOLINTBEGIN(clang-analyzer-optin.core.EnumCastOutOfRange)
    connect(window, &QQuickWindow::frameSwapped, this, &HomeUnlock::dropMaster,
            static_cast<Qt::ConnectionType>(Qt::QueuedConnection | Qt::SingleShotConnection));
    // NOLINTEND(clang-analyzer-optin.core.EnumCastOutOfRange)
    window->update();
}

// eglfs_kms names its card; linuxfb's (the Q25's, without the GPU) is the
// descriptor that holds master.
static int masterFd() {
    if (void *fd = QGuiApplication::platformNativeInterface()->nativeResourceForIntegration(
            QByteArrayLiteral("dri_fd")))
        return static_cast<int>(reinterpret_cast<qintptr>(fd));
    const QDir        dir(QStringLiteral("/proc/self/fd"));
    const QStringList fds = dir.entryList(QDir::Files | QDir::System);
    for (const QString &name : fds) {
        const int fd = name.toInt();
        if (QFile::symLinkTarget(dir.filePath(name)).startsWith(QLatin1String("/dev/dri/card")) &&
            drmIsMaster(fd))
            return fd;
    }
    return -1;
}

void HomeUnlock::dropMaster() {
    const int fd = masterFd();
    if (fd < 0 || drmDropMaster(fd) != 0)
        qWarning() << "[HomeUnlock] cannot give up DRM master";
    std::fputs("open\n", stdout);
    std::fflush(stdout);
}
