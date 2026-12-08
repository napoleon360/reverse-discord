import numpy as np
from scipy import ndimage, signal

RATE = 48000
FADE_IN_S = 0.005
FADE_OUT_S = 0.012
PREROLL_S = 0.006
LOUDNESS_TOLERANCE = 1.0


def sos(kind, cutoff, order=2):
    return signal.butter(order, np.asarray(cutoff) / (RATE / 2), btype=kind, output="sos")


def lowpass(x, cutoff, order=2):
    return signal.sosfilt(sos("lowpass", min(cutoff, RATE * 0.45), order), x)


def highpass(x, cutoff, order=2):
    return signal.sosfilt(sos("highpass", cutoff, order), x)


def fade_in(x, duration=FADE_IN_S):
    n = min(max(int(duration * RATE), 1), len(x))
    y = x.copy()
    y[:n] *= 0.5 - 0.5 * np.cos(np.pi * np.arange(n) / n)
    return y


def fade_out(x, duration=FADE_OUT_S):
    n = min(max(int(duration * RATE), 1), len(x))
    y = x.copy()
    y[-n:] *= 0.5 + 0.5 * np.cos(np.pi * np.arange(n) / n)
    return y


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


def trim(x, threshold_db):
    peak = np.max(np.abs(x)) if len(x) else 0.0
    if peak <= 0:
        return x
    above = np.where(np.abs(x) > peak * 10 ** (threshold_db / 20))[0]
    preroll = int(PREROLL_S * RATE)
    start = above[0] - preroll
    end = min(above[-1] + int(0.01 * RATE), len(x))
    if start >= 0:
        return x[start:end]
    return np.concatenate([np.zeros(-start), x[:end]])


def faded(x):
    return fade_out(fade_in(x))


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


def soft_clip(x, ceiling):
    return ceiling * np.tanh(x / ceiling)


def master(x, target_lufs, ceiling_db=-1.5):
    ceiling = 10 ** (ceiling_db / 20)
    for _ in range(12):
        x = x * 10 ** ((target_lufs - loudness(x)) / 20)
        x = limit(soft_clip(x, ceiling * 0.98), ceiling * 0.97)
        if abs(loudness(x) - target_lufs) <= LOUDNESS_TOLERANCE / 4:
            break
    peak = true_peak(x)
    if peak > ceiling:
        x = x * (ceiling / peak)
    return x


def resample(x, ratio):
    if abs(ratio - 1.0) < 1e-6:
        return x
    up, down = int(round(1000 / ratio)), 1000
    return signal.resample_poly(x, up, down)
