import numpy as np
from scipy import ndimage, signal

RATE = 48000
FADE_IN_S = 0.005
FADE_OUT_S = 0.012
CUSTOM_FADE_S = 0.005
PREROLL_S = 0.006
LOUDNESS_TOLERANCE = 1.0

DEAD_FLOOR_DB = -70.0
CUSTOM_TAIL_S = 0.004
CUSTOM_PEAK_DB = -1.0
SYNTH_PEAK_DB = -1.5

SYNTH_LOWPASS_HZ = 2000.0
SYNTH_LOWPASS_ORDER = 4
SYNTH_LOWPASS_RANGE = (1600.0, 2400.0)
ERROR_LOWPASS_HZ = 1400.0
FUNDAMENTAL_MAX_HZ = 1400.0
EDGE_PAD_S = 0.003
EDGE_CHECK_S = 0.002
EDGE_FLOOR_DB = -45.0
CENTROID_MAX_HZ = 1350.0
HIGH_BAND_HZ = 3000.0
HIGH_SHARE_MAX = 0.05
JINGLE_MAX_S = 1.0

SECOND_HARMONIC_DB = -16.0
THIRD_HARMONIC_DB = -26.0
HARMONIC_DECAY_RATIO = 2.5
RESONANCE_DB = -14.0
RESONANCE_ATTACK_S = 0.012
RESONANCE_DECAY_RATIO = 1.6

BUBBLE_ATTACK_S = (0.005, 0.008)
BUBBLE_LENGTH_S = (0.05, 0.095)
BUBBLE_RISE = ((240.0, 290.0), (390.0, 440.0))
BUBBLE_FALL = ((300.0, 340.0), (180.0, 210.0))
BUBBLE_GLIDE_SHARE = 0.6
PAIR_GAP_S = (0.055, 0.075)
PAIR_LENGTH_S = (0.17, 0.24)
ERROR_LENGTH_S = (0.18, 0.23)
ERROR_DAMP_S = 0.02
TICK_LENGTH_S = (0.03, 0.04)
TICK_CENTER_HZ = 550.0
TICK_BAND = (400.0, 760.0)

PIECE_LOWPASS_HZ = 2400.0
PIECE_CLICK_S = (0.002, 0.005)
PIECE_CLICK_BAND = (800.0, 2100.0)
PIECE_BODY_HZ = (190.0, 240.0)
PIECE_CAVITY_HZ = (460.0, 620.0)
PIECE_KNOCK_HZ = (1050.0, 1350.0)
PIECE_LENGTH_S = (0.03, 0.065)
PIECE_SAG = 0.04
PIECE_SAG_S = 0.006
CAPTURE_GAP_S = (0.015, 0.03)
CASTLE_GAP_S = (0.1, 0.13)
MARIMBA_OVERTONE_DB = -22.0

NOTE_INDEX = {"C": -9, "D": -7, "E": -5, "F": -4, "G": -2, "A": 0, "B": 2}


def note(name):
    letter, rest = name[0], name[1:]
    shift = 0
    while rest and rest[0] in "#b":
        shift += 1 if rest[0] == "#" else -1
        rest = rest[1:]
    semitones = NOTE_INDEX[letter] + shift + (int(rest) - 4) * 12
    return 440.0 * 2 ** (semitones / 12)


def sos(kind, cutoff, order=2):
    return signal.butter(order, np.asarray(cutoff) / (RATE / 2), btype=kind, output="sos")


def lowpass(x, cutoff, order=2):
    return signal.sosfilt(sos("lowpass", min(cutoff, RATE * 0.45), order), x, axis=0)


def highpass(x, cutoff, order=2):
    return signal.sosfilt(sos("highpass", cutoff, order), x, axis=0)


def bandpass(x, low, high, order=2):
    return signal.sosfilt(sos("bandpass", [low, high], order), x, axis=0)


def ramp(x, duration, head):
    n = min(max(int(duration * RATE), 1), len(x))
    y = x.copy()
    ramp = 0.5 - 0.5 * np.cos(np.pi * np.arange(n) / n)
    if y.ndim == 2:
        ramp = ramp[:, None]
    if head:
        y[:n] *= ramp
    else:
        y[-n:] *= ramp[::-1]
    return y


def fade_in(x, duration=FADE_IN_S):
    return ramp(x, duration, True)


def fade_out(x, duration=FADE_OUT_S):
    return ramp(x, duration, False)


def kweighting(x):
    pre_b = [1.53512485958697, -2.69169618940638, 1.19839281085285]
    pre_a = [1.0, -1.69065929318241, 0.73248077421585]
    rlb_b = [1.0, -2.0, 1.0]
    rlb_a = [1.0, -1.99004745483398, 0.99007225036621]
    return signal.lfilter(rlb_b, rlb_a, signal.lfilter(pre_b, pre_a, x, axis=0), axis=0)


def loudness(x):
    weighted = kweighting(x)
    power = weighted ** 2 if weighted.ndim == 1 else np.sum(weighted ** 2, axis=1)
    window = int(0.4 * RATE)
    if len(power) <= window:
        return 10 * np.log10(np.mean(power) + 1e-12) - 0.691
    momentary = np.convolve(power, np.ones(window) / window, mode="valid")
    return 10 * np.log10(np.max(momentary) + 1e-12) - 0.691


def channels(x):
    return [x] if x.ndim == 1 else [x[:, index] for index in range(x.shape[1])]


def true_peak(x):
    if not len(x):
        return 0.0
    return max(float(np.max(np.abs(signal.resample_poly(channel, 4, 1)))) for channel in channels(x))


def decibels(value):
    return 20 * np.log10(value + 1e-12)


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


def static_gain(x, target_lufs, ceiling_db):
    wanted = 10 ** ((target_lufs - loudness(x)) / 20)
    allowed = 10 ** ((ceiling_db - 0.05) / 20) / (true_peak(x) + 1e-12)
    return min(wanted, allowed)


def resample(x, ratio):
    if abs(ratio - 1.0) < 1e-6:
        return x
    up, down = int(round(1000 / ratio)), 1000
    return signal.resample_poly(x, up, down)


def dead_ends(x, floor_db=DEAD_FLOOR_DB):
    level = np.max(np.abs(x), axis=1) if x.ndim == 2 else np.abs(x)
    alive = np.where(level > 10 ** (floor_db / 20))[0]
    if not len(alive):
        raise ValueError("signal entièrement sous le plancher")
    end = min(alive[-1] + 1 + int(CUSTOM_TAIL_S * RATE), len(x))
    return alive[0], end


def gentle_trim(x, floor_db=DEAD_FLOOR_DB):
    start, end = dead_ends(x, floor_db)
    dropped = np.concatenate([np.abs(x[:start]).ravel(), np.abs(x[end:]).ravel()])
    if len(dropped) and decibels(float(np.max(dropped))) > floor_db:
        raise ValueError("la coupe retirerait du signal au-dessus du plancher")
    return x[start:end]


def spectrum(x):
    mono = x if x.ndim == 1 else np.mean(x, axis=1)
    magnitude = np.abs(np.fft.rfft(mono))
    return np.fft.rfftfreq(len(mono), 1 / RATE), magnitude


def centroid(x):
    frequencies, magnitude = spectrum(x)
    return float(np.sum(frequencies * magnitude) / (np.sum(magnitude) + 1e-20))


def high_share(x, above=HIGH_BAND_HZ):
    frequencies, magnitude = spectrum(x)
    power = magnitude ** 2
    return float(np.sum(power[frequencies > above]) / (np.sum(power) + 1e-20))


def edge_levels(x, seconds=EDGE_CHECK_S):
    n = max(int(seconds * RATE), 1)
    return decibels(float(np.max(np.abs(x[:n])))), decibels(float(np.max(np.abs(x[-n:]))))


def within(value, bounds, label):
    low, high = bounds
    if not low - 1e-9 <= value <= high + 1e-9:
        raise ValueError(f"{label} = {value} hors de [{low}, {high}]")


def pitch(freq):
    hz = note(freq) if isinstance(freq, str) else float(freq)
    if hz > FUNDAMENTAL_MAX_HZ:
        raise ValueError(f"fondamentale {hz:.0f} Hz au-dessus de {FUNDAMENTAL_MAX_HZ:.0f} Hz")
    return hz


def timeline(length):
    return np.arange(int(round(length * RATE))) / RATE


def envelope(t, attack, decay):
    rise = np.where(t < attack, 0.5 - 0.5 * np.cos(np.pi * np.clip(t / attack, 0.0, 1.0)), 1.0)
    return rise * np.exp(-np.maximum(t - attack, 0.0) / decay)


def released(x, release):
    n = min(max(int(release * RATE), 1), len(x))
    y = x.copy()
    y[-n:] *= 0.5 + 0.5 * np.cos(np.pi * np.arange(n) / n)
    return y


def mallet_note(freq, length, decay, attack=0.004, gain=1.0):
    hz = pitch(freq)
    t = timeline(length)
    harmonic_decay = decay / HARMONIC_DECAY_RATIO
    body = np.sin(2 * np.pi * hz * t) * envelope(t, attack, decay)
    body += 10 ** (SECOND_HARMONIC_DB / 20) * np.sin(2 * np.pi * 2 * hz * t) * envelope(t, attack, harmonic_decay)
    body += 10 ** (THIRD_HARMONIC_DB / 20) * np.sin(2 * np.pi * 3 * hz * t) * envelope(t, attack, harmonic_decay)
    bloom = envelope(t, RESONANCE_ATTACK_S, decay * RESONANCE_DECAY_RATIO)
    body += 10 ** (RESONANCE_DB / 20) * np.sin(2 * np.pi * hz * t + np.pi / 6) * bloom
    return gain * released(body, min(0.03, length / 3))


def place(parts, length):
    mix = np.zeros(int(round(length * RATE)))
    for at, sound in parts:
        start = int(round(at * RATE))
        end = min(start + len(sound), len(mix))
        mix[start:end] += sound[: end - start]
    return mix


def finish(x, cutoffs=(SYNTH_LOWPASS_HZ,), hold=0.0):
    cutoff = cutoffs[0]
    within(cutoff, SYNTH_LOWPASS_RANGE, "coupure du passe-bas")
    padded = np.concatenate([x, np.zeros(int(0.03 * RATE))])
    y = lowpass(padded, cutoff, SYNTH_LOWPASS_ORDER)
    for extra in cutoffs[1:]:
        y = lowpass(y, extra, SYNTH_LOWPASS_ORDER)
    level = np.abs(y)
    alive = np.where(level > np.max(level) * 1e-4)[0]
    y = y[: alive[-1] + 1]
    pad = np.zeros(int(EDGE_PAD_S * RATE))
    y = np.concatenate([pad, y, pad])
    if hold > len(y) / RATE:
        y = np.concatenate([y, np.zeros(int(round(hold * RATE)) - len(y))])
    return y


def bubble(start_hz, end_hz, length, attack=0.006):
    within(length, BUBBLE_LENGTH_S, "durée de la bulle")
    within(attack, BUBBLE_ATTACK_S, "attaque de la bulle")
    bounds = BUBBLE_RISE if end_hz > start_hz else BUBBLE_FALL
    within(start_hz, bounds[0], "départ de la bulle")
    within(end_hz, bounds[1], "arrivée de la bulle")
    pitch(max(start_hz, end_hz))
    t = timeline(length)
    sweep = start_hz * (end_hz / start_hz) ** np.minimum(t / (BUBBLE_GLIDE_SHARE * length), 1.0)
    phase = 2 * np.pi * np.cumsum(sweep) / RATE
    decay = length / 3.0
    tone = np.sin(phase) * envelope(t, attack, decay)
    return finish(released(tone, min(0.012, length / 4)))


def pair(first, second, gap=0.065, length=0.2, cutoffs=(SYNTH_LOWPASS_HZ,)):
    within(gap, PAIR_GAP_S, "écart des deux notes")
    within(length, PAIR_LENGTH_S, "durée des deux notes")
    head = mallet_note(first, gap + 0.05, 0.045, gain=0.85)
    tail = mallet_note(second, length - gap, 0.06)
    return finish(place([(0.0, head), (gap, tail)], length), cutoffs)


def soft_error(first, second, gap=0.075, length=0.21):
    within(length, ERROR_LENGTH_S, "durée de l'erreur")
    if pitch(second) >= pitch(first) or pitch(first) > note("E4") + 1e-6:
        raise ValueError("une erreur descend dans le grave, jamais au-dessus de E4")
    head = mallet_note(first, gap + ERROR_DAMP_S, 0.05, attack=0.006, gain=0.9)
    tail = mallet_note(second, length - gap, 0.07, attack=0.006)
    return finish(place([(0.0, head), (gap, tail)], length), (SYNTH_LOWPASS_HZ, ERROR_LOWPASS_HZ))


def phrase(names, step, length, decay=0.09, last_decay=None, attack=0.004):
    parts = []
    for index, name in enumerate(names):
        at = index * step
        final = index == len(names) - 1
        span = length - at if final else min(step + 0.12, length - at)
        tone = mallet_note(name, span, (last_decay or decay) if final else decay, attack=attack, gain=0.82 + 0.06 * index)
        parts.append((at, tone))
    return finish(place(parts, length))


def arpeggio(names, step=0.11, length=0.95, last_decay=0.28):
    if not 3 <= len(names) <= 4:
        raise ValueError("un jingle compte 3 ou 4 notes")
    if length + 2 * EDGE_PAD_S > JINGLE_MAX_S:
        raise ValueError("un jingle dure 1 s au plus")
    return phrase(names, step, length, decay=0.12, last_decay=last_decay)


def cadence(names, step=0.15, length=0.9):
    if not 3 <= len(names) <= 4 or any(pitch(b) >= pitch(a) for a, b in zip(names, names[1:])):
        raise ValueError("une cadence de défaite descend sur 3 ou 4 notes")
    if length + 2 * EDGE_PAD_S > JINGLE_MAX_S:
        raise ValueError("un jingle dure 1 s au plus")
    return phrase(names, step, length, decay=0.11, last_decay=0.26, attack=0.008)


def single(name, length=0.24, decay=0.07):
    return finish(mallet_note(name, length, decay))


def wood_tick(center=TICK_CENTER_HZ, length=0.034):
    within(length, TICK_LENGTH_S, "durée du toc")
    t = timeline(length)
    modes = ((1.0, 1.0, 0.007), (1.62, 0.45, 0.004), (0.62, 0.5, 0.009))
    tone = np.zeros_like(t)
    for ratio, gain, decay in modes:
        tone += gain * np.sin(2 * np.pi * pitch(center * ratio) * t) * envelope(t, 0.0015, decay)
    band = bandpass(np.concatenate([released(tone, 0.008), np.zeros(int(0.006 * RATE))]), *TICK_BAND)
    return finish(band)


def tick_tock(first=600.0, second=500.0, gap=0.12):
    tick = wood_tick(first)
    tock = wood_tick(second)
    start = int(round(gap * RATE))
    mix = np.zeros(start + len(tock))
    mix[: len(tick)] += tick
    mix[start:] += tock
    return mix


def ringback(first="A4", second="C#5", length=1.2, hold=2.4):
    low = mallet_note(first, length, 0.42, attack=0.025)
    high = mallet_note(second, length, 0.38, attack=0.03, gain=0.7)
    return finish(place([(0.0, low), (0.0, high)], length), hold=hold)


def wood_contact(length, contact):
    within(contact, PIECE_CLICK_S, "durée du contact bois sur bois")
    impulse = np.zeros(int(round(length * RATE)))
    impulse[0] = 1.0
    ring = bandpass(impulse, *PIECE_CLICK_BAND)
    n = int(round(contact * RATE))
    window = np.zeros_like(ring)
    window[:n] = 0.5 + 0.5 * np.cos(np.pi * np.arange(n) / n)
    shaped = ring * window
    return shaped / (np.max(np.abs(shaped)) + 1e-12)


def piece_hit(body, cavity, knock, length=0.055, contact=0.003, weight=1.0, gain=1.0):
    within(body, PIECE_BODY_HZ, "corps du plateau")
    within(cavity, PIECE_CAVITY_HZ, "cavité du bois")
    within(knock, PIECE_KNOCK_HZ, "claquement du bois dur")
    within(length, PIECE_LENGTH_S, "durée de l'impact")
    t = timeline(length)
    sag = 1.0 + PIECE_SAG * np.exp(-t / PIECE_SAG_S)
    board = weight * np.sin(2 * np.pi * np.cumsum(pitch(body) * sag) / RATE) * envelope(t, 0.0006, length / 4.5)
    hollow = 0.8 * np.sin(2 * np.pi * pitch(cavity) * t) * envelope(t, 0.0004, length / 6)
    snap = 0.6 * np.sin(2 * np.pi * pitch(knock) * t) * envelope(t, 0.0003, length / 11)
    strike = board + hollow + snap + 1.0 * wood_contact(length, contact)
    return gain * released(strike, length / 3)


def marimba_note(freq, length, decay, attack=0.006, gain=1.0):
    hz = pitch(freq)
    t = timeline(length)
    bar = np.sin(2 * np.pi * hz * t) * envelope(t, attack, decay)
    bar += 10 ** (MARIMBA_OVERTONE_DB / 20) * np.sin(2 * np.pi * 4 * hz * t) * envelope(t, attack / 2, decay / 5)
    return gain * released(bar, min(0.03, length / 3))


def piece_move():
    return finish(piece_hit(210.0, 540.0, 1180.0, 0.055, 0.003), (PIECE_LOWPASS_HZ,))


def piece_capture(gap=0.022):
    within(gap, CAPTURE_GAP_S, "écart des deux contacts")
    taken = piece_hit(228.0, 590.0, 1270.0, 0.034, 0.0025, weight=0.7, gain=0.55)
    landed = piece_hit(196.0, 505.0, 1100.0, 0.058, 0.0045, weight=1.25)
    return finish(place([(0.0, taken), (gap, landed)], gap + 0.058), (PIECE_LOWPASS_HZ,))


def piece_castle(gap=0.115):
    within(gap, CASTLE_GAP_S, "écart du roi et de la tour")
    king = piece_hit(202.0, 525.0, 1150.0, 0.055, 0.0035)
    rook = piece_hit(226.0, 585.0, 1260.0, 0.05, 0.003, weight=0.9)
    return finish(place([(0.0, king), (gap, rook)], gap + 0.05), (PIECE_LOWPASS_HZ,))


def piece_premove():
    return finish(piece_hit(236.0, 605.0, 1320.0, 0.04, 0.002, weight=0.7), (PIECE_LOWPASS_HZ,))


def piece_promote(chord=("G4", "C5", "E5"), at=0.045, roll=0.012, length=0.25):
    parts = [(0.0, piece_hit(210.0, 540.0, 1180.0, 0.055, 0.003))]
    for index, name in enumerate(chord):
        start = at + index * roll
        parts.append((start, marimba_note(name, length - start, 0.075, gain=0.16)))
    return finish(place(parts, length), (PIECE_LOWPASS_HZ,))


INSTRUMENTS = {
    "bubble": bubble,
    "pair": pair,
    "soft_error": soft_error,
    "phrase": phrase,
    "arpeggio": arpeggio,
    "cadence": cadence,
    "single": single,
    "wood_tick": wood_tick,
    "tick_tock": tick_tock,
    "ringback": ringback,
    "piece_move": piece_move,
    "piece_capture": piece_capture,
    "piece_castle": piece_castle,
    "piece_premove": piece_premove,
    "piece_promote": piece_promote,
}
