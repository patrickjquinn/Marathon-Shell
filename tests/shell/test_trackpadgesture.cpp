#include <QTest>

#include <cmath>
#include <vector>

#include "services/trackpadgesture.h"

// The trackpad's swipes as a person means them: thumb-shaped input in, the
// scroll (or the selection's steps) out.
class TestTrackpadGesture : public QObject {
    Q_OBJECT

    using G      = TrackpadGesture;
    using Frames = std::vector<std::pair<int, int>>;

    struct Result {
        double swipeX = 0, swipeY = 0, flickX = 0, flickY = 0;
        int    begins = 0, ends = 0;
    };

    // Reports every 8 ms, as the sensor sends them, then time runs on.
    static Result run(G &g, const Frames &frames, int64_t ms = 1000) {
        Result r;
        auto   take = [&r](const std::vector<G::Scroll> &scrolls) {
            for (const G::Scroll &s : scrolls) {
                r.begins += s.phase == G::Phase::Begin;
                r.ends += s.phase == G::Phase::End;
                if (s.phase == G::Phase::Momentum) {
                    r.flickX += s.dx;
                    r.flickY += s.dy;
                } else {
                    r.swipeX += s.dx;
                    r.swipeY += s.dy;
                }
            }
        };
        for (auto [dx, dy] : frames) {
            take(g.scroll(dx, dy, ms));
            ms += 8;
        }
        for (int i = 0; i < 400 && g.busy(); ++i) {
            ms += 16;
            take(g.tick(ms));
        }
        return r;
    }

    static Frames repeat(int n, int dx, int dy) {
        return Frames(size_t(n), {dx, dy});
    }

  private slots:
    void aQuickSwipeCarriesOnAndStops() {
        G      g;
        Result r = run(g, repeat(8, 0, -6));
        QCOMPARE(r.begins, 1);
        QCOMPARE(r.ends, 1);
        QVERIFY(r.swipeY < 0);
        QVERIFY2(r.flickY < r.swipeY, "the flick goes further than the swipe itself, the same way");
        QCOMPARE(r.swipeX + r.flickX, 0.0);
        QVERIFY(!g.busy());
    }

    void aCurvedSwipeKeepsToItsAxis() {
        G      g;
        Frames curve;
        for (int x : {0, 1, 1, 2, 2, 3, 3, 3, 4, 4})
            curve.push_back({x, -5});
        const Result r = run(g, curve);
        QCOMPARE(r.swipeX + r.flickX, 0.0);
        QVERIFY(r.swipeY < 0);
    }

    void theThumbLiftingIsNotAMoveBack() {
        G      g1, g2;
        Frames clean = repeat(8, 0, -6);
        Frames lift  = clean;
        lift.push_back({1, 3});
        lift.push_back({0, 2});
        const Result a = run(g1, clean), b = run(g2, lift);
        QCOMPARE(b.swipeY, a.swipeY);
        QVERIFY(b.flickY < 0);
    }

    void aRealTurnScrollsBack() {
        G            g;
        Frames       turn = repeat(6, 0, -4);
        const Frames back = repeat(8, 0, 4);
        turn.insert(turn.end(), back.begin(), back.end());
        const Result r = run(g, turn);
        QVERIFY2(r.swipeY > 0, "it ends where the thumb went last");
        QCOMPARE(r.begins, 1);
    }

    void aGrazeDoesNothing() {
        G            g;
        const Result r = run(g, {{1, 0}, {2, 1}, {1, -1}});
        QCOMPARE(r.swipeX + r.flickX, 0.0);
        QCOMPARE(r.swipeY + r.flickY, 0.0);
        QCOMPARE(r.begins, 0);
    }

    void aSlowMoveIsFineAndDoesNotFlick() {
        G      g;
        Frames slow;
        for (int i = 0; i < 36; ++i)
            slow.push_back({0, i % 3 == 0 ? -1 : 0});
        const Result r = run(g, slow);
        QVERIFY(r.swipeY < 0 && r.swipeY > -40);
        QCOMPARE(r.flickY, 0.0);
        QCOMPARE(r.ends, 1);
    }

    void aDiagonalSwipeIsFree() {
        G            g;
        const Result r = run(g, repeat(8, 4, 4));
        QVERIFY(r.swipeX > 0 && r.swipeY > 0);
        QCOMPARE(r.swipeX, r.swipeY);
    }

    void theNextTouchCatchesAFlick() {
        G       g;
        int64_t ms = 1000;
        for (int i = 0; i < 10; ++i, ms += 8)
            g.scroll(0, -6, ms);
        g.tick(ms + 60);
        QVERIFY(g.busy());
        const std::vector<G::Scroll> caught = g.scroll(0, 1, ms + 120);
        QVERIFY(!caught.empty());
        QVERIFY(caught.back().phase == G::Phase::End);
    }

    void navigationStepsOncePerSwipe() {
        auto steps = [](const Frames &frames) {
            G       g;
            int64_t ms = 1000;
            int     x = 0, y = 0, n = 0;
            for (auto [dx, dy] : frames) {
                for (const G::Step &s : g.navigate(dx, dy, ms)) {
                    x += s.dx;
                    y += s.dy;
                    ++n;
                }
                ms += 8;
            }
            return std::tuple{n, x, y};
        };
        QCOMPARE(steps(repeat(5, 1, 0)), std::make_tuple(0, 0, 0));
        QCOMPARE(steps(repeat(8, 3, 0)), std::make_tuple(1, 1, 0));
        Frames lift = repeat(8, 3, 0);
        lift.push_back({-3, 1});
        lift.push_back({-2, 0});
        QCOMPARE(steps(lift), std::make_tuple(1, 1, 0));
        Frames curved;
        for (int x : {1, 1, 2, 2, 3, 3, 2})
            curved.push_back({x, -4});
        QCOMPARE(steps(curved), std::make_tuple(1, 0, -1));
        const auto [n, x, y] = steps(repeat(10, 7, 1));
        QVERIFY(n > 2 && x == n && y == 0);
    }
};

QTEST_GUILESS_MAIN(TestTrackpadGesture)
#include "test_trackpadgesture.moc"
