#include "framewatchdog.h"

#include <QDeadlineTimer>

#include <algorithm>

static qint64 nowMs() {
    return QDeadlineTimer::current(Qt::PreciseTimer).deadline();
}

FrameWatchdog::FrameWatchdog(int retryMs, int giveUpMs, std::function<void()> retry,
                             std::function<void()> giveUp, QObject *parent)
    : QThread(parent)
    , m_retryMs(retryMs)
    , m_giveUpMs(giveUpMs)
    , m_retry(std::move(retry))
    , m_giveUp(std::move(giveUp)) {
    setObjectName(QStringLiteral("FrameWatchdog"));
}

FrameWatchdog::~FrameWatchdog() {
    {
        QMutexLocker lock(&m_mutex);
        m_quit = true;
        m_wake.wakeOne();
    }
    wait();
}

void FrameWatchdog::arm() {
    m_armedAt = nowMs();
    if (m_idle) {
        QMutexLocker lock(&m_mutex);
        m_wake.wakeOne();
    }
}

void FrameWatchdog::disarm() {
    m_armedAt = 0;
}

void FrameWatchdog::run() {
    QMutexLocker lock(&m_mutex);
    while (!m_quit) {
        const qint64 armedAt = m_armedAt;
        if (!armedAt) {
            // arm() wakes us only while m_idle is set; recheck after setting it.
            m_idle = true;
            if (!m_armedAt)
                m_wake.wait(&m_mutex);
            m_idle = false;
            continue;
        }
        const qint64 stuck = nowMs() - armedAt;
        if (stuck >= m_giveUpMs) {
            lock.unlock();
            m_giveUp();
            return;
        }
        if (stuck >= m_retryMs) {
            lock.unlock();
            m_retry();
            lock.relock();
        }
        const qint64 next =
            std::min<qint64>(armedAt + (stuck / m_retryMs + 1) * m_retryMs, armedAt + m_giveUpMs);
        m_wake.wait(&m_mutex, QDeadlineTimer(next - nowMs(), Qt::PreciseTimer));
    }
}
