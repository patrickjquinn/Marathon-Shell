"""Loudness, true peak and limiting for the Marathon sound set (numpy only).

Loudness is ITU-R BS.1770-4 integrated loudness (K-weighting, 400 ms
blocks, absolute and relative gates). True peak is read at 4x oversampling.
"""

import subprocess

import numpy as np

SR = 48000

# BS.1770 K-weighting at 48 kHz: high shelf, then high pass.
_K = (
    ([1.53512485958697, -2.69169618940638, 1.19839281085285], [1.0, -1.69065929318241, 0.73248077421585]),
    ([1.0, -2.0, 1.0], [1.0, -1.99004745483398, 0.99007225036621]),
)


def _biquads(x, sections):
    """Filters x (frames, channels) by IIR sections, exactly, in the frequency domain."""
    n = len(x)
    size = 1 << int(np.ceil(np.log2(n + SR)))
    z = np.exp(-2j * np.pi * np.fft.rfftfreq(size))
    h = np.ones_like(z)
    for b, a in sections:
        h *= np.polyval(b[::-1], z) / np.polyval(a[::-1], z)
    spec = np.fft.rfft(x, size, axis=0) * h[:, None]
    return np.fft.irfft(spec, size, axis=0)[:n]


def loudness(x):
    """Integrated loudness in LUFS of x, shape (frames, 2)."""
    y = _biquads(x, _K)
    block, step = int(0.4 * SR), int(0.1 * SR)
    if len(y) < block:
        y = np.pad(y, ((0, block - len(y)), (0, 0)))
    starts = np.arange(0, len(y) - block + 1, step)
    power = np.cumsum(np.vstack([np.zeros((1, y.shape[1])), y**2]), axis=0)
    z = ((power[starts + block] - power[starts]) / block).sum(axis=1)
    lk = -0.691 + 10 * np.log10(np.maximum(z, 1e-20))
    z = z[lk > -70]
    if not len(z):
        return -70.0
    gate = -0.691 + 10 * np.log10(z.mean()) - 10
    z = z[-0.691 + 10 * np.log10(z) > gate]
    return float(-0.691 + 10 * np.log10(z.mean()))


def oversample(x, factor=4):
    n = len(x)
    spec = np.fft.rfft(x, axis=0)
    out = np.fft.irfft(spec, n * factor, axis=0) * factor
    return out


def true_peak(x):
    """True peak in dBTP, read at 4x."""
    pad = np.pad(x, ((64, 64), (0, 0)))
    return float(20 * np.log10(np.abs(oversample(pad)).max() + 1e-12))


def _sliding_min(g, w):
    """Minimum of g over a centred window of w samples (van Herk / Gil-Werman)."""
    half = w // 2
    p = np.pad(g, (half, w - half - 1 + (-(len(g) + w - 1)) % w), constant_values=1.0)
    blocks = p.reshape(-1, w)
    pre = np.minimum.accumulate(blocks, axis=1).ravel()
    suf = np.minimum.accumulate(blocks[:, ::-1], axis=1)[:, ::-1].ravel()
    i = np.arange(len(g))
    return np.minimum(suf[i], pre[i + w - 1])


def _box(g, w):
    """Centred moving average of g over w samples."""
    half = w // 2
    c = np.concatenate([[0.0], np.cumsum(np.pad(g, (half, w - half - 1), mode="edge"))])
    return (c[w:] - c[:-w]) / w


def limit(x, ceiling_db, loop=False, attack=0.004, release=0.06):
    """Brickwall-limits x to ceiling_db (true peak), smoothly."""
    ceiling = 10 ** (ceiling_db / 20)
    pad = int(release * SR) * 2
    y = np.concatenate([x[-pad:], x, x[:pad]]) if loop else np.pad(x, ((pad, pad), (0, 0)))
    peak = np.abs(oversample(y)).reshape(len(y), 4, -1).max(axis=(1, 2))
    g = np.minimum(1.0, ceiling / np.maximum(peak, 1e-12))
    for span in (attack, release):
        w = int(span * SR) | 1
        g = _box(_sliding_min(g, w), w)
    return (y * g[:, None])[pad:-pad]


def master(x, target_lufs, ceiling_db=-1.5, loop=False, measure=None):
    """Gains x to target_lufs and keeps its true peak under ceiling_db.

    Loudness is read over x[:measure], the part that ships.
    """
    for _ in range(6):
        x = x * 10 ** ((target_lufs - loudness(x[:measure])) / 20)
        if true_peak(x) <= ceiling_db:
            break
        x = limit(x, ceiling_db - 0.1, loop)
    if true_peak(x) > ceiling_db:
        x = x * 10 ** ((ceiling_db - true_peak(x)) / 20)
    return x


def decode(path):
    """Decodes any audio file to 48 kHz float stereo with ffmpeg."""
    raw = subprocess.run(
        ["ffmpeg", "-v", "error", "-i", str(path), "-f", "f32le", "-ac", "2", "-ar", str(SR), "-"],
        check=True, capture_output=True,
    ).stdout
    return np.frombuffer(raw, dtype="<f4").reshape(-1, 2).astype(np.float64)
