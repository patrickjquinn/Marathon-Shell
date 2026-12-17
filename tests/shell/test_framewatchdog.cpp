#include <QElapsedTimer>
#include <QSemaphore>
#include <QTest>

#include <atomic>
#include <thread>

#include "../../shell/src/wayland/framewatchdog.h"

// A KMS device whose page flips complete only when told to, and a render
// thread that swaps as eglfs_kms does: wait, unbounded, for the last flip.
class FakeKms {
  public:
    // A re-commit of the CRTC: the kernel takes it, and sends its event, only
    // when the stuck flip has in fact completed and just lost its event.
    void recommit() {
        ++recommits;
        if (eventLost)
            flipDone.release();
    }

    QSemaphore        flipDone;
    std::atomic<bool> eventLost{false};
    std::atomic<int>  recommits{0};
};

class TestFrameWatchdog : public QObject {
    Q_OBJECT

    static constexpr int kRetryMs  = 100;
    static constexpr int kGiveUpMs = 500;

    // Renders frames until one's flip never completes or frames run out.
    static void render(FakeKms &kms, FrameWatchdog &watchdog, int frames, bool lastFlipCompletes) {
        for (int i = 0; i < frames; ++i) {
            if (i + 1 < frames || lastFlipCompletes)
                kms.flipDone.release();
            watchdog.arm();
            kms.flipDone.acquire();
            watchdog.disarm();
            std::this_thread::sleep_for(std::chrono::milliseconds(16));
        }
    }

  private slots:
    void aFlipThatNeverCompletesGivesUpWithinTheBound() {
        FakeKms          kms;
        QElapsedTimer    stuckFor;
        std::atomic<int> gaveUpAfterMs{-1};
        QSemaphore       gaveUp;
        FrameWatchdog    watchdog(
            kRetryMs, kGiveUpMs, [&] { kms.recommit(); },
            [&] {
                gaveUpAfterMs = int(stuckFor.elapsed());
                gaveUp.release();
                kms.flipDone.release(); // the shell exits; let the fake render thread end
            });
        watchdog.start();
        std::thread renderThread([&] {
            render(kms, watchdog, 3, true);
            stuckFor.start();
            render(kms, watchdog, 1, false);
        });
        QVERIFY(gaveUp.tryAcquire(1, kGiveUpMs * 4));
        renderThread.join();
        QVERIFY2(gaveUpAfterMs >= kGiveUpMs - 5 && gaveUpAfterMs < kGiveUpMs + 300,
                 qPrintable(QString::number(gaveUpAfterMs)));
        QCOMPARE(kms.recommits.load(), kGiveUpMs / kRetryMs - 1);
    }

    void aLostFlipEventIsRecoveredByTheRecommit() {
        FakeKms kms;
        kms.eventLost = true;
        std::atomic<int> gaveUp{0};
        FrameWatchdog    watchdog(kRetryMs, kGiveUpMs, [&] { kms.recommit(); }, [&] { ++gaveUp; });
        watchdog.start();
        QElapsedTimer stuckFor;
        stuckFor.start();
        std::thread renderThread([&] { render(kms, watchdog, 1, false); });
        renderThread.join();
        const qint64 recoveredAfterMs = stuckFor.elapsed();
        QCOMPARE(kms.recommits.load(), 1);
        QVERIFY2(recoveredAfterMs >= kRetryMs - 5 && recoveredAfterMs < kRetryMs + 300,
                 qPrintable(QString::number(recoveredAfterMs)));
        // Frames flow again and the watchdog stays quiet.
        render(kms, watchdog, 40, true);
        QTest::qWait(kGiveUpMs + 100);
        QCOMPARE(gaveUp.load(), 0);
        QCOMPARE(kms.recommits.load(), 1);
    }

    void smoothFramesAndIdleNeverTrip() {
        FakeKms          kms;
        std::atomic<int> tripped{0};
        FrameWatchdog    watchdog(kRetryMs, kGiveUpMs, [&] { ++tripped; }, [&] { ++tripped; });
        watchdog.start();
        std::thread renderThread([&] { render(kms, watchdog, 60, true); });
        renderThread.join();
        QTest::qWait(kGiveUpMs * 2);
        render(kms, watchdog, 10, true);
        QTest::qWait(kGiveUpMs * 2);
        QCOMPARE(tripped.load(), 0);
    }
};

QTEST_GUILESS_MAIN(TestFrameWatchdog)
#include "test_framewatchdog.moc"
