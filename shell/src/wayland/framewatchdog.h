#pragma once

#include <QMutex>
#include <QThread>
#include <QWaitCondition>

#include <atomic>
#include <functional>

// Bounds the swap at the end of a frame, where eglfs_kms waits for the
// previous page flip with no timeout. While a swap is stuck, retry runs once
// every retryMs; at giveUpMs giveUp runs, once, and the watchdog stops.
// An idle or smoothly rendering shell wakes this thread at most once a second.
class FrameWatchdog : public QThread {
  public:
    FrameWatchdog(int retryMs, int giveUpMs, std::function<void()> retry,
                  std::function<void()> giveUp, QObject *parent = nullptr);
    ~FrameWatchdog() override;

    // On the render thread, around the swap.
    void arm();
    void disarm();

  protected:
    void run() override;

  private:
    const int             m_retryMs;
    const int             m_giveUpMs;
    std::function<void()> m_retry;
    std::function<void()> m_giveUp;
    std::atomic<qint64>   m_armedAt{0};
    std::atomic<bool>     m_idle{false};
    bool                  m_quit = false;
    QMutex                m_mutex;
    QWaitCondition        m_wake;
};
