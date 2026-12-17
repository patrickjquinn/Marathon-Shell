#pragma once

// The calls einkinput.h makes into crates/marathon-shell-native/src/eink.rs;
// test_einkinput.cpp defines them.
namespace marathon::eink {
    void     press(float x, float y) noexcept;
    void     motion(float x, float y) noexcept;
    void     release() noexcept;
    void     scroll() noexcept;
    void     key() noexcept;
    void     refresh() noexcept;
    unsigned held_ms() noexcept;
} // namespace marathon::eink
