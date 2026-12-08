from dsp import Track, fade_out, highpass, lowpass, smooth_attack


def window(load, name, start, end, rate=1.0, fade=0.03):
    return fade_out(smooth_attack(load(name, start, end, rate), 0.002), fade)


def castle(load):
    first = window(load, "chess-place-2", 0.06, 0.30)
    second = window(load, "chess-place-1", 0.0, 0.26, 1.06)
    return Track().add(0.0, first, 0.85).add(0.13, second, 1.0).render()


SOURCES = {
    "chess.move": lambda load: window(load, "chess-place-2", 0.06, 0.30),
    "chess.capture": lambda load: window(load, "capture-1", 0.38, 0.80, fade=0.08),
    "chess.castle": castle,
    "connect4.drop": lambda load: window(load, "drop-1", 0.58, 1.20, fade=0.06),
    "poker.deal": lambda load: window(load, "deal-3", 0.18, 0.62, fade=0.06),
    "poker.fold": lambda load: lowpass(window(load, "deal-1", 0.36, 0.86, 0.92, fade=0.08), 7000),
    "poker.flip": lambda load: window(load, "flip-2", 0.16, 0.58, fade=0.05),
    "poker.check": lambda load: window(load, "knock-1", 0.95, 1.50, fade=0.08),
    "poker.chips": lambda load: window(load, "chips-2", 0.32, 1.25, fade=0.12),
    "poker.all_in": lambda load: window(load, "allin-4", 0.15, 2.05, fade=0.25),
    "gartic.album_next": lambda load: window(load, "page-4", 1.30, 2.00, fade=0.08),
    "gartic.pass_book": lambda load: highpass(window(load, "page-1", 2.10, 2.90, fade=0.1), 180),
    "gartic.ready": lambda load: window(load, "pen-4", 0.06, 0.48, fade=0.04),
    "gartic.react": lambda load: window(load, "pop-1", 0.0, 0.30, 1.05, fade=0.05),
    "sketch.react": lambda load: window(load, "pop-1", 0.0, 0.30, 0.94, fade=0.05),
    "sketch.word_pick": lambda load: window(load, "pencil-2", 0.40, 0.95, fade=0.12),
    "petitbac.letter_spin": lambda load: window(load, "wheel-1", 2.30, 3.25, fade=0.15),
    "petitbac.letter_lock": lambda load: window(load, "stamp-1", 0.94, 1.40, fade=0.08),
    "petitbac.vote": lambda load: window(load, "pen-2", 0.05, 0.40, fade=0.04),
    "codenames.mark": lambda load: window(load, "pen-3", 0.05, 0.40, fade=0.04),
}
