#include "trackpadgesture.h"

#include <algorithm>
#include <cmath>

namespace {
    double sign(double v) {
        return v > 0 ? 1.0 : v < 0 ? -1.0 : 0.0;
    }

    // Whole pixels out, the fraction kept for the next report.
    double whole(double &carry, double value) {
        carry += value;
        const double out = std::trunc(carry);
        carry -= out;
        return out;
    }
} // namespace

bool TrackpadGesture::begin(int64_t ms) {
    if (m_inSwipe)
        return false;
    m_inSwipe = true;
    m_begun   = false;
    m_lastMs  = ms;
    m_axis    = Axis::None;
    m_travelX = m_travelY = 0;
    m_pendingX = m_pendingY = 0;
    m_direction             = 0;
    m_backtrack             = 0;
    m_swipePixels           = 0;
    m_carryX = m_carryY = 0;
    m_stepX = m_stepY = 0;
    m_samples.clear();
    return true;
}

bool TrackpadGesture::filter(double &dx, double &dy) {
    m_travelX += dx;
    m_travelY += dy;
    if (m_axis == Axis::None) {
        m_pendingX += dx;
        m_pendingY += dy;
        const double ax = std::abs(m_travelX), ay = std::abs(m_travelY);
        if (std::max(ax, ay) < m_tuning.lockCounts)
            return false;
        if (ax >= m_tuning.lockRatio * ay)
            m_axis = Axis::X;
        else if (ay >= m_tuning.lockRatio * ax)
            m_axis = Axis::Y;
        else
            m_axis = Axis::Free;
        dx         = m_pendingX;
        dy         = m_pendingY;
        m_pendingX = m_pendingY = 0;
        m_direction             = m_axis == Axis::X ? sign(m_travelX) : sign(m_travelY);
    }
    if (m_axis == Axis::Free)
        return dx != 0 || dy != 0;

    double &along                 = m_axis == Axis::X ? dx : dy;
    (m_axis == Axis::X ? dy : dx) = 0;
    if (along * m_direction < 0) {
        m_backtrack += std::abs(along);
        if (m_backtrack < m_tuning.backtrackCounts) {
            along = 0;
            return false;
        }
        // Too far back to be the thumb lifting: the swipe turned.
        m_direction = -m_direction;
        along       = m_direction * m_backtrack;
        m_backtrack = 0;
        m_samples.clear();
        return true;
    }
    m_backtrack = 0;
    return along != 0;
}

double TrackpadGesture::gain(double counts, int64_t dtMs) const {
    const double speed = counts * 8.0 / std::max<double>(double(dtMs), 4.0);
    return m_tuning.slowGain +
        m_tuning.gainSlope * std::clamp(speed - 1.0, 0.0, m_tuning.fastSpeed);
}

std::vector<TrackpadGesture::Scroll> TrackpadGesture::scroll(int dx, int dy, int64_t ms) {
    std::vector<Scroll> out = tick(ms);
    // The thumb back on the trackpad catches a flick.
    if (m_flinging) {
        m_flinging = false;
        m_begun    = false;
        out.push_back({0, 0, Phase::End});
    }
    const bool    fresh = begin(ms);
    const int64_t dt    = fresh ? 8 : ms - m_lastMs;
    m_lastMs            = ms;
    double fx = dx, fy = dy;
    if (!filter(fx, fy))
        return out;
    const double g  = gain(std::hypot(fx, fy), dt);
    const double px = whole(m_carryX, fx * g);
    const double py = whole(m_carryY, fy * g);
    if (px == 0 && py == 0)
        return out;
    out.push_back({px, py, m_begun ? Phase::Update : Phase::Begin});
    m_begun = true;
    m_samples.push_back({ms, px, py});
    while (!m_samples.empty() && m_samples.front().ms < ms - m_tuning.velocityWindowMs)
        m_samples.erase(m_samples.begin());
    m_swipePixels += std::hypot(px, py);
    return out;
}

std::vector<TrackpadGesture::Step> TrackpadGesture::navigate(int dx, int dy, int64_t ms) {
    tick(ms);
    const bool    fresh = begin(ms);
    const int64_t dt    = fresh ? 8 : ms - m_lastMs;
    m_lastMs            = ms;
    std::vector<Step> out;
    double            fx = dx, fy = dy;
    if (!filter(fx, fy))
        return out;
    // A selection moves along one axis at a time: a diagonal swipe goes the
    // way it went further.
    if (m_axis == Axis::Free) {
        if (std::abs(m_travelX) >= std::abs(m_travelY))
            fy = 0;
        else
            fx = 0;
    }
    const double speed = std::hypot(fx, fy) * 8.0 / std::max<double>(double(dt), 4.0);
    const double step =
        speed >= m_tuning.fastStepSpeed ? m_tuning.fastStepCounts : m_tuning.stepCounts;
    m_stepX += fx;
    m_stepY += fy;
    while (std::abs(m_stepX) >= step) {
        const int s = m_stepX > 0 ? 1 : -1;
        out.push_back({s, 0});
        m_stepX -= s * step;
    }
    while (std::abs(m_stepY) >= step) {
        const int s = m_stepY > 0 ? 1 : -1;
        out.push_back({0, s});
        m_stepY -= s * step;
    }
    return out;
}

void TrackpadGesture::endSwipe(std::vector<Scroll> &out, int64_t ms) {
    m_inSwipe = false;
    if (!m_begun)
        return;
    double sumX = 0, sumY = 0;
    for (const Sample &s : m_samples) {
        if (s.ms >= m_lastMs - m_tuning.velocityWindowMs) {
            sumX += s.px;
            sumY += s.py;
        }
    }
    // Each sample is about a frame's movement: the span runs from the frame
    // before the first.
    const double span =
        m_samples.empty() ? 1.0 : std::max(16.0, double(m_lastMs - m_samples.front().ms) + 8.0);
    double       vx = sumX / span, vy = sumY / span;
    const double v = std::hypot(vx, vy);
    if (v >= m_tuning.flingMinVelocity && m_swipePixels >= m_tuning.flingMinTravel) {
        const double boost = std::min(m_tuning.flingBoost, m_tuning.maxFling / v);
        m_flingVx          = vx * boost;
        m_flingVy          = vy * boost;
        m_flinging         = true;
        // From now: the gap that showed the swipe had ended is not made up
        // at once, which would jump.
        m_flingMs = ms;
        m_carryX = m_carryY = 0;
        return;
    }
    m_begun = false;
    out.push_back({0, 0, Phase::End});
}

std::vector<TrackpadGesture::Scroll> TrackpadGesture::tick(int64_t ms) {
    std::vector<Scroll> out;
    if (m_inSwipe && ms - m_lastMs > m_tuning.endMs)
        endSwipe(out, ms);
    if (!m_flinging || ms <= m_flingMs)
        return out;
    const double dt    = double(ms - m_flingMs);
    m_flingMs          = ms;
    const double decay = std::exp(-dt / m_tuning.flingTauMs);
    // The distance an exponentially slowing flick covers in `dt`.
    const double travel = m_tuning.flingTauMs * (1.0 - decay);
    const double px     = whole(m_carryX, m_flingVx * travel);
    const double py     = whole(m_carryY, m_flingVy * travel);
    m_flingVx *= decay;
    m_flingVy *= decay;
    if (px != 0 || py != 0)
        out.push_back({px, py, Phase::Momentum});
    if (std::hypot(m_flingVx, m_flingVy) < m_tuning.flingStop) {
        m_flinging = false;
        m_begun    = false;
        out.push_back({0, 0, Phase::End});
    }
    return out;
}

std::vector<TrackpadGesture::Scroll> TrackpadGesture::stop() {
    std::vector<Scroll> out;
    if (m_begun || m_flinging)
        out.push_back({0, 0, Phase::End});
    m_inSwipe = m_flinging = m_begun = false;
    return out;
}
