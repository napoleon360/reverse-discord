import numpy as np

from dsp import (
    A3, A4, A5, A6, B4, B5, D3, D4, D5, D6, D7, E4, E5, E6, FS4, FS5, FS6, G4,
    RATE, Track, bandpass, burst, celesta, fade_out, glass, highpass, lowpass, marimba, noise,
    pluck, resonate, rng_for, room, seconds, smooth_attack, swept_noise, thud, tick, woodblock,
)


def voice(frequency, name, length=1.0, mute=1.0, shimmer=0.18):
    rng = rng_for(f"{name}{frequency}")
    body = marimba(frequency, length, rng, mute)
    sparkle = celesta(frequency * 2, length, rng) * shimmer
    return body + sparkle


def phrase(name, notes, length, mute=1.0, shimmer=0.18, wet=0.14, decay=0.5):
    track = Track()
    for at, frequency, gain in notes:
        track.add(at, voice(frequency, name, length, mute, shimmer), gain)
    return room(track.render(), decay, wet, rng_for(name))


def plucked(name, notes, length=0.8, damping=0.993, brightness=0.55, wet=0.12):
    track = Track()
    for at, frequency, gain in notes:
        track.add(at, pluck(frequency, length, damping, brightness, rng_for(f"{name}{frequency}{at}")), gain)
    return room(track.render(), 0.4, wet, rng_for(name))


def bells(name, notes, length=1.4, kind=celesta, wet=0.16):
    track = Track()
    for at, frequency, gain in notes:
        track.add(at, kind(frequency, length, rng_for(f"{name}{frequency}{at}")), gain)
    return room(track.render(), 0.6, wet, rng_for(name))


def knocks(name, pattern, frequency=420.0, decay=0.05, brightness=1.0, wet=0.06):
    rng = rng_for(name)
    track = Track()
    for at, gain, ratio in pattern:
        track.add(at, woodblock(frequency * ratio, rng, decay, brightness), gain)
    return room(track.render(), 0.25, wet, rng)


def chips(name, count=6, spread=0.22, low=2600.0, high=5200.0):
    rng = rng_for(name)
    track = Track()
    at = 0.0
    for index in range(count):
        click = np.zeros(int(0.08 * RATE))
        hit = highpass(burst(0.0006, rng), 1500)
        click[: len(hit)] += hit
        tone = sum(resonate(click, rng.uniform(low, high), rng.uniform(0.012, 0.03)) for _ in range(3))
        track.add(at, smooth_attack(tone, 0.0003), 0.9 ** index * rng.uniform(0.6, 1.0))
        at += rng.uniform(0.012, spread / count * 1.6)
    return room(track.render(), 0.2, 0.05, rng)


def swish(name, duration=0.22, start=5200.0, end=1800.0, attack=0.25):
    rng = rng_for(name)
    shape = lambda t: np.minimum(t / (duration * attack), 1.0) * np.exp(-np.maximum(t - duration * attack, 0) / (duration * 0.35))
    return swept_noise(duration, start, end, rng, 1.1, shape)


def paper(name, duration=0.42):
    rng = rng_for(name)
    flutter = lowpass(rng.standard_normal(int(duration * RATE)), 28)
    flutter = 0.55 + 0.45 * flutter / (np.max(np.abs(flutter)) + 1e-9)
    body = bandpass(noise(duration, rng), 700, 5200) * flutter
    shape = np.sin(np.pi * np.clip(seconds(duration) / duration, 0, 1)) ** 1.5
    track = Track().add(0, body * shape)
    track.add(duration * 0.78, thud(rng, 140, 0.12), 0.35)
    return track.render()


def scribble(name, duration=0.5, rate=11.0):
    rng = rng_for(name)
    t = seconds(duration)
    strokes = np.abs(np.sin(np.pi * rate * t)) ** 2
    grain = bandpass(noise(duration, rng), 2200, 7000)
    return grain * strokes * np.minimum(t / 0.02, 1) * np.exp(-t / (duration * 0.7))


def pop(name, start=420.0, end=1250.0):
    t = seconds(0.09)
    phase = 2 * np.pi * np.cumsum(start * (end / start) ** np.minimum(t / 0.025, 1)) / RATE
    body = np.sin(phase) * np.exp(-t / 0.028)
    return room(smooth_attack(body, 0.0008), 0.2, 0.05, rng_for(name))


def whoosh(name, duration, start, end):
    rng = rng_for(name)
    shape = lambda t: np.sin(np.pi * np.clip(t / duration, 0, 1)) ** 1.6
    return swept_noise(duration, start, end, rng, 0.8, shape)


def boom(name, duration=1.1):
    rng = rng_for(name)
    t = seconds(duration)
    frequency = 46 + 38 * np.exp(-t / 0.12)
    body = np.sin(2 * np.pi * np.cumsum(frequency) / RATE) * np.exp(-t / 0.32)
    rumble = lowpass(noise(duration, rng), 160) * np.exp(-t / 0.2) * 0.5
    return room(smooth_attack(body + rumble, 0.004), 0.9, 0.12, rng, 1800)


def radio_click(name, on=True):
    rng = rng_for(name)
    track = Track()
    track.add(0, tick(rng, 3200 if on else 2400, 0.004), 0.8)
    squelch = bandpass(noise(0.05, rng), 1100, 3200) * np.exp(-seconds(0.05) / 0.012)
    track.add(0.006, squelch, 0.22 if on else 0.14)
    return track.render()


def wheel(name, duration=1.5):
    rng = rng_for(name)
    track = Track()
    at, gap = 0.0, 0.032
    while at < duration:
        track.add(at, woodblock(2300 * rng.uniform(0.97, 1.03), rng, 0.008, 1.2), 0.5)
        track.add(at, tick(rng, 5200, 0.003), 0.25)
        at += gap
        gap *= 1.085
    return room(track.render(), 0.25, 0.05, rng)


def stamp(name):
    rng = rng_for(name)
    track = Track().add(0, thud(rng, 120, 0.2), 1.0)
    track.add(0.002, bandpass(burst(0.03, rng), 900, 3200), 0.5)
    return track.render()


def roll(name, duration=0.9, frequency=520.0):
    rng = rng_for(name)
    track = Track()
    at = 0.0
    while at < duration:
        level = 0.25 + 0.75 * (at / duration)
        track.add(at, woodblock(frequency * rng.uniform(0.98, 1.02), rng, 0.03, 0.8), level * rng.uniform(0.7, 1.0))
        at += 0.045
    return room(track.render(), 0.3, 0.06, rng)


def chord(name, notes, at=0.0, length=1.6, shimmer=0.3):
    return [(at + index * 0.012, frequency, 0.6) for index, frequency in enumerate(notes)]


def win():
    notes = [(0.0, D5, 0.7), (0.09, FS5, 0.7), (0.18, A5, 0.75), (0.3, D6, 0.85)]
    notes += chord("win", [D6, FS6, A6], 0.46)
    return phrase("game.win", notes, 1.6, shimmer=0.35, wet=0.18, decay=0.8)


def lose():
    notes = [(0.0, B4, 0.7), (0.16, A4, 0.65), (0.34, FS4, 0.6), (0.56, D4, 0.55)]
    return lowpass(phrase("game.lose", notes, 1.2, mute=0.8, shimmer=0.06, wet=0.16, decay=0.6), 3200)


def podium():
    track = Track().add(0, roll("game.podium.roll", 0.85, 470), 0.55)
    notes = [(0.0, A5, 0.7), (0.01, D6, 0.7), (0.02, FS6, 0.7), (0.12, A6, 0.55)]
    track.add(0.9, phrase("game.podium", notes, 1.6, shimmer=0.4, wet=0.2, decay=0.8))
    return track.render()


def ringtone():
    notes = [
        (0.0, D5, 0.8), (0.16, FS5, 0.75), (0.32, A5, 0.8), (0.52, E6, 0.85),
        (1.02, D5, 0.7), (1.18, FS5, 0.7), (1.34, B5, 0.75), (1.56, A5, 0.85),
    ]
    return phrase("call.incoming", notes, 1.3, shimmer=0.3, wet=0.16, decay=0.6)


def ringback():
    notes = [(0.0, A4, 0.6), (0.0, D5, 0.45), (0.42, A4, 0.55), (0.42, D5, 0.4)]
    return lowpass(phrase("call.outgoing", notes, 1.0, mute=0.7, shimmer=0.08, wet=0.12), 3500)


def whisper():
    rng = rng_for("voice.whisper")
    t = seconds(0.42)
    air = bandpass(noise(0.42, rng), 2500, 7500) * np.sin(np.pi * np.clip(t / 0.42, 0, 1)) ** 2 * 0.35
    track = Track().add(0, air)
    track.add(0.12, celesta(FS6, 0.9, rng), 0.35)
    return room(track.render(), 0.5, 0.16, rng)


def error():
    return lowpass(knocks("ui.error", [(0.0, 1.0, 1.0), (0.11, 0.8, 0.84)], 210, 0.05, 0.6), 2200)


def shimmer_up(name, base, steps=4, gap=0.06):
    ladder = [D6, FS6, A6, D7, FS6 * 2][:steps] if base is None else base
    return bells(name, [(index * gap, frequency, 0.6) for index, frequency in enumerate(ladder)], 1.0, glass, 0.18)


def card_snap(name):
    rng = rng_for(name)
    track = Track().add(0, swish(name + ".s", 0.08, 6500, 2600, 0.5), 0.7)
    track.add(0.05, tick(rng, 2600, 0.01), 0.9)
    return track.render()


SYNTH = {
    "call.incoming": ("alert", ringtone),
    "call.outgoing": ("call", ringback),
    "call.connected": ("call", lambda: phrase("call.connected", [(0.0, D5, 0.7), (0.0, A5, 0.55), (0.14, D6, 0.8)], 1.1, shimmer=0.32)),
    "call.ended": ("call", lambda: phrase("call.ended", [(0.0, A5, 0.7), (0.15, D5, 0.65), (0.3, D4, 0.5)], 1.0, mute=0.8, shimmer=0.08)),
    "voice.join_self": ("ui", lambda: phrase("voice.join_self", [(0.0, D5, 0.7), (0.08, FS5, 0.7), (0.16, A5, 0.8)], 0.9, shimmer=0.22)),
    "voice.leave_self": ("ui", lambda: phrase("voice.leave_self", [(0.0, A5, 0.7), (0.08, FS5, 0.65), (0.16, D5, 0.65)], 0.9, mute=0.85, shimmer=0.1)),
    "voice.join_other": ("soft", lambda: plucked("voice.join_other", [(0.0, E5, 0.8), (0.07, A5, 0.9)], 0.6)),
    "voice.leave_other": ("soft", lambda: plucked("voice.leave_other", [(0.0, A5, 0.8), (0.07, E5, 0.8)], 0.6, 0.99)),
    "voice.mute": ("ui", lambda: phrase("voice.mute", [(0.0, A5, 0.75), (0.06, D5, 0.8)], 0.45, mute=0.6, shimmer=0.05, wet=0.08)),
    "voice.unmute": ("ui", lambda: phrase("voice.unmute", [(0.0, D5, 0.75), (0.06, A5, 0.8)], 0.45, mute=0.7, shimmer=0.16, wet=0.08)),
    "voice.deafen": ("ui", lambda: lowpass(phrase("voice.deafen", [(0.0, FS5, 0.7), (0.07, D5, 0.7), (0.14, A4, 0.75)], 0.45, mute=0.5, shimmer=0.0, wet=0.06), 2600)),
    "voice.undeafen": ("ui", lambda: phrase("voice.undeafen", [(0.0, A4, 0.7), (0.07, D5, 0.7), (0.14, FS5, 0.8)], 0.5, mute=0.7, shimmer=0.3, wet=0.1)),
    "voice.ptt_on": ("soft", lambda: radio_click("voice.ptt_on", True)),
    "voice.ptt_off": ("soft", lambda: radio_click("voice.ptt_off", False)),
    "voice.moved": ("ui", lambda: Track().add(0, whoosh("voice.moved.w", 0.32, 900, 2600), 0.5).add(0.2, phrase("voice.moved", [(0.0, FS5, 0.6), (0.07, B5, 0.7)], 0.7, shimmer=0.2), 1.0).render()),
    "voice.disconnected": ("ui", lambda: lowpass(phrase("voice.disconnected", [(0.0, A4, 0.7), (0.12, E4, 0.7), (0.24, D4, 0.6)], 0.9, mute=0.7, shimmer=0.0), 2400)),
    "voice.whisper": ("soft", whisper),
    "stream.start": ("ui", lambda: Track().add(0, whoosh("stream.start.w", 0.38, 600, 4200), 0.6).add(0.26, bells("stream.start", [(0.0, A5, 0.6), (0.06, E6, 0.6)], 1.1), 1.0).render()),
    "stream.stop": ("ui", lambda: Track().add(0, whoosh("stream.stop.w", 0.38, 4200, 600), 0.5).add(0.24, bells("stream.stop", [(0.0, E6, 0.5), (0.07, A5, 0.55)], 0.9), 0.9).render()),
    "chat.message": ("ui", lambda: plucked("chat.message", [(0.0, A5, 0.75), (0.07, D6, 0.9)], 0.7, 0.992, 0.5)),
    "chat.mention": ("alert", lambda: phrase("chat.mention", [(0.0, D6, 0.7), (0.07, FS6, 0.7), (0.14, A6, 0.8)], 0.8, shimmer=0.35, wet=0.12)),
    "chat.vip": ("alert", lambda: phrase("chat.vip", [(0.0, A5, 0.7), (0.1, D6, 0.75), (0.2, A5, 0.65), (0.3, D6, 0.75), (0.42, E6, 0.85)], 0.9, shimmer=0.35)),
    "chat.reminder": ("ui", lambda: bells("chat.reminder", [(0.0, E6, 0.6), (0.0, B5, 0.3), (0.26, E6, 0.55), (0.26, B5, 0.28)], 1.2)),
    "ui.activity_invite": ("ui", lambda: Track().add(0, plucked("ui.activity_invite", [(0.0, D5, 0.7), (0.07, A5, 0.75), (0.14, FS6, 0.8)], 0.8), 1.0).add(0.2, glass(D7, 0.8, rng_for("invite")), 0.12).render()),
    "ui.error": ("soft", error),
    "game.lobby_join": ("ui", lambda: Track().add(0, pop("game.lobby_join.p", 380, 900), 0.5).add(0.03, plucked("game.lobby_join", [(0.0, A5, 0.8)], 0.5), 0.8).render()),
    "game.countdown_tick": ("ui", lambda: knocks("game.countdown_tick", [(0.0, 1.0, 1.0)], 980, 0.035)),
    "game.start": ("ui", lambda: phrase("game.start", [(0.0, D5, 0.6), (0.07, FS5, 0.65), (0.14, A5, 0.7), (0.21, D6, 0.85)], 1.0, shimmer=0.3)),
    "game.timer_low": ("ui", lambda: knocks("game.timer_low", [(0.0, 0.9, 1.0), (0.22, 0.75, 0.84)], 1250, 0.025, 0.9)),
    "game.win": ("accent", win),
    "game.lose": ("ui", lose),
    "game.draw": ("ui", lambda: phrase("game.draw", [(0.0, D5, 0.6), (0.0, A5, 0.5), (0.24, D5, 0.6), (0.24, A5, 0.5)], 0.9, mute=0.85, shimmer=0.12)),
    "game.podium": ("accent", podium),
    "game.your_turn": ("ui", lambda: phrase("game.your_turn", [(0.0, FS5, 0.55), (0.11, B5, 0.7)], 0.8, mute=0.9, shimmer=0.2)),
    "chess.move": ("game", lambda: knocks("chess.move", [(0.0, 1.0, 1.0)], 760, 0.03, 0.8)),
    "chess.capture": ("game", lambda: knocks("chess.capture", [(0.0, 0.8, 1.0), (0.035, 1.0, 1.18)], 820, 0.028, 1.1)),
    "chess.castle": ("game", lambda: knocks("chess.castle", [(0.0, 0.85, 1.0), (0.16, 1.0, 0.92)], 760, 0.03, 0.8)),
    "chess.check": ("game", lambda: Track().add(0, knocks("chess.check.k", [(0.0, 1.0, 1.0)], 700, 0.03), 0.8).add(0.01, glass(E6, 0.9, rng_for("check")), 0.5).add(0.01, glass(B5 * 1.06, 0.9, rng_for("check2")), 0.18).render()),
    "chess.promote": ("game", lambda: bells("chess.promote", [(0.0, D6, 0.55), (0.06, FS6, 0.55), (0.12, A6, 0.6), (0.18, D7, 0.65)], 1.2)),
    "chess.premove": ("soft", lambda: knocks("chess.premove", [(0.0, 1.0, 1.0)], 1400, 0.018, 1.2)),
    "chess.illegal": ("soft", lambda: lowpass(knocks("chess.illegal", [(0.0, 1.0, 1.0), (0.09, 0.75, 0.86)], 240, 0.04, 0.6), 2000)),
    "chess.offer": ("ui", lambda: plucked("chess.offer", [(0.0, A5, 0.8), (0.12, B5, 0.9)], 0.7)),
    "chess.game_end": ("game", lambda: Track().add(0, knocks("chess.game_end.k", [(0.0, 1.0, 1.0)], 640, 0.04), 0.9).add(0.04, phrase("chess.game_end", [(0.0, D4, 0.6), (0.0, A4, 0.45), (0.0, D5, 0.4)], 1.4, mute=0.9, shimmer=0.12), 0.8).render()),
    "connect4.hover": ("soft", lambda: tick(rng_for("connect4.hover"), 3600, 0.005)),
    "connect4.drop": ("game", lambda: Track().add(0, swish("connect4.drop.s", 0.18, 2400, 900), 0.4).add(0.16, knocks("connect4.drop.k", [(0.0, 1.0, 1.0), (0.09, 0.45, 1.02), (0.15, 0.2, 1.01)], 560, 0.02, 1.2), 1.0).render()),
    "connect4.win_line": ("game", lambda: shimmer_up("connect4.win_line", None, 4, 0.07)),
    "connect4.round_end": ("ui", lambda: phrase("connect4.round_end", [(0.0, A5, 0.6), (0.0, D6, 0.5), (0.18, D6, 0.75)], 0.9, shimmer=0.25)),
    "connect4.full": ("soft", lambda: lowpass(knocks("connect4.full", [(0.0, 1.0, 1.0)], 300, 0.03, 0.7), 2400)),
    "sketch.word_pick": ("game", lambda: scribble("sketch.word_pick", 0.36)),
    "sketch.hint_reveal": ("ui", lambda: bells("sketch.hint_reveal", [(0.0, A6, 0.5), (0.05, E6, 0.35)], 1.0, glass)),
    "sketch.warm": ("ui", lambda: plucked("sketch.warm", [(0.0, FS5, 0.7), (0.09, A5, 0.75), (0.18, FS5, 0.6), (0.27, A5, 0.7)], 0.5)),
    "sketch.found_self": ("accent", lambda: phrase("sketch.found_self", [(0.0, D6, 0.7), (0.06, FS6, 0.7), (0.12, A6, 0.8)], 1.1, shimmer=0.4, wet=0.18)),
    "sketch.found_other": ("soft", lambda: bells("sketch.found_other", [(0.0, A6, 0.6)], 0.8)),
    "sketch.round_clear": ("ui", lambda: phrase("sketch.round_clear", [(0.0, A5, 0.6), (0.06, D6, 0.65), (0.12, FS6, 0.7), (0.2, A6, 0.75)], 1.2, shimmer=0.35)),
    "sketch.react": ("soft", lambda: pop("sketch.react")),
    "trivia.question": ("ui", lambda: phrase("trivia.question", [(0.0, A5, 0.7), (0.0, A6, 0.15)], 0.9, shimmer=0.3)),
    "trivia.lock": ("soft", lambda: Track().add(0, tick(rng_for("trivia.lock"), 3000, 0.008), 1.0).add(0.03, tick(rng_for("trivia.lock2"), 4400, 0.005), 0.6).render()),
    "trivia.correct": ("ui", lambda: phrase("trivia.correct", [(0.0, D6, 0.7), (0.08, A6, 0.8)], 0.9, shimmer=0.35)),
    "trivia.wrong": ("soft", lambda: lowpass(phrase("trivia.wrong", [(0.0, B4, 0.7), (0.1, A4, 0.7)], 0.6, mute=0.6, shimmer=0.0, wet=0.08), 2400)),
    "trivia.streak": ("ui", lambda: bells("trivia.streak", [(0.0, A6, 0.5), (0.05, D7, 0.55), (0.1, FS6 * 2, 0.5)], 1.0, glass)),
    "trivia.leaderboard": ("ui", lambda: Track().add(0, roll("trivia.leaderboard.r", 0.45, 560), 0.5).add(0.48, phrase("trivia.leaderboard", [(0.0, D6, 0.6), (0.0, A5, 0.5)], 1.0, shimmer=0.3), 1.0).render()),
    "poker.deal": ("game", lambda: swish("poker.deal", 0.16, 6000, 2200)),
    "poker.flip": ("game", lambda: card_snap("poker.flip")),
    "poker.check": ("game", lambda: knocks("poker.check", [(0.0, 1.0, 1.0), (0.12, 0.9, 1.0)], 230, 0.035, 0.7)),
    "poker.chips": ("game", lambda: chips("poker.chips", 5, 0.18)),
    "poker.all_in": ("game", lambda: Track().add(0, swish("poker.all_in.s", 0.35, 1800, 900), 0.4).add(0.05, chips("poker.all_in", 14, 0.5), 1.0).render()),
    "poker.fold": ("soft", lambda: swish("poker.fold", 0.26, 3600, 1200, 0.4)),
    "poker.pot_win": ("game", lambda: Track().add(0, chips("poker.pot_win", 18, 0.7), 1.0).add(0.55, bells("poker.pot_win.b", [(0.0, D6, 0.4), (0.05, A6, 0.4)], 1.0), 0.5).render()),
    "poker.blinds_up": ("ui", lambda: knocks("poker.blinds_up", [(0.0, 0.8, 1.0), (0.11, 0.9, 1.335)], 880, 0.03)),
    "poker.eliminated": ("ui", lambda: Track().add(0, chips("poker.eliminated.c", 9, 0.35, 2200, 4200), 0.7).add(0.2, lowpass(phrase("poker.eliminated", [(0.0, D5, 0.6), (0.14, A4, 0.6)], 0.8, mute=0.7, shimmer=0.0), 2600), 0.8).render()),
    "codenames.clue": ("game", lambda: Track().add(0, swish("codenames.clue.s", 0.3, 2800, 1400, 0.4), 0.6).add(0.22, plucked("codenames.clue", [(0.0, E5, 0.6), (0.06, B5, 0.7)], 0.6), 0.8).render()),
    "codenames.mark": ("soft", lambda: Track().add(0, tick(rng_for("codenames.mark"), 1900, 0.012), 1.0).add(0.002, thud(rng_for("codenames.mark2"), 180, 0.06), 0.3).render()),
    "codenames.ally": ("game", lambda: Track().add(0, card_snap("codenames.ally.c"), 0.6).add(0.05, phrase("codenames.ally", [(0.0, A5, 0.6), (0.06, D6, 0.75)], 0.9, shimmer=0.3), 1.0).render()),
    "codenames.neutral": ("game", lambda: Track().add(0, card_snap("codenames.neutral.c"), 0.6).add(0.05, knocks("codenames.neutral", [(0.0, 1.0, 1.0)], 360, 0.04, 0.6), 0.8).render()),
    "codenames.enemy": ("game", lambda: Track().add(0, card_snap("codenames.enemy.c"), 0.6).add(0.05, lowpass(phrase("codenames.enemy", [(0.0, B4, 0.6), (0.09, G4, 0.65)], 0.7, mute=0.6, shimmer=0.0), 2600), 1.0).render()),
    "codenames.assassin": ("accent", lambda: Track().add(0, card_snap("codenames.assassin.c"), 0.5).add(0.04, boom("codenames.assassin.b"), 1.0).add(0.06, lowpass(phrase("codenames.assassin", [(0.0, D3, 0.5), (0.0, A3, 0.35)], 1.6, mute=1.0, shimmer=0.0), 1500), 0.8).render()),
    "codenames.turn_end": ("ui", lambda: Track().add(0, swish("codenames.turn_end.s", 0.2, 2200, 900, 0.4), 0.4).add(0.08, plucked("codenames.turn_end", [(0.0, B5, 0.6), (0.08, E5, 0.65)], 0.6), 0.9).render()),
    "gartic.step_start": ("ui", lambda: Track().add(0, scribble("gartic.step_start.s", 0.2, 14), 0.35).add(0.05, bells("gartic.step_start", [(0.0, A5, 0.55), (0.07, E6, 0.6)], 1.0), 1.0).render()),
    "gartic.ready": ("soft", lambda: Track().add(0, tick(rng_for("gartic.ready"), 2700, 0.008), 1.0).add(0.035, tick(rng_for("gartic.ready2"), 3900, 0.006), 0.7).render()),
    "gartic.pass_book": ("game", lambda: paper("gartic.pass_book", 0.45)),
    "gartic.album_next": ("game", lambda: Track().add(0, paper("gartic.album_next", 0.34), 1.0).add(0.3, bells("gartic.album_next.b", [(0.0, D6, 0.4)], 0.8), 0.35).render()),
    "gartic.react": ("soft", lambda: pop("gartic.react", 520, 1500)),
    "petitbac.letter_spin": ("game", lambda: wheel("petitbac.letter_spin")),
    "petitbac.letter_lock": ("game", lambda: Track().add(0, stamp("petitbac.letter_lock.s"), 0.8).add(0.02, bells("petitbac.letter_lock", [(0.0, D6, 0.5), (0.0, A5, 0.35)], 1.0), 0.7).render()),
    "petitbac.stop_alert": ("alert", lambda: phrase("petitbac.stop_alert", [(0.0, D6, 0.75), (0.1, D6, 0.75), (0.22, A6, 0.85)], 0.7, shimmer=0.35, wet=0.1)),
    "petitbac.contest": ("ui", lambda: plucked("petitbac.contest", [(0.0, FS5, 0.7), (0.1, B5, 0.85)], 0.6)),
    "petitbac.vote": ("soft", lambda: Track().add(0, stamp("petitbac.vote.s"), 0.7).add(0.01, tick(rng_for("petitbac.vote"), 2400, 0.01), 0.5).render()),
    "petitbac.round_score": ("ui", lambda: Track().add(0, roll("petitbac.round_score.r", 0.4, 600), 0.45).add(0.42, phrase("petitbac.round_score", [(0.0, FS5, 0.55), (0.0, A5, 0.5), (0.0, D6, 0.6)], 1.0, shimmer=0.3), 1.0).render()),
}

LEVELS = {"soft": -29.0, "ui": -25.0, "game": -24.0, "call": -24.0, "accent": -22.0, "alert": -21.0}
