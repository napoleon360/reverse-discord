import hashlib
import numpy as np
from scipy import ndimage, signal

RATE = 48000

D3, A3 = 146.83, 220.0
D4, E4, FS4, G4, A4, B4 = 293.66, 329.63, 369.99, 392.0, 440.0, 493.88
D5, E5, FS5, G5, A5, B5 = 587.33, 659.26, 739.99, 783.99, 880.0, 987.77
D6, E6, FS6, A6, B6 = 1174.66, 1318.51, 1479.98, 1760.0, 1975.53
D7 = 2349.32


def rng_for(name):
    seed = int.from_bytes(hashlib.sha256(name.encode()).digest()[:8], "little")
    return np.random.default_rng(seed)


def seconds(duration):
    return np.arange(int(round(duration * RATE))) / RATE


class Track:
    def __init__(self):
        self.data = np.zeros(0)

    def add(self, at, sound, gain=1.0):
        start = int(round(at * RATE))
        end = start + len(sound)
        if end > len(self.data):
            self.data = np.concatenate([self.data, np.zeros(end - len(self.data))])
        self.data[start:end] += gain * sound
        return self

    def render(self):
        return self.data.copy()


def sos(kind, cutoff, order=2):
    return signal.butter(order, np.asarray(cutoff) / (RATE / 2), btype=kind, output="sos")


def lowpass(x, cutoff, order=2):
    return signal.sosfilt(sos("lowpass", min(cutoff, RATE * 0.45), order), x)


def highpass(x, cutoff, order=2):
    return signal.sosfilt(sos("highpass", cutoff, order), x)


def bandpass(x, low, high, order=2):
    return signal.sosfilt(sos("bandpass", [low, min(high, RATE * 0.45)], order), x)


def resonate(x, frequency, decay):
    q = max(np.pi * frequency * decay, 0.6)
    b, a = signal.iirpeak(min(frequency, RATE * 0.45), q, fs=RATE)
    return signal.lfilter(b, a, x)


def smooth_attack(x, attack):
    n = max(int(attack * RATE), 1)
    if n >= len(x):
        n = len(x)
    ramp = 0.5 - 0.5 * np.cos(np.pi * np.arange(n) / n)
    y = x.copy()
    y[:n] *= ramp
    return y


def fade_out(x, duration):
    n = min(max(int(duration * RATE), 1), len(x))
    y = x.copy()
    y[-n:] *= 0.5 + 0.5 * np.cos(np.pi * np.arange(n) / n)
    return y


def noise(duration, rng):
    return rng.standard_normal(int(round(duration * RATE)))


def burst(duration, rng, cutoff=None):
    x = noise(duration, rng) * np.exp(-seconds(duration) / max(duration / 4, 1e-4))
    return x if cutoff is None else lowpass(x, cutoff)


def modal(frequency, partials, duration, attack=0.0015, rng=None):
    t = seconds(duration)
    out = np.zeros_like(t)
    phases = rng.uniform(0, 2 * np.pi, len(partials)) if rng is not None else np.zeros(len(partials))
    for (ratio, amplitude, decay), phase in zip(partials, phases):
        f = frequency * ratio
        if f >= RATE * 0.45:
            continue
        out += amplitude * np.sin(2 * np.pi * f * t + phase) * np.exp(-t / decay)
    return fade_out(smooth_attack(out, attack), min(0.06, duration / 4))


def marimba(frequency, duration=1.2, rng=None, mute=1.0):
    body = float(np.clip(0.75 * (440.0 / frequency) ** 0.55, 0.18, 1.4)) * mute
    tone = modal(
        frequency,
        [(1.0, 1.0, body), (3.98, 0.22, body * 0.16), (9.9, 0.05, body * 0.05), (0.5, 0.04, body * 0.6)],
        duration,
        attack=0.0012,
        rng=rng,
    )
    mallet = resonate(burst(0.004, rng or rng_for("mallet"), 3000), frequency * 2.0, 0.01) * 0.25
    return tone + np.pad(mallet, (0, max(0, len(tone) - len(mallet))))[: len(tone)]


def celesta(frequency, duration=1.6, rng=None):
    return modal(
        frequency,
        [(1.0, 1.0, 1.1), (2.0, 0.32, 0.45), (3.0, 0.08, 0.22), (4.16, 0.04, 0.12)],
        duration,
        attack=0.001,
        rng=rng,
    )


def glass(frequency, duration=1.4, rng=None):
    return modal(
        frequency,
        [(1.0, 1.0, 0.9), (2.32, 0.22, 0.4), (4.25, 0.09, 0.2), (6.63, 0.04, 0.1)],
        duration,
        attack=0.0008,
        rng=rng,
    )


def pluck(frequency, duration=0.9, damping=0.994, brightness=0.6, rng=None):
    rng = rng or rng_for(f"pluck{frequency}")
    n = int(round(duration * RATE))
    period = RATE / frequency
    whole = int(np.floor(period - 0.5))
    fraction = period - 0.5 - whole
    taps = np.convolve([0.5, 0.5], [1.0 - fraction, fraction])
    a = np.zeros(whole + len(taps))
    a[0] = 1.0
    a[whole:whole + len(taps)] -= damping * taps
    excite = rng.uniform(-1, 1, max(whole, 2))
    excite = lowpass(excite, 1500 + 9000 * brightness)
    x = np.zeros(n)
    x[: len(excite)] = excite
    y = signal.lfilter([1.0], a, x)
    return fade_out(smooth_attack(y / (np.max(np.abs(y)) + 1e-9), 0.001), min(0.06, duration / 4))


def woodblock(frequency, rng, decay=0.045, brightness=1.0):
    hit = burst(0.0015, rng, 6000 * brightness)
    body = resonate(np.pad(hit, (0, int(0.25 * RATE))), frequency, decay)
    second = resonate(np.pad(hit, (0, int(0.25 * RATE))), frequency * 2.57, decay * 0.45) * 0.4
    return smooth_attack(body + second, 0.0006)


def tick(rng, frequency=4200.0, decay=0.006):
    hit = highpass(burst(0.0008, rng), 1800)
    return smooth_attack(resonate(np.pad(hit, (0, int(0.06 * RATE))), frequency, decay) + 0.3 * np.pad(hit, (0, int(0.06 * RATE))), 0.0003)


def thud(rng, frequency=110.0, duration=0.18):
    t = seconds(duration)
    body = np.sin(2 * np.pi * frequency * t * (1 - 0.15 * t / duration)) * np.exp(-t / 0.05)
    felt = lowpass(burst(0.02, rng), 500)
    return smooth_attack(body + np.pad(felt, (0, len(t) - len(felt)))[: len(t)] * 0.6, 0.002)


def swept_noise(duration, start, end, rng, width=0.9, envelope=None):
    n = int(round(duration * RATE))
    raw = noise(duration, rng)
    hop = int(0.008 * RATE)
    frame = hop * 2
    window = np.hanning(frame)
    out = np.zeros(n + frame)
    for index, position in enumerate(range(0, n, hop)):
        progress = position / max(n - 1, 1)
        center = start * (end / start) ** progress
        low, high = center * (1 - width / 2), center * (1 + width / 2)
        chunk = raw[position:position + frame]
        if len(chunk) < frame:
            chunk = np.pad(chunk, (0, frame - len(chunk)))
        filtered = bandpass(chunk, max(low, 40), min(high, RATE * 0.45))
        out[position:position + frame] += filtered * window
    out = out[:n]
    if envelope is not None:
        out *= envelope(seconds(duration))
    return out


def room(x, decay=0.45, wet=0.14, rng=None, damping=5000.0):
    rng = rng or rng_for("room")
    length = int(decay * RATE)
    t = np.arange(length) / RATE
    tail = rng.standard_normal(length) * np.exp(-6.9 * t / decay)
    tail = lowpass(tail, damping)
    tail[: int(0.008 * RATE)] = 0
    tail /= np.sqrt(np.sum(tail ** 2)) + 1e-12
    wet_signal = signal.fftconvolve(x, tail)[: len(x) + length]
    wet_signal = np.pad(wet_signal, (0, len(x) + length - len(wet_signal)))
    dry = np.pad(x, (0, length))
    return dry + wet * wet_signal


def kweighting(x):
    pre_b = [1.53512485958697, -2.69169618940638, 1.19839281085285]
    pre_a = [1.0, -1.69065929318241, 0.73248077421585]
    rlb_b = [1.0, -2.0, 1.0]
    rlb_a = [1.0, -1.99004745483398, 0.99007225036621]
    return signal.lfilter(rlb_b, rlb_a, signal.lfilter(pre_b, pre_a, x))


def loudness(x):
    weighted = kweighting(x)
    window = int(0.4 * RATE)
    if len(weighted) <= window:
        return 10 * np.log10(np.mean(weighted ** 2) + 1e-12) - 0.691
    power = np.convolve(weighted ** 2, np.ones(window) / window, mode="valid")
    return 10 * np.log10(np.max(power) + 1e-12) - 0.691


def true_peak(x):
    return float(np.max(np.abs(signal.resample_poly(x, 4, 1)))) if len(x) else 0.0


def trim(x, threshold_db=-50.0, preroll=0.002, tail=0.012):
    peak = np.max(np.abs(x)) if len(x) else 0.0
    if peak <= 0:
        return x
    above = np.where(np.abs(x) > peak * 10 ** (threshold_db / 20))[0]
    start = max(above[0] - int(preroll * RATE), 0)
    end = min(above[-1] + int(tail * RATE), len(x))
    y = x[start:end]
    y = smooth_attack(y, 0.001) if start > 0 else y
    return fade_out(y, min(tail, len(y) / RATE / 3))


def oversampled_peaks(x):
    up = np.abs(signal.resample_poly(x, 4, 1))[: len(x) * 4]
    up = np.pad(up, (0, len(x) * 4 - len(up)))
    return np.maximum(np.max(up.reshape(-1, 4), axis=1), np.abs(x))


def limit(x, ceiling, lookahead=0.002, release=0.06):
    required = np.minimum(1.0, ceiling / (oversampled_peaks(x) + 1e-12))
    span = max(int(lookahead * RATE), 1)
    held = ndimage.minimum_filter1d(required, size=2 * span + 1, mode="nearest")
    coefficient = 1.0 - np.exp(-1.0 / (release * RATE))
    smooth = np.empty_like(held)
    level = 1.0
    for index, wanted in enumerate(held):
        level = wanted if wanted < level else level + (wanted - level) * coefficient
        smooth[index] = level
    kernel = np.hanning(span + 2)[1:-1]
    kernel /= kernel.sum()
    gain = np.minimum(np.convolve(smooth, kernel, mode="same"), held)
    return x * gain


def master(x, target_lufs, ceiling_db=-1.5):
    x = highpass(np.asarray(x, dtype=np.float64), 30)
    x = trim(x)
    ceiling = 10 ** (ceiling_db / 20)
    for _ in range(4):
        x = x * 10 ** ((target_lufs - loudness(x)) / 20)
        x = limit(x, ceiling * 0.97)
    peak = true_peak(x)
    if peak > ceiling:
        x = x * (ceiling / peak)
    return x


def resample(x, ratio):
    if abs(ratio - 1.0) < 1e-6:
        return x
    up, down = int(round(1000 / ratio)), 1000
    return signal.resample_poly(x, up, down)
