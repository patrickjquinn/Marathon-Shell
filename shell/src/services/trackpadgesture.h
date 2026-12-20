#ifndef TRACKPADGESTURE_H
#define TRACKPADGESTURE_H

#include <cstdint>
#include <vector>

// What a person means by a swipe on the optical trackpad, from its raw
// counts. A thumb's swipe is not a straight line: it curves, wobbles back a
// little where it lifts, and stops short or overshoots. Followed one to one,
// the page does all of that too. Here a swipe is read as a whole:
//   - it keeps to the axis it starts along, so the curve does not drift the
//     page sideways (a swipe that starts diagonal stays free, for maps);
//   - a small move back against the swipe is the thumb lifting and is
//     dropped; a longer one is a real change of direction;
//   - slow movement is fine-grained and fast movement travels further;
//   - a swipe that ends quickly carries on, slowing, as a flick does on
//     glass, until the next touch catches it.
// In navigation, a swipe moves a selection a step at a time instead.
//
// No Qt here: times are milliseconds on any steady clock, distances are the
// sensor's counts in and pixels (or steps) out.
class TrackpadGesture {
  public:
    struct Tuning {
        // A gap this long between reports ends a swipe: the sensor reports
        // about every 8 ms while the thumb moves.
        double endMs = 45;
        // Counts before the axis is chosen (less is a graze, and does
        // nothing), and how far ahead one axis must be to win it (else the
        // swipe is free). A thumb's swipe is rarely straight: recorded ones
        // run 60-95 % along their axis.
        double lockCounts = 8;
        double lockRatio  = 1.15;
        // Counts back against the swipe that are the thumb lifting.
        double backtrackCounts = 9;
        // Pixels per count: slow, then rising with speed (counts per 8 ms).
        double slowGain  = 1.8;
        double gainSlope = 0.3;
        double fastSpeed = 6;
        // A swipe this fast at its end (px/ms) and this long (px) carries on.
        double flingMinVelocity = 0.8;
        double flingMinTravel   = 80;
        // Its speed at the start (times the swipe's, at most maxFling px/ms),
        // and how quickly it slows (ms to fall to 37%).
        double flingBoost = 0.9;
        double maxFling   = 7.0;
        double flingTauMs = 250;
        // Below this it stops (px/ms).
        double flingStop = 0.04;
        // The window, before the swipe's end, its speed is read over.
        double velocityWindowMs = 70;
        // Navigation: counts per step, fewer when the swipe is fast. A
        // deliberate swipe is 20-150 counts over 100-270 ms; one or two
        // steps for most is what a BlackBerry's trackpad did.
        double stepCounts     = 22;
        double fastStepCounts = 22;
        double fastStepSpeed  = 99;
    };

    enum class Phase : std::uint8_t {
        Begin,
        Update,
        Momentum,
        End
    };
    struct Scroll {
        double dx;
        double dy;
        Phase  phase;
    };
    struct Step {
        int dx;
        int dy;
    };

    Tuning &tuning() {
        return m_tuning;
    }

    // A report of `dx`, `dy` counts at `ms`, for scrolling: what to scroll.
    std::vector<Scroll> scroll(int dx, int dy, int64_t ms);
    // The same report, for navigation: the steps it makes.
    std::vector<Step> navigate(int dx, int dy, int64_t ms);
    // Time passing: ends a swipe, moves a flick on. Call it every frame
    // while busy() says so.
    std::vector<Scroll> tick(int64_t ms);
    // A swipe or a flick is under way.
    bool busy() const {
        return m_inSwipe || m_flinging;
    }
    // Stops whatever is under way, as a press or a change of mode does.
    std::vector<Scroll> stop();

  private:
    enum class Axis : std::uint8_t {
        None,
        X,
        Y,
        Free
    };
    struct Sample {
        int64_t ms;
        double  px;
        double  py;
    };

    // Starts a swipe when the last one is over; true when it did.
    bool begin(int64_t ms);
    // The report along the swipe's axis, with the thumb's lift dropped.
    bool                filter(double &dx, double &dy);
    double              gain(double counts, int64_t dtMs) const;
    void                endSwipe(std::vector<Scroll> &out, int64_t ms);

    Tuning              m_tuning;

    bool                m_inSwipe     = false;
    bool                m_begun       = false;
    int64_t             m_lastMs      = 0;
    Axis                m_axis        = Axis::None;
    double              m_travelX     = 0;
    double              m_travelY     = 0;
    double              m_pendingX    = 0;
    double              m_pendingY    = 0;
    double              m_direction   = 0;
    double              m_backtrack   = 0;
    double              m_swipePixels = 0;
    double              m_carryX      = 0;
    double              m_carryY      = 0;
    std::vector<Sample> m_samples;

    bool                m_flinging = false;
    double              m_flingVx  = 0;
    double              m_flingVy  = 0;
    int64_t             m_flingMs  = 0;

    double              m_stepX = 0;
    double              m_stepY = 0;
};

#endif
