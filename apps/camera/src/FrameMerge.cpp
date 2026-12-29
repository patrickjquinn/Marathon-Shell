// SPDX-FileCopyrightText: 2026 Patrick Quinn
// SPDX-License-Identifier: Apache-2.0
#include "FrameMerge.h"

#include <algorithm>
#include <atomic>
#include <cmath>
#include <cstdlib>
#include <cstring>
#include <limits>
#include <thread>

namespace {

    // Tiles overlap by half, under a window whose halves add up to one.
    constexpr int kTile = 32, kStep = kTile / 2;
    // A whole frame's weight.
    constexpr int kOne = 64;
    // The means of cells this size are compared, below the noise of a pixel.
    constexpr int kCell = 4;

    template <typename F>
    void parallel(int count, F &&work) {
        const int        threads = std::clamp(int(std::thread::hardware_concurrency()), 1, 6);
        std::atomic<int> next{0};
        std::vector<std::thread> pool;
        const auto               run = [&] {
            for (int i; (i = next++) < count;)
                work(i);
        };
        for (int t = 1; t < threads; ++t)
            pool.emplace_back(run);
        run();
        for (std::thread &thread : pool)
            thread.join();
    }

    // Sum of absolute differences of two blocks, in the shape the compiler
    // turns into the CPU's own instructions.
    template <int W, int H>
    uint32_t sad(const uint8_t *a, int strideA, const uint8_t *b, int strideB) {
        uint32_t sum = 0;
        for (int y = 0; y < H; ++y, a += strideA, b += strideB)
            for (int x = 0; x < W; ++x)
                sum += uint32_t(std::abs(int(a[x]) - int(b[x])));
        return sum;
    }

    // Halves in 0..8 across a tile, the overlapping tile's adding up to 8.
    std::array<uint8_t, kTile> window() {
        std::array<uint8_t, kTile> w{};
        for (int i = 0; i < kStep; ++i) {
            const double s           = std::sin(M_PI / 2 * (i + 0.5) / kStep);
            w[size_t(i)]             = uint8_t(std::lround(8 * s * s));
            w[size_t(kTile - 1 - i)] = w[size_t(i)];
        }
        for (int i = 0; i < kStep; ++i)
            w[size_t(kStep + i)] = uint8_t(8 - w[size_t(i)]);
        return w;
    }

} // namespace

FrameMerge::FrameMerge(const Nv12Frame &reference)
    : m_reference(reference)
    , m_pyramid(pyramidOf(reference))
    , m_tilesX((reference.width - kStep) / kStep)
    , m_tilesY((reference.height - kStep) / kStep)
    , m_y(size_t(reference.width) * size_t(reference.height))
    , m_uv(size_t(reference.width) * size_t(reference.height / 2))
    , m_weightY(m_y.size(), 8 * 8 * kOne / 8)
    , m_weightUv(m_uv.size() / 2, 8 * 8 * kOne / 8) {
    const int w = reference.width;
    parallel(reference.height, [&](int y) {
        const uint8_t *row = reference.y + size_t(y) * size_t(reference.stride);
        for (int x = 0; x < w; ++x)
            m_y[size_t(y) * size_t(w) + size_t(x)] = uint32_t(row[x]) * 8 * kOne;
        if (y < reference.height / 2) {
            const uint8_t *uv = reference.uv + size_t(y) * size_t(reference.stride);
            for (int x = 0; x < w; ++x)
                m_uv[size_t(y) * size_t(w) + size_t(x)] = uint32_t(uv[x]) * 8 * kOne;
        }
    });
}

FrameMerge::Pyramid FrameMerge::pyramidOf(const Nv12Frame &frame) {
    Pyramid levels;
    for (int l = 0; l < kLevels; ++l) {
        const uint8_t *src    = l ? levels[size_t(l - 1)].data.data() : frame.y;
        const int      stride = l ? levels[size_t(l - 1)].width : frame.stride;
        const int      width  = (l ? levels[size_t(l - 1)].width : frame.width) / 2;
        const int      height = (l ? levels[size_t(l - 1)].height : frame.height) / 2;
        Plane         &dst    = levels[size_t(l)];
        dst.width             = width;
        dst.height            = height;
        dst.data.resize(size_t(width) * size_t(height));
        parallel(height, [&](int y) {
            const uint8_t *a = src + size_t(2 * y) * size_t(stride), *b = a + stride;
            uint8_t       *o = dst.data.data() + size_t(y) * size_t(width);
            for (int x = 0; x < width; ++x)
                o[x] = uint8_t((a[2 * x] + a[2 * x + 1] + b[2 * x] + b[2 * x + 1] + 2) >> 2);
        });
    }
    return levels;
}

// Coarse to fine: the smallest level looks widest, and each finer one looks
// near what its neighbourhood found.
std::vector<FrameMerge::Vector> FrameMerge::align(const Nv12Frame &frame,
                                                  const Pyramid   &pyramid) const {
    constexpr int       kBlock = 16;
    std::vector<Vector> coarse;
    int                 coarseX = 0, coarseY = 0;
    for (int l = kLevels - 1; l >= 0; --l) {
        const Plane &ref = m_pyramid[size_t(l)], &alt = pyramid[size_t(l)];
        const int    nx = std::max(1, ref.width / kBlock), ny = std::max(1, ref.height / kBlock);
        const int    reach = l == kLevels - 1 ? 6 : 2;
        std::vector<Vector> found(size_t(nx) * size_t(ny));
        parallel(ny, [&](int ty) {
            for (int tx = 0; tx < nx; ++tx) {
                const int      x0   = std::min(tx * kBlock, ref.width - kBlock);
                const int      y0   = std::min(ty * kBlock, ref.height - kBlock);
                const uint8_t *r    = ref.data.data() + size_t(y0) * size_t(ref.width) + x0;
                uint32_t       best = std::numeric_limits<uint32_t>::max();
                Vector         at;
                const auto     look = [&](int vx, int vy) {
                    const int x = x0 + vx, y = y0 + vy;
                    if (x < 0 || y < 0 || x + kBlock > alt.width || y + kBlock > alt.height)
                        return;
                    // Staying put wins a tie: flat tiles match anywhere.
                    const uint32_t cost =
                        sad<kBlock, kBlock>(r, ref.width,
                                            alt.data.data() + size_t(y) * size_t(alt.width) + x,
                                            alt.width) +
                        uint32_t(4 * (std::abs(vx) + std::abs(vy)));
                    if (cost < best) {
                        best = cost;
                        at   = {int16_t(vx), int16_t(vy)};
                    }
                };
                std::array<Vector, 5> starts{};
                int                   count = 1;
                if (!coarse.empty()) {
                    count = 0;
                    for (const auto &[dx, dy] :
                         {std::pair{0, 0}, {-1, 0}, {1, 0}, {0, -1}, {0, 1}}) {
                        const int    cx         = std::clamp(tx / 2 + dx, 0, coarseX - 1);
                        const int    cy         = std::clamp(ty / 2 + dy, 0, coarseY - 1);
                        const Vector v          = coarse[size_t(cy) * size_t(coarseX) + size_t(cx)];
                        starts[size_t(count++)] = {int16_t(2 * v.x), int16_t(2 * v.y)};
                    }
                }
                for (int s = 0; s < count; ++s)
                    look(starts[size_t(s)].x, starts[size_t(s)].y);
                const Vector centre = best == std::numeric_limits<uint32_t>::max() ? Vector{} : at;
                for (int vy = -reach; vy <= reach; ++vy)
                    for (int vx = -reach; vx <= reach; ++vx)
                        look(centre.x + vx, centre.y + vy);
                found[size_t(ty) * size_t(nx) + size_t(tx)] = at;
            }
        });
        coarse  = std::move(found);
        coarseX = nx;
        coarseY = ny;
    }
    // The tiles, to the pixel.
    std::vector<Vector> tiles(size_t(m_tilesX) * size_t(m_tilesY));
    parallel(m_tilesY, [&](int ty) {
        for (int tx = 0; tx < m_tilesX; ++tx) {
            const int      x0 = tx * kStep, y0 = ty * kStep;
            const uint8_t *r    = m_reference.y + size_t(y0) * size_t(m_reference.stride) + x0;
            const int      cx   = std::min((x0 + kStep) / kTile, coarseX - 1);
            const int      cy   = std::min((y0 + kStep) / kTile, coarseY - 1);
            const Vector   v    = coarse[size_t(cy) * size_t(coarseX) + size_t(cx)];
            uint32_t       best = std::numeric_limits<uint32_t>::max();
            Vector         at{std::numeric_limits<int16_t>::max(), 0};
            for (int dy = -1; dy <= 1; ++dy) {
                for (int dx = -1; dx <= 1; ++dx) {
                    const int vx = 2 * v.x + dx, vy = 2 * v.y + dy, x = x0 + vx, y = y0 + vy;
                    if (x < 0 || y < 0 || x + kTile > frame.width || y + kTile > frame.height)
                        continue;
                    const uint32_t cost = sad<kTile, kTile>(
                        r, m_reference.stride, frame.y + size_t(y) * size_t(frame.stride) + x,
                        frame.stride);
                    if (cost < best) {
                        best = cost;
                        at   = {int16_t(vx), int16_t(vy)};
                    }
                }
            }
            tiles[size_t(ty) * size_t(m_tilesX) + size_t(tx)] = at;
        }
    });
    return tiles;
}

// Tiles about as bright and as far from the centre as each other share a noise.
int FrameMerge::noiseClass(int tileX, int tileY) const {
    const Plane &small = m_pyramid[3];
    const int    x     = std::min((tileX + 1) * kStep / 16, small.width - 1);
    const int    y     = std::min((tileY + 1) * kStep / 16, small.height - 1);
    const int    luma  = small.data[size_t(y) * size_t(small.width) + size_t(x)] * kLumas / 256;
    const double dx    = 2.0 * (tileX + 1) / (m_tilesX + 1) - 1,
                 dy    = 2.0 * (tileY + 1) / (m_tilesY + 1) - 1;
    const int    ring  = std::min(kRings - 1, int(std::sqrt((dx * dx + dy * dy) / 2) * kRings));
    return ring * kLumas + luma;
}

void FrameMerge::add(const Nv12Frame &frame) {
    const std::vector<Vector> vectors = align(frame, pyramidOf(frame));
    const size_t              tiles   = vectors.size();

    // The noise: what the steadier tiles of a class still differ by.
    std::vector<float>   differs(tiles, -1.0f);
    std::vector<uint8_t> classes(tiles);
    parallel(m_tilesY, [&](int ty) {
        for (int tx = 0; tx < m_tilesX; ++tx) {
            const size_t t = size_t(ty) * size_t(m_tilesX) + size_t(tx);
            const Vector v = vectors[t];
            classes[t]     = uint8_t(noiseClass(tx, ty));
            if (v.x == std::numeric_limits<int16_t>::max())
                continue;
            const int x0 = tx * kStep, y0 = ty * kStep;
            differs[t] =
                float(sad<kTile, kTile>(
                    m_reference.y + size_t(y0) * size_t(m_reference.stride) + x0,
                    m_reference.stride,
                    frame.y + size_t(y0 + v.y) * size_t(frame.stride) + x0 + v.x, frame.stride)) /
                (kTile * kTile);
        }
    });
    std::array<std::vector<float>, size_t(kLumas * kRings)> samples;
    std::vector<float>                                      all;
    for (size_t t = 0; t < tiles; ++t) {
        if (differs[t] >= 0) {
            samples[classes[t]].push_back(differs[t]);
            all.push_back(differs[t]);
        }
    }
    if (all.empty())
        return;
    const auto quantile = [](std::vector<float> &v) {
        const auto at = v.begin() + ptrdiff_t(v.size() * 3 / 10);
        std::nth_element(v.begin(), at, v.end());
        return *at;
    };
    const float                                usual = std::max(quantile(all), 0.4f);
    std::array<float, size_t(kLumas * kRings)> noise{};
    for (size_t c = 0; c < noise.size(); ++c) {
        // From the mean difference of two noisy pixels to one's deviation. A
        // class that is all motion must not pass for noise.
        const float d =
            samples[c].size() >= 24 ? std::clamp(quantile(samples[c]), 0.4f, 3 * usual) : usual;
        noise[c] = d / 1.128f;
    }

    static const std::array<uint8_t, kTile> win = window();
    const int                               w   = m_reference.width;
    const auto                              row = [&](int ty) {
        for (int tx = 0; tx < m_tilesX; ++tx) {
            const size_t t = size_t(ty) * size_t(m_tilesX) + size_t(tx);
            const Vector v = vectors[t];
            if (differs[t] < 0)
                continue;
            const float    sigma = noise[classes[t]];
            const int      x0 = tx * kStep, y0 = ty * kStep;
            const uint8_t *ref = m_reference.y + size_t(y0) * size_t(m_reference.stride) + x0;
            const uint8_t *alt = frame.y + size_t(y0 + v.y) * size_t(frame.stride) + x0 + v.x;
            // A cell's mean differs by a third of the pixels' noise from noise
            // alone; past that its weight falls, and its neighbours' with it.
            constexpr int kCells = kTile / kCell;
            int           weight[kCells + 2][kCells + 2];
            const float   from = 1.1f * sigma, over = 1.1f * sigma;
            for (int cy = 0; cy < kCells; ++cy) {
                for (int cx = 0; cx < kCells; ++cx) {
                    int sum = 0;
                    for (int y = 0; y < kCell; ++y)
                        for (int x = 0; x < kCell; ++x)
                            sum += ref[(cy * kCell + y) * m_reference.stride + cx * kCell + x] -
                                alt[(cy * kCell + y) * frame.stride + cx * kCell + x];
                    const float d = std::abs(float(sum)) / (kCell * kCell);
                    weight[cy + 1][cx + 1] =
                        int(float(kOne) * std::clamp(1 - (d - from) / over, 0.0f, 1.0f));
                }
            }
            for (int i = 0; i < kCells + 2; ++i) {
                const int k           = std::clamp(i, 1, kCells);
                weight[0][i]          = weight[1][k];
                weight[kCells + 1][i] = weight[kCells][k];
                weight[i][0]          = weight[k][1];
                weight[i][kCells + 1] = weight[k][kCells];
            }
            int even[kCells][kCells];
            for (int cy = 0; cy < kCells; ++cy)
                for (int cx = 0; cx < kCells; ++cx) {
                    int least = kOne;
                    for (int y = 0; y < 3; ++y)
                        for (int x = 0; x < 3; ++x)
                            least = std::min(least, weight[cy + y][cx + x]);
                    even[cy][cx] = (weight[cy + 1][cx + 1] + least) / 2;
                }
            for (int y = 0; y < kTile; ++y) {
                uint32_t      *sum = m_y.data() + size_t(y0 + y) * size_t(w) + x0;
                uint16_t      *tot = m_weightY.data() + size_t(y0 + y) * size_t(w) + x0;
                const uint8_t *a   = alt + y * frame.stride;
                for (int x = 0; x < kTile; ++x) {
                    const int k = even[y / kCell][x / kCell] * win[size_t(y)] * win[size_t(x)] / 8;
                    sum[x] += uint32_t(k * a[x]);
                    tot[x] = uint16_t(tot[x] + k);
                }
            }
            // The colour follows at half the size.
            const int cx0 = x0 / 2, cy0 = y0 / 2;
            const int cvx = (v.x + (v.x > 0)) >> 1, cvy = (v.y + (v.y > 0)) >> 1;
            if (cx0 + cvx < 0 || cy0 + cvy < 0 || cx0 + cvx + kStep > w / 2 ||
                cy0 + cvy + kStep > m_reference.height / 2)
                continue;
            for (int y = 0; y < kStep; ++y) {
                uint32_t      *sum = m_uv.data() + size_t(cy0 + y) * size_t(w) + 2 * cx0;
                uint16_t      *tot = m_weightUv.data() + size_t(cy0 + y) * size_t(w / 2) + cx0;
                const uint8_t *a =
                    frame.uv + size_t(cy0 + cvy + y) * size_t(frame.stride) + 2 * (cx0 + cvx);
                for (int x = 0; x < kStep; ++x) {
                    const int k = even[2 * y / kCell][2 * x / kCell] * win[size_t(2 * y)] *
                        win[size_t(2 * x)] / 8;
                    sum[2 * x] += uint32_t(k * a[2 * x]);
                    sum[2 * x + 1] += uint32_t(k * a[2 * x + 1]);
                    tot[x] = uint16_t(tot[x] + k);
                }
            }
        }
    };
    // Neighbouring rows of tiles share pixels.
    parallel((m_tilesY + 1) / 2, [&](int i) { row(2 * i); });
    parallel(m_tilesY / 2, [&](int i) { row(2 * i + 1); });
}

void FrameMerge::finish(std::vector<uint8_t> &nv12) const {
    nv12.resize(m_y.size() + m_uv.size());
    uint8_t     *y = nv12.data(), *uv = y + m_y.size();
    const size_t w = size_t(m_reference.width);
    parallel(m_reference.height, [&](int row) {
        for (size_t i = size_t(row) * w; i < size_t(row + 1) * w; ++i)
            y[i] = uint8_t((m_y[i] + m_weightY[i] / 2) / m_weightY[i]);
    });
    parallel(m_reference.height / 2, [&](int row) {
        for (size_t i = size_t(row) * w; i < size_t(row + 1) * w; ++i)
            uv[i] = uint8_t((m_uv[i] + m_weightUv[i / 2] / 2) / m_weightUv[i / 2]);
    });
}

double FrameMerge::averaged() const {
    double sum = 0;
    for (const uint16_t weight : m_weightY)
        sum += weight;
    return sum / double(m_weightY.size()) / (8 * kOne);
}
