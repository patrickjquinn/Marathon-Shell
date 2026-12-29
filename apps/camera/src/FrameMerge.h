// SPDX-FileCopyrightText: 2026 Patrick Quinn
// SPDX-License-Identifier: Apache-2.0
#pragma once

#include <array>
#include <cstdint>
#include <vector>

// An NV12 frame, its two planes `stride` bytes a row.
struct Nv12Frame {
    const uint8_t *y      = nullptr;
    const uint8_t *uv     = nullptr;
    int            stride = 0;
    int            width  = 0;
    int            height = 0;
};

// Averages a burst onto its first frame, for less noise. Each tile of a later
// frame is found where the hand or the subject took it, and weighs less where
// it still differs from the first by more than noise, so what moved stays as
// the first frame had it. The noise is measured from the burst itself, by
// brightness and distance from the centre: a lens shading correction raises
// it towards the corners.
class FrameMerge {
  public:
    // The frame must outlive the merge.
    explicit FrameMerge(const Nv12Frame &reference);

    void add(const Nv12Frame &frame);
    // Both planes, width bytes a row.
    void finish(std::vector<uint8_t> &nv12) const;

    // Frames' worth of averaging the pixels got, 1 to the frames given.
    double averaged() const;

  private:
    struct Plane {
        std::vector<uint8_t> data;
        int                  width = 0, height = 0;
    };
    struct Vector {
        int16_t x = 0, y = 0;
    };
    static constexpr int kLevels = 4;
    using Pyramid                = std::array<Plane, kLevels>;
    static constexpr int kLumas = 8, kRings = 6;

    static Pyramid       pyramidOf(const Nv12Frame &frame);
    std::vector<Vector>  align(const Nv12Frame &frame, const Pyramid &pyramid) const;
    int                  noiseClass(int tileX, int tileY) const;

    Nv12Frame            m_reference;
    Pyramid              m_pyramid;
    int                  m_tilesX, m_tilesY;
    // The weighted sums, and the weights: 64 is a whole frame.
    std::vector<uint32_t> m_y, m_uv;
    std::vector<uint16_t> m_weightY, m_weightUv;
};
