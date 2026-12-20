#!/usr/bin/env python3
"""Marathon's sound set: ringtones, notifications, alarms and timers.

Every sound is synthesised here (numpy only); ffmpeg encodes Ogg Vorbis.
The same script makes the same files, so the set is ours outright.

    python3 scripts/sounds/marathon-sounds.py [--only NAME ...] [--out DIR]

The signature is the mark's M, a course profile: rise, rise, valley,
resolve (1-5-6-3-5). The default ringtone, notification and alarm open
with it.
"""

import argparse
import subprocess
import sys
import zlib
from pathlib import Path

import numpy as np

sys.path.insert(0, str(Path(__file__).resolve().parent))
from mastering import SR, decode, master, true_peak  # noqa: E402

OUT = Path(__file__).resolve().parents[2] / "shell/resources/sounds"
TWO_PI = 2 * np.pi
MOTIF = [(0, 0), (0.5, 7), (1, 9), (2, 4), (3, 7)]  # beat, semitones over the tonic

# Loudness per category, LUFS. Reveille is the heavy sleepers' alarm.
TARGET = {"ringtones": -11.0, "notifications": -12.0, "alarms": -11.0, "timers": -12.0}
LOUD = -7.0


# ---- pitch and harmony ------------------------------------------------------

def midi(note):
    if not isinstance(note, str):
        return note
    names = {"C": 0, "D": 2, "E": 4, "F": 5, "G": 7, "A": 9, "B": 11}
    pc = names[note[0]] + note[1:].count("#") - note[1:].count("b")
    return 12 * (int(note.lstrip("ABCDEFG#b")) + 1) + pc


def hz(note):
    return 440.0 * 2 ** ((midi(note) - 69) / 12)


QUALITY = {
    "": (0, 4, 7), "m": (0, 3, 7), "maj7": (0, 4, 7, 11), "m7": (0, 3, 7, 10),
    "7": (0, 4, 7, 10), "add9": (0, 4, 7, 14), "sus2": (0, 2, 7), "sus4": (0, 5, 7),
    "maj9": (0, 4, 7, 11, 14), "m9": (0, 3, 7, 10, 14), "6": (0, 4, 7, 9), "9sus": (0, 5, 7, 10, 14),
}


def chord(root, quality=""):
    r = midi(root)
    return [r + i for i in QUALITY[quality]]


# ---- envelopes and helpers --------------------------------------------------

def t_axis(n):
    return np.arange(n) / SR


def ramp(n, seconds):
    """Raised-cosine fade-in over `seconds`, then 1."""
    k = max(1, int(seconds * SR))
    e = np.ones(n)
    k = min(k, n)
    e[:k] = 0.5 - 0.5 * np.cos(np.pi * np.arange(k) / k)
    return e


def release(n, hold, seconds):
    """1 until `hold`, then a raised-cosine fade to 0 over `seconds`."""
    e = np.ones(n)
    a, b = int(hold * SR), int((hold + seconds) * SR)
    if a < n:
        k = np.arange(min(b, n) - a)
        e[a:min(b, n)] = 0.5 + 0.5 * np.cos(np.pi * k / max(1, b - a))
        e[min(b, n):] = 0.0
    return e


def fft_filter(x, response, circular=False):
    """Zero-phase filter of a 1-D or (n, 2) signal by response(freqs)."""
    n = len(x)
    size = n if circular else 1 << int(np.ceil(np.log2(n * 2)))
    spec = np.fft.rfft(x, size, axis=0)
    gain = response(np.fft.rfftfreq(size, 1 / SR))
    spec *= gain if x.ndim == 1 else gain[:, None]
    return np.fft.irfft(spec, size, axis=0)[:n]


def lowpass(fc, order=2):
    return lambda f: 1 / np.sqrt(1 + (f / fc) ** (2 * order))


def highpass(fc, order=2):
    return lambda f: 1 / np.sqrt(1 + (fc / np.maximum(f, 1e-3)) ** (2 * order))


def modes(f, spec, n, detune=0.0, attack=0.002):
    """Sum of decaying partials: spec is (ratio, amplitude, decay seconds)."""
    t = t_axis(n)
    out = np.zeros(n)
    for ratio, amp, tau in spec:
        fr = f * ratio
        if fr > 17000:
            continue
        e = amp * np.exp(-t / tau)
        if detune:
            c = 2 ** (detune / 1200 / 2)
            out += 0.5 * e * (np.sin(TWO_PI * fr * c * t) + np.sin(TWO_PI * fr / c * t))
        else:
            out += e * np.sin(TWO_PI * fr * t)
    return out * ramp(n, attack)


# ---- instruments: (frequency, velocity, hold seconds, rng) -> mono ----------

def damped(out, hold, damp):
    """A hand on the bar: stops the ring `hold` seconds in."""
    if not damp:
        return out
    n = min(len(out), int((hold + 0.15) * SR))
    return out[:n] * release(n, hold, 0.12)


def bell(f, vel, hold, rng, damp=False):
    """A soft modern bell: near-harmonic modes with a shimmer of beating."""
    tau = 2.2 * (523 / f) ** 0.5
    b = vel ** 0.7
    spec = [(1, 1, tau), (2.0, 0.42 * b, tau * 0.55), (3.01, 0.2 * b, tau * 0.3),
            (4.17, 0.12 * b, tau * 0.2), (5.43, 0.07 * b, tau * 0.12), (6.79, 0.04 * b, tau * 0.08)]
    return damped(vel * modes(f, spec, int((tau * 6 + 0.1) * SR), detune=3.0, attack=0.0015), hold, damp)


def glass(f, vel, hold, rng, damp=False):
    """Struck glass bar: free-bar modes, long and pure."""
    tau = 2.6 * (880 / f) ** 0.45
    b = vel ** 0.8
    spec = [(1, 1, tau), (2.756, 0.22 * b, tau * 0.35), (5.404, 0.07 * b, tau * 0.15), (8.933, 0.025 * b, tau * 0.08)]
    return damped(vel * modes(f, spec, int((tau * 6 + 0.1) * SR), detune=1.5, attack=0.002), hold, damp)


def marimba(f, vel, hold, rng, damp=False):
    """Tuned rosewood bar over a resonator, with a soft mallet."""
    tau = float(np.clip(0.9 * (262 / f) ** 0.7, 0.18, 1.6))
    b = vel ** 1.2
    spec = [(1, 1, tau), (3.99, 0.3 * b, tau * 0.18), (9.85, 0.09 * b, tau * 0.06)]
    n = int((tau * 5 + 0.05) * SR)
    out = modes(f, spec, n, attack=0.001)
    k = int(0.004 * SR)
    click = rng.standard_normal(k) * np.exp(-np.arange(k) / (0.0008 * SR))
    out[:k] += 0.12 * b * fft_filter(click, lowpass(2500 + 3000 * vel))
    return damped(vel * out, hold, damp)


def kalimba(f, vel, hold, rng, damp=False):
    """Steel tine: a clean fundamental, a quick bright overtone."""
    tau = 1.5 * (440 / f) ** 0.5
    b = vel ** 1.0
    spec = [(1, 1, tau), (5.93, 0.16 * b, 0.09), (16.4, 0.05 * b, 0.025), (2.0, 0.04, tau * 0.4)]
    n = int((tau * 5 + 0.05) * SR)
    out = modes(f, spec, n, detune=2.0, attack=0.0008)
    k = int(0.006 * SR)
    out[:k] += 0.05 * b * rng.standard_normal(k) * np.exp(-np.arange(k) / (0.001 * SR))
    return damped(vel * out, hold, damp)


def ep(f, vel, hold, rng):
    """FM electric piano: a ratio-1 pair with decaying index, plus a tine."""
    n = int((hold + 1.2) * SR)
    t = t_axis(n)
    index = (0.8 + 2.4 * vel) * np.exp(-t / 0.35) + 0.35
    body = np.sin(TWO_PI * f * t + index * np.sin(TWO_PI * f * t))
    tine_f = f * 14 if f * 14 < 15000 else f * 7
    tine = 0.18 * vel * np.exp(-t / 0.04) * np.sin(TWO_PI * f * t + 1.6 * np.exp(-t / 0.015) * np.sin(TWO_PI * tine_f * t))
    amp = np.exp(-t / (2.4 * (262 / f) ** 0.4))
    return vel * (body + tine) * amp * ramp(n, 0.002) * release(n, hold, 0.35)


def fmbell(f, vel, hold, rng):
    """DX-style bell: inharmonic modulator, index falling to purity."""
    n = int(min(12.0, 3.2 * (523 / f) ** 0.3 * 6) * SR)
    t = t_axis(n)
    index = 3.2 * vel * np.exp(-t / 0.5) + 0.3
    y = np.sin(TWO_PI * f * t + index * np.sin(TWO_PI * f * 3.5 * t))
    y2 = 0.5 * np.sin(TWO_PI * f * 1.0018 * t + 0.6 * index * np.sin(TWO_PI * f * 1.4 * t))
    return vel * (y + y2) / 1.5 * np.exp(-t / (3.2 * (523 / f) ** 0.3)) * ramp(n, 0.0015)


def carillon(f, vel, hold, rng):
    """Tower bell: hum, prime, minor tierce, quint, nominal and above."""
    tau = 3.5 * (440 / f) ** 0.6
    b = vel ** 0.8
    spec = [(0.5, 0.45, tau * 1.6), (1, 0.8, tau), (1.183, 0.5 * b, tau * 0.7), (1.506, 0.25 * b, tau * 0.5),
            (2.0, 0.6 * b, tau * 0.45), (2.514, 0.18 * b, tau * 0.3), (2.662, 0.15 * b, tau * 0.28),
            (3.011, 0.12 * b, tau * 0.2), (4.166, 0.06 * b, tau * 0.12)]
    out = modes(f, spec, int(min(16.0, tau * 6) * SR), detune=2.5, attack=0.001)
    k = int(0.01 * SR)
    out[:k] += 0.1 * b * fft_filter(rng.standard_normal(k) * np.exp(-np.arange(k) / (0.002 * SR)), lowpass(4000))
    return vel * out


def phone_bell(f, vel, hold, rng):
    """A small steel gong bell, one clapper strike."""
    spec = [(1, 1, 0.9), (2.62, 0.45, 0.4), (4.13, 0.25, 0.22), (5.77, 0.12, 0.12)]
    return vel * modes(f, spec, int(4.5 * SR), detune=4.0, attack=0.002)


def pluck(f, vel, hold, rng):
    """Karplus-Strong string, run at a rate where the loop is a whole period."""
    period = max(4, int(round(SR / f)))
    rate = f * period
    t60 = 3.0 * (196 / f) ** 0.6
    g = 10 ** (-3 / (t60 * f))
    seconds = min(t60, hold + 0.25)
    count = int(seconds * rate) + 2 * period
    burst = rng.uniform(-1, 1, period)
    width = max(1, int(period * (0.5 - 0.4 * vel)))
    burst = np.convolve(burst, np.ones(width) / width, mode="same")
    burst -= burst.mean()
    y = np.zeros(count)
    y[:period] = burst
    for k in range(1, count // period):
        prev = y[(k - 1) * period:k * period]
        before = y[(k - 1) * period - 1] if k > 1 else 0.0
        y[k * period:(k + 1) * period] = g * (0.5 * prev + 0.5 * np.concatenate([[before], prev[:-1]]))
    pick = int(period * 0.2)
    y[pick:] -= 0.6 * y[:-pick]
    n = int(seconds * SR)
    out = np.interp(np.arange(n) * rate / SR, np.arange(count), y)
    return vel * 0.9 * out * ramp(n, 0.001) * release(n, seconds - 0.12, 0.12)


def pad(f, vel, hold, rng, bright=0.5, attack=0.9, rel=1.4):
    """Warm detuned voices with a soft harmonic rolloff; stereo."""
    n = int((hold + rel) * SR)
    t = t_axis(n)
    cutoff = 500 + 2200 * bright
    out = np.zeros((n, 2))
    for cents, pan in ((-7, -0.7), (0, 0.0), (7, 0.7)):
        fv = f * 2 ** (cents / 1200)
        v = np.zeros(n)
        for k in range(1, 40):
            if fv * k > 9000:
                break
            amp = (1 / k) * np.exp(-fv * k / cutoff)
            v += amp * np.sin(TWO_PI * fv * k * t + rng.uniform(0, TWO_PI))
        out += np.outer(v, _pan(pan))
    swell = 1 + 0.08 * np.sin(TWO_PI * 0.23 * t + rng.uniform(0, TWO_PI))
    env = ramp(n, attack) * release(n, hold, rel) * swell
    return vel * 0.18 * out * env[:, None]


def bass(f, vel, hold, rng):
    n = int((hold + 0.15) * SR)
    t = t_axis(n)
    y = np.sin(TWO_PI * f * t) + 0.28 * np.sin(TWO_PI * 2 * f * t) + 0.08 * np.sin(TWO_PI * 3 * f * t)
    env = (0.65 + 0.35 * np.exp(-t / 0.25)) * ramp(n, 0.006) * release(n, hold, 0.12)
    return vel * 0.4 * y * env


def lead(f, vel, hold, rng):
    """Bright, band-limited square for the heavy-sleeper alarm."""
    n = int((hold + 0.08) * SR)
    t = t_axis(n)
    y = np.zeros(n)
    for k in range(1, 30, 2):
        if f * k > 7000:
            break
        y += np.sin(TWO_PI * f * k * t) / k * np.exp(-f * k / 5000)
    env = (0.7 + 0.3 * np.exp(-t / 0.08)) * ramp(n, 0.003) * release(n, hold, 0.06)
    return vel * 0.55 * y * env


def shaker(f, vel, hold, rng):
    n = int(0.16 * SR)
    t = t_axis(n)
    noise = fft_filter(rng.standard_normal(n), lambda x: highpass(5000, 2)(x) * lowpass(11000, 2)(x))
    env = (1 - np.exp(-t / 0.006)) * np.exp(-t / 0.025)
    return vel * 0.35 * noise * env


def tick(f, vel, hold, rng):
    spec = [(1, 1, 0.025), (2.71, 0.45, 0.012), (4.4, 0.2, 0.006)]
    return vel * 0.5 * modes(f, spec, int(0.12 * SR), attack=0.0005)


def kick(f, vel, hold, rng):
    n = int(0.9 * SR)
    t = t_axis(n)
    freq = 48 + 70 * np.exp(-t / 0.035)
    phase = TWO_PI * np.cumsum(freq) / SR
    return vel * 0.8 * np.sin(phase) * np.exp(-t / 0.18) * ramp(n, 0.001)


def droplet(f, vel, hold, rng):
    """A drop into still water: a fast upward glide on a decaying sine."""
    n = int(0.45 * SR)
    t = t_axis(n)
    freq = f * (1 + 0.9 * (1 - np.exp(-t / 0.018)))
    phase = TWO_PI * np.cumsum(freq) / SR
    return vel * np.sin(phase) * np.exp(-t / 0.08) * ramp(n, 0.001)


def _pan(p):
    a = (p + 1) * np.pi / 4
    return np.array([np.cos(a), np.sin(a)])


# ---- reverb -----------------------------------------------------------------

def hadamard(m):
    h = np.array([[1.0]])
    while len(h) < m:
        h = np.block([[h, h], [h, -h]])
    return h / np.sqrt(m)


def reverb_ir(t60=1.8, damp=0.3, seconds=None, seed=1):
    """Stereo room: early reflections, then a 16-line feedback delay network."""
    rng = np.random.default_rng(seed)
    seconds = seconds or t60 * 1.3
    n = int(seconds * SR)
    lines, block = 16, 512
    delays = np.sort(rng.integers(560, 2900, lines)) | 1
    gains = 10 ** (-3 * delays / (SR * t60))
    feedback = hadamard(lines)
    u = np.zeros((lines, n + block))
    v = np.zeros((lines, n + block))
    u[:, 0] = rng.choice([-1.0, 1.0], lines) / np.sqrt(lines)
    for s in range(0, n, block):
        e = s + block
        for i, d in enumerate(delays):
            lo = s - d
            if e - d > 0:
                src = u[i, max(lo, 0):e - d]
                v[i, e - len(src):e] = src
        prev = v[:, s - 1:e - 1] if s else np.concatenate([np.zeros((lines, 1)), v[:, :block - 1]], axis=1)
        filtered = (1 - damp) * v[:, s:e] + damp * prev
        u[:, s:e] += gains[:, None] * (feedback @ filtered)
    taps = rng.choice([-1.0, 1.0], (2, lines))
    late = (taps @ v[:, :n]).T
    pre = int(0.014 * SR)
    late = np.concatenate([np.zeros((pre, 2)), late[:-pre]])
    early = np.zeros((n, 2))
    for ch in range(2):
        for k in range(10):
            at = int((0.004 + 0.05 * rng.random()) * SR)
            early[at, ch] += rng.choice([-1, 1]) * 0.8 ** k
    energy = lambda x: np.sqrt(np.sum(x ** 2) / 2)
    ir = 0.4 * early / energy(early) + late / energy(late)
    ir = fft_filter(ir, lambda f: highpass(220, 1)(f) * lowpass(9000, 1)(f))
    return ir / np.sqrt(np.sum(ir ** 2) / 2)


def convolve(x, ir, circular):
    """Stereo convolution; circular keeps a loop's tail wrapping into its start."""
    n = len(x)
    size = n if circular else 1 << int(np.ceil(np.log2(n + len(ir))))
    if circular and len(ir) > n:
        ir = ir[:n]
    xs = np.fft.rfft(x, size, axis=0)
    hs = np.fft.rfft(ir, size, axis=0)
    y = np.fft.irfft(xs * hs, size, axis=0)
    return y if circular else y[:n + len(ir)]


# ---- arrangement ------------------------------------------------------------

class Mix:
    """Notes on a beat grid; loops wrap their ringing back into their start.

    An alarm with a `body` (a beat) loops only from there once it has played
    through: what is played from `body` on, at full intensity, is a loop of
    its own that the opening rings into.
    """

    def __init__(self, name, bpm=120, beats=4, loop=False, room=(1.8, 0.3), body=None):
        self.rng = np.random.default_rng(zlib.crc32(name.encode()))
        self.spb = 60.0 / bpm
        self.length = beats * self.spb
        self.loop = loop
        self.room = room
        self.body = body
        cap = int((self.length + 24) * SR)
        self.dry = np.zeros((cap, 2))
        self.wet = np.zeros((cap, 2))
        if body is not None:
            self.body_dry = np.zeros((cap, 2))
            self.body_wet = np.zeros((cap, 2))
        self.swell = None

    def play(self, inst, beat, notes, dur=1.0, vel=0.8, pan=0.0, send=0.25, spread=0.0, **kw):
        notes = notes if isinstance(notes, (list, tuple)) else [notes]
        for i, note in enumerate(notes):
            at = beat * self.spb + i * spread
            body = self.body is not None and beat >= self.body
            v = vel * (self.swell(at) if self.swell and not body else 1.0)
            sig = inst(hz(note), v, dur * self.spb, self.rng, **kw)
            p = pan if len(notes) == 1 else pan + 0.5 * (i / max(1, len(notes) - 1) - 0.5)
            if body:
                self.add(sig, at - self.body * self.spb, p, send, self.body_dry, self.body_wet)
            else:
                self.add(sig, at, p, send)

    def add(self, sig, at, pan=0.0, send=0.25, dry=None, wet=None):
        dry = self.dry if dry is None else dry
        wet = self.wet if wet is None else wet
        sig = sig if sig.ndim == 2 else np.outer(sig, _pan(float(np.clip(pan, -1, 1))))
        k = min(len(sig), int(0.03 * SR))
        sig[-k:] *= (0.5 + 0.5 * np.cos(np.pi * np.arange(k) / k))[:, None]
        start = int(round(at * SR))
        end = min(start + len(sig), len(dry))
        dry[start:end] += sig[:end - start]
        wet[start:end] += send * sig[:end - start]

    def render(self):
        n = int(round(self.length * SR))
        ir = reverb_ir(*self.room, seed=zlib.crc32(b"room") % 1000)
        if self.body is not None:
            return self.render_body(n, ir)
        if self.loop:
            # The seam sits 20 ms before the downbeat, not on an attack.
            out = np.roll(self.circular(self.dry, self.wet, n, ir), int(0.02 * SR), axis=0)
        else:
            out = np.concatenate([self.dry, np.zeros((len(ir), 2))])
            out += convolve(self.wet, ir, circular=False)[:len(out)]
            out = trim(out)
        return fft_filter(out, tone, self.loop)

    @staticmethod
    def circular(dry, wet, n, ir):
        """dry and wet wrapped into n frames and through the room, as a loop."""
        d, w = np.zeros((n, 2)), np.zeros((n, 2))
        for k in range(0, len(dry), n):
            piece = slice(k, min(k + n, len(dry)))
            d[:piece.stop - k] += dry[piece]
            w[:piece.stop - k] += wet[piece]
        return d + convolve(w, ir, circular=True)

    def render_body(self, n, ir):
        """The opening and the body repeating after it, and where the loop is.

        The loop starts once what rang before it, the opening's tail and the
        body's own from repeats back, has died away, so it repeats exactly.
        """
        intro = int(round(self.body * self.spb * SR))
        cycle = n - intro
        ring = lambda dry, wet: fft_filter(dry + convolve(wet, ir, circular=False)[:len(dry)], tone, False)
        opening, body = ring(self.dry, self.wet), ring(self.body_dry, self.body_wet)
        quiet = 1e-4 * max(np.abs(opening).max(), np.abs(body).max())
        lead = int(0.02 * SR)
        for m in range(1, 6):
            start = intro + m * cycle - lead
            if max(np.abs(opening[start:]).max(), np.abs(body[(m + 1) * cycle - lead:]).max()) < quiet:
                break
        else:
            raise ValueError("the sound rings on past five loops")
        run = start + 2 * cycle
        out = np.zeros((run, 2))
        out[:min(run, len(opening))] += opening[:run]
        for at in range(intro, run, cycle):
            k = min(len(body), run - at)
            out[at:at + k] += body[:k]
        return out, (start, start + cycle)


def tone(f):
    """The set's EQ: rumble out, a little less low end."""
    return highpass(45, 2)(f) * (1 - 0.37 / (1 + (f / 160) ** 2))


def trim(x, floor_db=-66, fade=0.06):
    level = np.abs(x).max(axis=1)
    above = np.nonzero(level > level.max() * 10 ** (floor_db / 20))[0]
    end = min(len(x), above[-1] + int(fade * SR)) if len(above) else len(x)
    x = x[:end].copy()
    k = min(int(fade * SR), end)
    x[-k:] *= (0.5 + 0.5 * np.cos(np.pi * np.arange(k) / k))[:, None]
    return x


def motif(mix, inst, bar, tonic, octave_shift=0, beat_scale=1.0, **kw):
    t0 = midi(tonic) + 12 * octave_shift
    for i, (beat, step) in enumerate(MOTIF):
        last = i == len(MOTIF) - 1
        mix.play(inst, bar * 4 + beat * beat_scale, t0 + step, dur=(2 if last else 1) * beat_scale, **kw)


# ---- the set ----------------------------------------------------------------
#
# Each sound: (file name, category, title, feel, render function).

def ridgeline():
    m = Mix("ridgeline", bpm=100, beats=32, loop=True, room=(2.0, 0.3))
    prog = [("D", ""), ("B", "m7"), ("G", "maj7"), ("A", "sus4"), ("D", ""), ("B", "m7"), ("E", "m7"), ("A", "")]
    for bar, (root, q) in enumerate(prog):
        notes = chord(root + "3", q)
        m.play(pad, bar * 4, [n + 12 for n in notes], dur=4, vel=0.55, send=0.4, bright=0.35)
        m.play(bass, bar * 4, midi(root + "2"), dur=1.8, vel=0.55, send=0.05)
        m.play(bass, bar * 4 + 2.5, midi(root + "2"), dur=1.3, vel=0.45, send=0.05)
        for b in (1, 3):
            m.play(ep, bar * 4 + b, [n + 12 for n in notes[1:]], dur=0.8, vel=0.32, pan=0.15, send=0.3, spread=0.012)
        for h in range(8):
            m.play(shaker, bar * 4 + h * 0.5, 60, vel=0.25 if h % 2 else 0.12, pan=0.35, send=0.1)
    melody = {
        1: [(0, "F#5", 1), (1.5, "E5", 0.5), (2, "D5", 1), (3, "B4", 1)],
        3: [(0, "E5", 1.5), (1.5, "F#5", 0.5), (2, "E5", 1), (3, "C#5", 0.75)],
        5: [(0, "D6", 1), (1, "C#6", 0.5), (1.5, "B5", 0.5), (2, "A5", 1), (3, "F#5", 1)],
        6: [(0, "G5", 1), (1, "F#5", 0.5), (1.5, "E5", 0.5), (2, "B5", 1.5)],
        7: [(0, "A5", 2), (2, "E5", 1)],
    }
    for bar in (0, 4):
        motif(m, glass, bar, "D5", vel=0.75, pan=-0.1, send=0.35)
        motif(m, marimba, bar, "D4", vel=0.5, pan=0.2, send=0.2)
    motif(m, glass, 2, "B4", vel=0.7, pan=-0.1, send=0.35)
    for bar, line in melody.items():
        for beat, note, d in line:
            m.play(glass, bar * 4 + beat, note, dur=d, vel=0.68, pan=-0.1, send=0.35)
            m.play(marimba, bar * 4 + beat, midi(note) - 12, dur=d, vel=0.42, pan=0.2, send=0.2)
    return m.render()


def second_wind():
    m = Mix("second-wind", bpm=116, beats=32, loop=True, room=(1.9, 0.28))
    prog = [("A", "add9"), ("E", ""), ("F#", "m7"), ("D", "maj7"), ("A", "add9"), ("E", ""), ("D", "maj7"), ("E", "sus4")]
    pattern = [0, 2, 1, 3, 2, 1, 3, 2]
    for bar, (root, q) in enumerate(prog):
        notes = chord(root + "4", q)
        tones = sorted(set(notes + [notes[0] + 12, notes[2] + 12]))
        for h, p in enumerate(pattern):
            m.play(kalimba, bar * 4 + h * 0.5, tones[p % len(tones)] + 0, vel=0.62 if h % 2 == 0 else 0.48,
                   pan=0.45 * np.sin(h * 0.9), send=0.3)
        m.play(pad, bar * 4, [n for n in chord(root + "3", q)], dur=4, vel=0.45, send=0.45, bright=0.55)
        m.play(bass, bar * 4, midi(root + "2"), dur=3.5, vel=0.5, send=0.05)
        for s in range(16):
            m.play(shaker, bar * 4 + s * 0.25, 60, vel=0.16 if s % 4 == 2 else 0.07, pan=-0.4, send=0.1)
    tune = [(0, "E6", 3), (3, "C#6", 1), (4, "B5", 4), (8, "C#6", 2), (10, "E6", 2), (12, "F#6", 4),
            (16, "E6", 3), (19, "C#6", 1), (20, "B5", 3), (23, "A5", 1), (24, "F#5", 2), (26, "A5", 2), (28, "B5", 4)]
    for beat, note, d in tune:
        m.play(glass, beat, note, dur=d, vel=0.5, pan=0.1, send=0.5)
    return m.render()


def meridian():
    m = Mix("meridian", bpm=72, beats=32, loop=True, room=(2.8, 0.35))
    prog = [("E", "maj9"), ("C#", "m9"), ("A", "maj7"), ("B", "9sus"), ("E", "maj9"), ("G#", "m7"), ("A", "maj9"), ("B", "sus4")]
    for bar, (root, q) in enumerate(prog):
        low = 3 if root in ("E", "C#", "G#") else 2
        notes = chord(f"{root}{low}", q)
        m.play(fmbell, bar * 4, [n + 12 for n in notes], dur=4, vel=0.42, send=0.5, spread=0.045)
        m.play(glass, bar * 4 + 2, [notes[2] + 24, notes[-1] + 12], dur=2, vel=0.4, send=0.55, spread=0.06, pan=0.3)
        m.play(pad, bar * 4, notes[:3], dur=4, vel=0.5, send=0.5, bright=0.3)
        m.play(bass, bar * 4, notes[0] - 12 if notes[0] > 45 else notes[0], dur=3.8, vel=0.4, send=0.1)
    tune = [(0, "G#5", 2), (2, "B5", 2), (4, "C#6", 3), (7, "B5", 1), (8, "A5", 4), (12, "F#5", 2), (14, "A5", 2),
            (16, "B5", 2), (18, "G#5", 2), (20, "D#5", 4), (24, "E5", 3), (27, "F#5", 1), (28, "F#5", 4)]
    for beat, note, d in tune:
        m.play(bell, beat, note, dur=d, vel=0.55, pan=-0.15, send=0.45)
    return m.render()


def tempo():
    m = Mix("tempo", bpm=120, beats=32, loop=True, room=(1.4, 0.3))
    prog = [("G", ""), ("E", "m7"), ("C", "maj7"), ("D", ""), ("G", ""), ("E", "m7"), ("C", "maj7"), ("D", "sus4")]
    riff = [0, 1.5, 3, 4.5, 6, 7]  # eighths: 3+3+2 with a pickup
    for bar, (root, q) in enumerate(prog):
        notes = chord(root + "4", q)
        for i, e in enumerate(riff):
            m.play(marimba, bar * 4 + e * 0.5, [notes[i % 3], notes[(i + 1) % 3] + 12] if i % 2 else notes[i % 3],
                   vel=0.62, pan=-0.25, send=0.2)
        m.play(marimba, bar * 4, midi(root + "2") + 12, dur=1, vel=0.6, pan=0.1, send=0.1)
        m.play(marimba, bar * 4 + 2.5, midi(root + "2") + 12, dur=1, vel=0.5, pan=0.1, send=0.1)
        m.play(bass, bar * 4, midi(root + "2"), dur=1.4, vel=0.4)
        m.play(kick, bar * 4, 40, vel=0.45, send=0.02)
        m.play(kick, bar * 4 + 2.5, 40, vel=0.3, send=0.02)
        for h in (1, 3):
            m.play(tick, bar * 4 + h, "F#6", vel=0.35, pan=0.4, send=0.15)
        for s in range(8):
            m.play(shaker, bar * 4 + s * 0.5 + 0.25, 60, vel=0.1, pan=0.5, send=0.1)
    for bar in (0, 4):
        motif(m, bell, bar, "G5", vel=0.55, pan=0.2, send=0.3)
    answer = [(8, "A5", 1), (9, "B5", 0.5), (9.5, "G5", 1.5), (12, "F#5", 1), (13, "A5", 1), (14, "D6", 2),
              (24, "E6", 1), (25, "D6", 0.5), (25.5, "B5", 1.5), (28, "A5", 1.5), (29.5, "B5", 0.5), (30, "A5", 2)]
    for beat, note, d in answer:
        m.play(bell, beat, note, dur=d, vel=0.52, pan=0.2, send=0.3)
    return m.render()


def long_run():
    m = Mix("long-run", bpm=92, beats=32, loop=True, room=(1.7, 0.32))
    prog = [("C", "add9"), ("A", "m7"), ("F", "maj7"), ("G", ""), ("C", "add9"), ("E", "m7"), ("F", "maj7"), ("G", "sus4")]
    for bar, (root, q) in enumerate(prog):
        low = midi(root + "3")
        notes = chord(root + "3", q)
        top = sorted(n + 12 for n in notes[1:])
        for beat, string in ((0, low), (1, low + 7), (2, low), (3, low + 7)):
            m.play(pluck, bar * 4 + beat, string, dur=1.2, vel=0.6, pan=-0.2, send=0.2)
        for k, e in enumerate((0.5, 1.5, 2.5, 3.5, 3.0)):
            m.play(pluck, bar * 4 + e, top[k % len(top)], dur=1.0, vel=0.5, pan=0.25, send=0.25)
        m.play(pad, bar * 4, notes, dur=4, vel=0.3, send=0.4, bright=0.25)
    tune = [(0, "E5", 1.5), (1.5, "G5", 0.5), (2, "A5", 2), (4, "G5", 1), (5, "E5", 1), (6, "C5", 2),
            (8, "A4", 1.5), (9.5, "C5", 0.5), (10, "F5", 2), (12, "E5", 2), (14, "D5", 2),
            (16, "E5", 1.5), (17.5, "G5", 0.5), (18, "C6", 2), (20, "B5", 1), (21, "G5", 1), (22, "E5", 2),
            (24, "F5", 1.5), (25.5, "E5", 0.5), (26, "C5", 2), (28, "D5", 3)]
    for beat, note, d in tune:
        m.play(pluck, beat, note, dur=d, vel=0.75, pan=0.05, send=0.3)
        m.play(glass, beat, midi(note) + 12, dur=d, vel=0.16, pan=0.3, send=0.5)
    return m.render()


def lantern():
    m = Mix("lantern", bpm=86, beats=32, loop=True, room=(1.6, 0.35))
    prog = [("F", "maj9"), ("D", "m9"), ("A#", "maj7"), ("C", "9sus"), ("F", "maj9"), ("A", "m7"), ("A#", "maj9"), ("C", "9sus")]
    walk = {"F": ["F2", "A2", "C3", "E3"], "D": ["D2", "F2", "A2", "C3"], "A#": ["A#1", "D2", "F2", "A2"],
            "C": ["C2", "E2", "G2", "A#2"], "A": ["A1", "C2", "E2", "G2"]}
    for bar, (root, q) in enumerate(prog):
        notes = chord(root + "3", q)
        voicing = [n for n in notes[1:]]
        m.play(ep, bar * 4, voicing, dur=1.4, vel=0.5, send=0.3, spread=0.018)
        m.play(ep, bar * 4 + 2.5, voicing, dur=1.2, vel=0.4, send=0.3, spread=0.014)
        for b, note in enumerate(walk[root]):
            m.play(bass, bar * 4 + b, note, dur=0.9, vel=0.42 if b else 0.5, send=0.05)
        for s in (1, 3):
            m.play(shaker, bar * 4 + s, 60, vel=0.14, pan=0.4, send=0.15)
            m.play(shaker, bar * 4 + s + 0.66, 60, vel=0.07, pan=0.4, send=0.15)
    tune = [(0, "A5", 1.5), (1.5, "G5", 0.5), (2, "C6", 2), (4, "A5", 1), (5, "F5", 1), (6, "E5", 2),
            (8, "D5", 1.5), (9.5, "F5", 0.5), (10, "A5", 1), (11, "G5", 1), (12, "E5", 4),
            (16, "A5", 1), (17, "C6", 1), (18, "E6", 2), (20, "D6", 1.5), (21.5, "C6", 0.5), (22, "A5", 2),
            (24, "F5", 1), (25, "A5", 1), (26, "D6", 1), (27, "C6", 1), (28, "G5", 3)]
    for beat, note, d in tune:
        m.play(glass, beat, note, dur=d, vel=0.48, pan=-0.2, send=0.4)
        m.play(ep, beat, note, dur=d * 0.9, vel=0.3, pan=-0.2, send=0.3)
    return m.render()


def harbour():
    m = Mix("harbour", bpm=66, beats=32, loop=True, room=(3.0, 0.4))
    prog = [("A#", "add9"), ("G", "m7"), ("D#", "maj7"), ("F", "sus4"), ("A#", "add9"), ("D", "m7"), ("D#", "maj9"), ("F", "")]
    for bar, (root, q) in enumerate(prog):
        notes = chord(root + "3", q)
        m.play(pad, bar * 4, notes, dur=4.2, vel=0.6, send=0.5, bright=0.4, attack=1.4, rel=2.0)
        for b in range(4):
            m.play(marimba, bar * 4 + b, notes[b % 3], dur=1, vel=0.32, pan=0.3, send=0.35)
        m.play(bass, bar * 4, midi(root + "1") + 12, dur=3.8, vel=0.2, send=0.1)
    motif(m, fmbell, 0, "A#4", vel=0.6, pan=-0.15, send=0.5)
    motif(m, fmbell, 4, "A#4", vel=0.6, pan=-0.15, send=0.5)
    tune = [(8, "G5", 2), (10, "F5", 2), (12, "C5", 4), (24, "G5", 1.5), (25.5, "A#5", 0.5), (26, "A5", 2), (28, "F5", 3)]
    for beat, note, d in tune:
        m.play(fmbell, beat, note, dur=d, vel=0.55, pan=-0.15, send=0.5)
    return m.render()


def switchboard():
    m = Mix("switchboard", bpm=60, beats=18, loop=True, room=(0.9, 0.4))
    for cycle in range(6):
        t0 = cycle * 3.0
        for burst in (0.0, 0.6):
            for k in range(8):
                at = t0 + burst + k * 0.05
                m.play(phone_bell, at, "E6" if k % 2 == 0 else "A5", vel=0.55 - 0.03 * (k % 2), pan=-0.3 if k % 2 == 0 else 0.3, send=0.12)
    return m.render()


def crest():
    m = Mix("crest", bpm=200, beats=4, room=(1.4, 0.3))
    for i, (beat, step) in enumerate(MOTIF):
        note = midi("D5") + step
        last = i == len(MOTIF) - 1
        m.play(glass, beat * 0.5, note, dur=0.5, vel=0.85 if last else 0.7, pan=-0.15 + 0.08 * i, send=0.28, damp=not last)
        m.play(ep, beat * 0.5, note - 12, dur=0.6 if last else 0.4, vel=0.28, pan=0.1, send=0.2)
    m.play(pad, 0, chord("D4", "add9")[1:], dur=1.0, vel=0.12, send=0.2, attack=0.05, rel=0.25)
    return fit(m.render(), 1.45)


def pebble():
    m = Mix("pebble", bpm=60, beats=2, room=(0.9, 0.3))
    m.play(marimba, 0, "G5", vel=0.8, pan=-0.15, send=0.15)
    m.play(marimba, 0.1, "D6", vel=0.9, pan=0.15, send=0.15)
    return fit(m.render(), 1.0)


def glint():
    m = Mix("glint", bpm=60, beats=2, room=(1.6, 0.25))
    m.play(glass, 0, "B5", vel=0.45, pan=-0.2, send=0.3)
    m.play(glass, 0.07, "E6", vel=0.75, pan=0.1, send=0.35)
    m.play(glass, 0.07, "E7", vel=0.18, pan=0.25, send=0.35)
    return fit(m.render(), 1.45)


def ripple():
    m = Mix("ripple", bpm=60, beats=2, room=(1.2, 0.3))
    for i, note in enumerate(("C#5", "E5", "A5")):
        m.play(kalimba, i * 0.075, note, vel=0.7 + 0.1 * i, pan=-0.3 + 0.3 * i, send=0.25)
    return fit(m.render(), 1.2)


def nudge():
    m = Mix("nudge", bpm=60, beats=2, room=(1.2, 0.35))
    m.play(ep, 0, "A4", dur=0.25, vel=0.6, pan=-0.1, send=0.25)
    m.play(ep, 0.16, ["D5", "F#5"], dur=0.6, vel=0.7, pan=0.1, send=0.25, spread=0.01)
    return fit(m.render(), 1.3)


def waypoint():
    m = Mix("waypoint", bpm=60, beats=2, room=(1.6, 0.3))
    m.play(fmbell, 0, ["D5", "A5"], vel=0.75, send=0.3, spread=0.008)
    return fit(m.render(), 1.45)


def droplet_tone():
    m = Mix("droplet", bpm=60, beats=2, room=(1.4, 0.3))
    m.play(droplet, 0, "A5", vel=0.8, pan=-0.1, send=0.3)
    m.play(droplet, 0.14, "E6", vel=0.5, pan=0.2, send=0.35)
    m.play(glass, 0.14, "E6", vel=0.2, pan=0.2, send=0.3)
    return fit(m.render(), 1.0)


def signal():
    m = Mix("signal", bpm=60, beats=2, room=(1.3, 0.3))
    m.play(pluck, 0, ["D4", "F#4", "A4", "D5", "F#5"], dur=1.0, vel=0.8, send=0.25, spread=0.022)
    m.play(glass, 0.09, "A6", vel=0.18, pan=0.3, send=0.3)
    return fit(m.render(), 1.4)


def fit(x, seconds):
    """Ends a one-shot by `seconds` with a smooth fade."""
    n = int(seconds * SR)
    if len(x) <= n:
        return x
    x = x[:n].copy()
    k = int(0.25 * SR)
    x[-k:] *= (0.5 + 0.5 * np.cos(np.pi * np.arange(k) / k))[:, None]
    return x


def escalate(bars, floor=0.4, full_at=0.6, bpm=96):
    """Velocity over time: from `floor` to full by `full_at` of the loop."""
    length = bars * 4 * 60 / bpm
    return lambda at: floor + (1 - floor) * min(1.0, at / (length * full_at)) ** 1.3


def first_light():
    bars, bpm = 12, 96
    m = Mix("first-light", bpm=bpm, beats=bars * 4, loop=True, room=(2.2, 0.3), body=32)
    m.swell = escalate(bars, 0.35, 0.65, bpm)
    prog = [("D", "add9"), ("B", "m7"), ("G", "maj7"), ("A", "sus4")]
    for bar in range(bars):
        root, q = prog[bar % 4]
        notes = chord(root + "4", q)
        if bar % 2 == 0:
            motif(m, glass, bar, "D5", vel=0.75, pan=-0.1, send=0.35)
        else:
            for beat, step in ((0, 12), (1, 9), (2, 7), (3, 4)):
                m.play(glass, bar * 4 + beat, midi("D5") + step, vel=0.55, pan=-0.1, send=0.35)
        if bar >= 4:
            for h in range(8):
                m.play(marimba, bar * 4 + h * 0.5, notes[h % len(notes)], vel=0.5, pan=0.3, send=0.2)
            m.play(pad, bar * 4, chord(root + "3", q), dur=4, vel=0.5, send=0.4, bright=0.45)
        if bar >= 7:
            if bar % 2 == 0:
                motif(m, bell, bar, "D6", vel=0.5, pan=0.25, send=0.3)
            m.play(bass, bar * 4, midi(root + "2"), dur=1.8, vel=0.55)
            m.play(bass, bar * 4 + 2, midi(root + "2"), dur=1.8, vel=0.5)
            for s in range(8):
                m.play(shaker, bar * 4 + s * 0.5, 60, vel=0.25 if s % 2 else 0.12, pan=0.4, send=0.1)
            m.play(kick, bar * 4, 40, vel=0.4)
            m.play(kick, bar * 4 + 2, 40, vel=0.35)
    return m.render()


def carillon_peal():
    bars, bpm = 10, 120
    m = Mix("carillon", bpm=bpm, beats=bars * 4, loop=True, room=(3.2, 0.35), body=24)
    m.swell = escalate(bars, 0.4, 0.6, bpm)
    rounds = ["D5", "C#5", "B4", "A4", "G4", "F#4"]
    changes = [[0, 1, 2, 3, 4, 5], [1, 0, 3, 2, 5, 4], [1, 3, 0, 5, 2, 4], [3, 1, 5, 0, 4, 2],
               [3, 5, 1, 4, 0, 2], [5, 3, 4, 1, 2, 0], [5, 4, 3, 2, 1, 0], [4, 5, 2, 3, 0, 1],
               [4, 2, 5, 0, 3, 1], [2, 4, 0, 5, 1, 3], [2, 0, 4, 1, 5, 3], [0, 2, 1, 4, 3, 5],
               [0, 1, 2, 3, 4, 5]]
    beat = 0.0
    row = 0
    while beat < bars * 4 - 0.1:
        order = changes[row % len(changes)]
        for i, b in enumerate(order):
            if beat >= bars * 4 - 0.1:
                break
            m.play(carillon, beat, rounds[b], vel=0.7, pan=(b - 2.5) * 0.25, send=0.45)
            if row >= 6 and i % 3 == 0:
                m.play(carillon, beat, midi(rounds[b]) - 12, vel=0.4, pan=0, send=0.5)
            beat += 0.5
        beat += 0.5 if row % 2 else 0.0
        row += 1
    return m.render()


def daybreak():
    bars, bpm = 12, 104
    m = Mix("daybreak", bpm=bpm, beats=bars * 4, loop=True, room=(1.9, 0.3), body=32)
    m.swell = escalate(bars, 0.35, 0.6, bpm)
    prog = [("A", ""), ("C#", "m7"), ("D", "maj7"), ("E", "sus4")]
    for bar in range(bars):
        root, q = prog[bar % 4]
        notes = chord(root + "4", q)
        for h, p in enumerate((0, 1, 2, 1, 3 % len(notes), 2, 1, 2)):
            m.play(kalimba, bar * 4 + h * 0.5, notes[p], vel=0.6, pan=0.4 * np.sin(h), send=0.3)
        if bar >= 3:
            m.play(marimba, bar * 4, midi(root + "3"), vel=0.6, send=0.15)
            m.play(marimba, bar * 4 + 1.5, midi(root + "3") + 7, vel=0.5, send=0.15)
            m.play(marimba, bar * 4 + 3, midi(root + "3") + 12, vel=0.5, send=0.15)
        if bar >= 6:
            m.play(glass, bar * 4, notes[-1] + 12, dur=2, vel=0.5, pan=-0.3, send=0.4)
            m.play(glass, bar * 4 + 2, notes[1] + 12, dur=2, vel=0.45, pan=0.3, send=0.4)
            m.play(bass, bar * 4, midi(root + "2"), dur=3.5, vel=0.5)
            for s in range(8):
                m.play(shaker, bar * 4 + s * 0.5 + 0.25, 60, vel=0.15, pan=-0.4, send=0.1)
        if bar >= 8:
            m.play(kick, bar * 4, 40, vel=0.4)
            m.play(kick, bar * 4 + 2, 40, vel=0.35)
            m.play(tick, bar * 4 + 1, "F#6", vel=0.3, pan=0.3)
            m.play(tick, bar * 4 + 3, "F#6", vel=0.3, pan=0.3)
    return m.render()


def lighthouse():
    bars, bpm = 10, 84
    m = Mix("lighthouse", bpm=bpm, beats=bars * 4, loop=True, room=(2.6, 0.35), body=24)
    m.swell = escalate(bars, 0.4, 0.7, bpm)
    roots = ["C", "D", "E", "F", "G"]
    for bar in range(bars):
        root = roots[(bar // 2) % len(roots)]
        notes = chord(root + "4", "sus2" if bar % 2 else "")
        m.play(pad, bar * 4, chord(root + "3", "add9"), dur=4, vel=0.6, send=0.45, bright=0.3 + 0.05 * bar)
        for b in range(4):
            m.play(fmbell, bar * 4 + b, notes[b % 3] + (12 if b == 3 else 0), vel=0.55, pan=(-0.4, 0.4)[b % 2], send=0.4)
        if bar >= 4:
            m.play(bass, bar * 4, midi(root + "2"), dur=3.8, vel=0.5)
            for h in range(8):
                m.play(glass, bar * 4 + h * 0.5, notes[(h * 2) % 3] + 12, vel=0.3, pan=0.2, send=0.35)
    return m.render()


def pacer():
    bars, bpm = 12, 126
    m = Mix("pacer", bpm=bpm, beats=bars * 4, loop=True, room=(1.3, 0.3), body=32)
    m.swell = escalate(bars, 0.4, 0.55, bpm)
    prog = [("E", "m7"), ("C", "maj7"), ("G", ""), ("D", "")]
    for bar in range(bars):
        root, q = prog[bar % 4]
        notes = chord(root + "4", q)
        for s in range(16):
            m.play(pluck, bar * 4 + s * 0.25, notes[(s * 3) % len(notes)], dur=0.35,
                   vel=0.55 if s % 4 == 0 else 0.4, pan=(-0.3, 0.3)[s % 2], send=0.15)
        if bar >= 3:
            m.play(marimba, bar * 4, midi(root + "4"), vel=0.6, send=0.1)
            m.play(marimba, bar * 4 + 2, midi(root + "4"), vel=0.55, send=0.1)
            m.play(kick, bar * 4, 40, vel=0.3)
            m.play(kick, bar * 4 + 2, 40, vel=0.25)
        if bar >= 6:
            m.play(bell, bar * 4, notes[-1] + 12, dur=2, vel=0.55, pan=-0.2, send=0.3)
            m.play(bell, bar * 4 + 2.5, notes[1] + 12, dur=1.5, vel=0.5, pan=0.2, send=0.3)
            m.play(bass, bar * 4, midi(root + "2"), dur=1.8, vel=0.3)
            m.play(bass, bar * 4 + 2, midi(root + "2"), dur=1.8, vel=0.28)
            for s in range(8):
                m.play(tick, bar * 4 + s * 0.5 + 0.25, "D7", vel=0.2, pan=0.4)
    return m.render()


def reveille():
    bars, bpm = 8, 132
    m = Mix("reveille", bpm=bpm, beats=bars * 4, loop=True, room=(1.0, 0.35), body=16)
    m.swell = escalate(bars, 0.55, 0.3, bpm)
    call = [(0, "D5"), (0.5, "D5"), (0.75, "D5"), (1, "F#5"), (1.5, "A5"), (2, "D6"), (2.5, "A5"), (3, "F#5"), (3.5, "A5")]
    for bar in range(bars):
        shift = 0 if bar % 4 < 2 else 2
        for beat, note in call:
            n = midi(note) + shift
            m.play(lead, bar * 4 + beat, n, dur=0.22, vel=0.8, pan=-0.15, send=0.12)
            m.play(fmbell, bar * 4 + beat, n + 12, vel=0.45, pan=0.2, send=0.12)
        m.play(kick, bar * 4, 40, vel=0.7)
        m.play(kick, bar * 4 + 2, 40, vel=0.6)
        for s in range(8):
            m.play(tick, bar * 4 + s * 0.5, "D7", vel=0.5 if s % 2 else 0.3, pan=0.3)
        m.play(bass, bar * 4, midi("D2") + shift, dur=1.8, vel=0.6)
        m.play(bass, bar * 4 + 2, midi("D2") + shift, dur=1.8, vel=0.6)
    return m.render()


def hourglass():
    m = Mix("hourglass", bpm=60, beats=3, loop=True, room=(1.5, 0.3))
    for i, note in enumerate(("E6", "C#6", "A5")):
        m.play(glass, i * 0.22, note, vel=0.75, pan=0.3 - 0.3 * i, send=0.3)
    m.play(marimba, 0.66, "A4", vel=0.4, send=0.2)
    return m.render()


def finish_line():
    m = Mix("finish-line", bpm=60, beats=2.5, loop=True, room=(1.3, 0.3))
    for i, note in enumerate(("D5", "F#5", "A5", "D6")):
        m.play(marimba, i * 0.08, note, vel=0.65 + 0.08 * i, pan=-0.3 + 0.2 * i, send=0.2)
    m.play(bell, 0.32, ["A5", "D6"], vel=0.6, send=0.3, spread=0.01)
    return m.render()


SOUNDS = [
    ("ridgeline", "ringtones", "Ridgeline", "The signature: the M's two climbs and its valley, on glass and marimba over a warm pad. Calm, sure, unmistakably Marathon.", ridgeline),
    ("second-wind", "ringtones", "Second Wind", "Kalimba arpeggios that lift and keep moving; bright air, a run that feels easy.", second_wind),
    ("meridian", "ringtones", "Meridian", "Slow rolled bell chords and glass in a wide room; elegant, unhurried, high noon.", meridian),
    ("tempo", "ringtones", "Tempo", "Syncopated marimba with a light kick and ticks; upbeat and precise, never busy.", tempo),
    ("long-run", "ringtones", "Long Run", "Fingerpicked plucked strings with a sung line; warm and human, the long road.", long_run),
    ("lantern", "ringtones", "Lantern", "Electric piano chords and a walking bass; an evening lounge, soft light.", lantern),
    ("harbour", "ringtones", "Harbour", "Swelling pads and a low FM bell carrying the motif; the calmest call in the set.", harbour),
    ("switchboard", "ringtones", "Switchboard", "A classic double ring on two small bells, re-tuned and softened; the phone everyone knows.", switchboard),
    ("crest", "notifications", "Crest", "The signature, compressed into a second: rise, rise, valley, resolve, on glass.", crest),
    ("pebble", "notifications", "Pebble", "Two marimba taps a fifth apart; wooden, close, polite.", pebble),
    ("glint", "notifications", "Glint", "A grace note and a high glass strike; light catching an edge.", glint),
    ("ripple", "notifications", "Ripple", "Three quick kalimba notes rising; friendly and short.", ripple),
    ("nudge", "notifications", "Nudge", "A low electric-piano pickup into a third; warm, for quiet rooms.", nudge),
    ("waypoint", "notifications", "Waypoint", "One FM bell strike on an open fifth; a marker on the route.", waypoint),
    ("droplet", "notifications", "Droplet", "Two water drops, the second higher; clean and organic.", droplet_tone),
    ("signal", "notifications", "Signal", "A fast strummed major chord on plucked strings with a glint on top.", signal),
    ("first-light", "alarms", "First Light", "The signature on glass alone, then marimba and pad, then bells, bass and pulse: wakes you in stages.", first_light),
    ("carillon", "alarms", "Carillon", "Tower bells ringing the changes, growing fuller each round; a town waking up.", carillon_peal),
    ("daybreak", "alarms", "Daybreak", "Kalimba groove that gathers marimba, glass, then a beat; bright and kind.", daybreak),
    ("lighthouse", "alarms", "Lighthouse", "Slow FM bell pulses climbing step by step over a widening pad; steady and insistent.", lighthouse),
    ("pacer", "alarms", "Pacer", "Sixteenth-note plucks that pick up a beat and bells; a morning run.", pacer),
    ("reveille", "alarms", "Reveille", "For heavy sleepers: a bright bugle call with kick and ticks, loud from the second bar.", reveille),
    ("hourglass", "timers", "Hourglass", "Three falling glass chimes and a soft marimba, repeating; time is up, gently.", hourglass),
    ("finish-line", "timers", "Finish Line", "A marimba run up into a bell; done, with a little lift.", finish_line),
]

LOOPS = {"ringtones", "alarms", "timers"}


def encode(x, path, title, album, loop=None):
    path.parent.mkdir(parents=True, exist_ok=True)
    # After the first pass a player repeats LOOPSTART..LOOPEND, in samples. The
    # file runs on past LOOPEND, so the codec's end of stream is not at the seam.
    tags = [] if loop is None else ["-metadata", f"LOOPSTART={loop[0]}", "-metadata", f"LOOPEND={loop[1]}"]
    subprocess.run(
        ["ffmpeg", "-v", "error", "-y", "-f", "f32le", "-ar", str(SR), "-ac", "2", "-i", "-",
         "-map_metadata", "-1", "-c:a", "libvorbis", "-q:a", "5",
         "-metadata", f"title={title}", "-metadata", "artist=Marathon", "-metadata", f"album={album}",
         "-metadata", "copyright=Marathon OS, Apache-2.0", *tags,
         "-fflags", "+bitexact", "-flags:a", "+bitexact", str(path)],
        input=x.astype("<f4").tobytes(), check=True,
    )


def edges(n, fade_in=0.0015, fade_out=0.02):
    return ramp(n, fade_in) * release(n, n / SR - fade_out, fade_out)


def build(entry, out):
    name, category, title, _, render = entry
    x = render()
    x, body = x if isinstance(x, tuple) else (x, None)
    target = LOUD if name == "reveille" else TARGET[category]
    ceiling = -1.6
    path = out / category / f"{name}.ogg"
    # Silence ahead of the attack keeps the codec's pre-echo off the first sample.
    lead = int(0.012 * SR)
    while True:
        loop = None
        if body:
            start, end = body
            y = master(x, target, ceiling, measure=end)[:end + int(0.25 * SR)]
            y = np.concatenate([np.zeros((lead, 2)), y * ramp(len(y), 0.0015)[:, None]])
            loop = (lead + start, lead + end)
        else:
            y = master(x, target, ceiling, loop=category in LOOPS)
            if category not in LOOPS:
                y = np.concatenate([np.zeros((lead, 2)), y * edges(len(y))[:, None]])
        encode(y, path, title, category.capitalize(), loop)
        peak = true_peak(decode(path))
        if peak <= -1.0 or ceiling < -4:
            break
        ceiling -= 0.3
    print(f"  {category}/{name}.ogg  {len(y) / SR:5.2f} s  {peak:+.2f} dBTP")


def main():
    ap = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    ap.add_argument("--out", type=Path, default=OUT)
    ap.add_argument("--only", nargs="*")
    args = ap.parse_args()
    for entry in SOUNDS:
        if not args.only or entry[0] in args.only:
            build(entry, args.out)


if __name__ == "__main__":
    main()
