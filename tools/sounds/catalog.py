from dataclasses import dataclass


@dataclass(frozen=True)
class Pack:
    title: str
    page: str
    archive: str
    sha256: str
    folder: str
    license: str


@dataclass(frozen=True)
class Layer:
    pack: str
    name: str
    at: float = 0.0
    rate: float = 1.0
    gain: float = 1.0


@dataclass(frozen=True)
class Recipe:
    layers: tuple
    highpass: float = 80.0
    lowpass: float = 16000.0
    trim_db: float = -48.0


@dataclass(frozen=True)
class Custom:
    file: str
    cap: int


@dataclass(frozen=True)
class Synth:
    instrument: str
    args: tuple = ()
    options: tuple = ()

    def describe(self):
        values = [str(value) if not isinstance(value, tuple) else "–".join(value) for value in self.args]
        return f"{self.instrument} ({', '.join(values)})" if values else self.instrument


PACKS = {
    "casino": Pack(
        "Casino Audio 1.1",
        "https://opengameart.org/content/54-casino-sound-effects-cards-dice-chips",
        "https://opengameart.org/sites/default/files/kenney_casino-audio.zip",
        "f36250766ac5bc378c13708ddf12a23a8e54a3251f8d482c7536e51b5dbafa18",
        "kenney_casino-audio/Audio",
        "kenney_casino-audio/License.txt",
    ),
    "rpg": Pack(
        "RPG Audio",
        "https://opengameart.org/content/50-rpg-sound-effects",
        "https://opengameart.org/sites/default/files/RPGsounds_Kenney.zip",
        "3ae398ad63e293f9c450bda22d5d81c3af69c74df66fc1400f33c012c0bbc231",
        "RPGsounds_Kenney/OGG",
        "RPGsounds_Kenney/license.txt",
    ),
}

SHORT_MS = 250
MEDIUM_MS = 450
JINGLE_MS = 1200
LOOP_MS = 2600

SHORT = {
    "voice.ptt_on", "voice.ptt_off", "chat.message", "chat.mention", "game.countdown_tick", "game.timer_low",
    "connect4.hover", "codenames.mark", "petitbac.vote", "trivia.lock",
}
JINGLES = {
    "game.win", "game.lose", "game.draw", "game.podium", "chess.game_end", "connect4.win_line",
    "connect4.round_end", "poker.pot_win", "poker.eliminated", "trivia.leaderboard",
    "sketch.round_clear", "codenames.assassin", "petitbac.round_score",
}
LOOPS = {"call.incoming", "call.outgoing"}

GAME_PREFIXES = ("game.", "chess.", "connect4.", "sketch.", "trivia.", "poker.", "codenames.", "gartic.", "petitbac.")
CUSTOM_LUFS = -18.0
SYNTH_LUFS = -19.0
SYNTH_JINGLE_LUFS = -17.0
GAME_LUFS = -16.0
PIECE_LUFS = {
    "chess.move": -19.0,
    "chess.capture": -19.0,
    "chess.castle": -20.0,
    "chess.premove": -21.0,
    "chess.promote": -23.0,
}
KEPT_SOURCES = {"rpg": ("footstep00", "footstep05", "footstep07")}


def cap_ms(name):
    recipe = SOUNDS[name]
    if isinstance(recipe, Custom):
        return recipe.cap
    if name in LOOPS:
        return LOOP_MS
    if name in JINGLES:
        return JINGLE_MS
    if name in SHORT:
        return SHORT_MS
    return MEDIUM_MS


def target_lufs(name):
    recipe = SOUNDS[name]
    if isinstance(recipe, Custom):
        return CUSTOM_LUFS
    if name in PIECE_LUFS:
        return PIECE_LUFS[name]
    if isinstance(recipe, Synth):
        return SYNTH_JINGLE_LUFS if name in JINGLES else SYNTH_LUFS
    return GAME_LUFS


def one(pack, name, rate=1.0, **options):
    return Recipe((Layer(pack, name, rate=rate),), **options)


def synth(instrument, *args, **options):
    return Synth(instrument, args, tuple(sorted(options.items())))


SOUNDS = {
    "call.incoming": Custom("sonnerie_call.mp3", 4950),
    "call.outgoing": synth("ringback", "A4", "C#5"),
    "call.connected": synth("pair", "C5", "G5"),
    "call.ended": synth("pair", "E5", "B4", gap=0.07, length=0.22),
    "voice.join_self": Custom("join_vocal.m4a", 1550),
    "voice.leave_self": Custom("left_vocal.mp3", 1150),
    "voice.join_other": Custom("join_vocal.m4a", 1550),
    "voice.leave_other": Custom("left_vocal.mp3", 1150),
    "voice.mute": Custom("mute_vocal.mp3", 1100),
    "voice.unmute": Custom("unmute_vocal.mp3", 1150),
    "voice.deafen": Custom("mute_casque_vocal.mp3", 1150),
    "voice.undeafen": Custom("unmute_casque_vocal.mp3", 900),
    "voice.ptt_on": synth("bubble", 260.0, 420.0, 0.06),
    "voice.ptt_off": synth("bubble", 320.0, 190.0, 0.06),
    "voice.moved": synth("pair", "D5", "G5", gap=0.07, length=0.22),
    "voice.disconnected": synth("phrase", ("A4", "F4", "D4"), 0.09, 0.4),
    "voice.whisper": synth("single", "A5", length=0.22, decay=0.06),
    "stream.start": Custom("start_streamshare.mp3", 950),
    "stream.stop": Custom("stop_streamshare.mp3", 800),
    "stream.watch_start": Custom("start_watching_stream.mp3", 900),
    "stream.watch_stop": Custom("stop_watching_stream.mp3", 900),
    "chat.message": synth("bubble", 260.0, 420.0, 0.08),
    "chat.mention": synth("pair", "E5", "A5", gap=0.06, length=0.2),
    "chat.vip": synth("phrase", ("A4", "E5", "A5"), 0.07, 0.34),
    "chat.super_reaction": synth("phrase", ("C5", "E5", "G5"), 0.05, 0.3),
    "chat.reminder": synth("pair", "E5", "C5", gap=0.075, length=0.24),
    "ui.activity_invite": synth("phrase", ("C5", "E5", "G5"), 0.065, 0.32),
    "ui.error": synth("soft_error", "E4", "C4"),
    "game.lobby_join": synth("pair", "G4", "C5"),
    "game.countdown_tick": synth("wood_tick"),
    "game.start": synth("phrase", ("C5", "E5", "G5"), 0.08, 0.38),
    "game.timer_low": synth("tick_tock"),
    "game.win": synth("arpeggio", ("C5", "E5", "G5", "C6"), step=0.1, length=0.94),
    "game.lose": synth("cadence", ("E5", "C5", "A4")),
    "game.draw": synth("arpeggio", ("C5", "G4", "C5"), step=0.13, length=0.8, last_decay=0.22),
    "game.podium": synth("arpeggio", ("C5", "E5", "G5", "B5"), step=0.12, length=0.98, last_decay=0.32),
    "game.your_turn": synth("pair", "G4", "D5", gap=0.07, length=0.22),
    "chess.move": synth("piece_move"),
    "chess.capture": synth("piece_capture"),
    "chess.castle": synth("piece_castle"),
    "chess.check": synth("pair", "A4", "E5", gap=0.06, length=0.22),
    "chess.promote": synth("piece_promote"),
    "chess.premove": synth("piece_premove"),
    "chess.illegal": synth("soft_error", "D4", "A3"),
    "chess.offer": synth("pair", "C5", "D5", gap=0.07, length=0.24),
    "chess.game_end": synth("arpeggio", ("C5", "E5", "G5", "B5"), step=0.11, length=0.95),
    "connect4.hover": synth("bubble", 280.0, 400.0, 0.05),
    "connect4.drop": one("casino", "chip-lay-2"),
    "connect4.win_line": synth("arpeggio", ("E5", "G5", "B5", "C6"), step=0.09, length=0.9),
    "connect4.round_end": synth("arpeggio", ("G4", "C5", "E5"), step=0.12, length=0.85),
    "connect4.full": synth("soft_error", "E4", "D4", gap=0.07, length=0.2),
    "sketch.word_pick": synth("bubble", 270.0, 430.0, 0.07),
    "sketch.hint_reveal": synth("single", "E5", length=0.26, decay=0.08),
    "sketch.warm": synth("pair", "G4", "B4", gap=0.065, length=0.2),
    "sketch.found_self": synth("phrase", ("C5", "E5", "G5"), 0.07, 0.36),
    "sketch.found_other": synth("pair", "D5", "G5", gap=0.06, length=0.2),
    "sketch.round_clear": synth("arpeggio", ("C5", "G5", "E5", "C6"), step=0.1, length=0.92),
    "sketch.react": synth("bubble", 250.0, 410.0, 0.055),
    "trivia.question": synth("pair", "A4", "D5", gap=0.07, length=0.22),
    "trivia.lock": synth("bubble", 330.0, 200.0, 0.06),
    "trivia.correct": synth("pair", "C5", "G5", gap=0.06, length=0.21),
    "trivia.wrong": synth("soft_error", "E4", "C4", gap=0.07, length=0.22),
    "trivia.streak": synth("phrase", ("E5", "G5", "C6"), 0.06, 0.34),
    "trivia.leaderboard": synth("arpeggio", ("G4", "C5", "E5", "G5"), step=0.12, length=0.96),
    "poker.deal": one("casino", "card-slide-4", rate=1.15),
    "poker.flip": one("casino", "card-place-2"),
    "poker.check": Recipe(
        (Layer("rpg", "bookPlace2", rate=1.4), Layer("rpg", "bookPlace2", at=0.13, rate=1.4)),
        highpass=150.0,
    ),
    "poker.chips": one("casino", "chips-stack-1"),
    "poker.all_in": one("casino", "chips-handle-4"),
    "poker.fold": one("casino", "cards-pack-take-out-1", rate=1.2),
    "poker.pot_win": synth("arpeggio", ("C5", "E5", "G5", "B5"), step=0.085, length=0.9),
    "poker.blinds_up": synth("pair", "D5", "A5", gap=0.07, length=0.22),
    "poker.eliminated": synth("cadence", ("D5", "A4", "F4")),
    "codenames.clue": one("rpg", "bookOpen"),
    "codenames.mark": synth("bubble", 265.0, 405.0, 0.055),
    "codenames.ally": synth("pair", "E5", "B5", gap=0.065, length=0.21),
    "codenames.neutral": synth("single", "A4", length=0.24, decay=0.07),
    "codenames.enemy": synth("soft_error", "D4", "A3", gap=0.07, length=0.2),
    "codenames.assassin": synth("cadence", ("C5", "A4", "E4"), step=0.16, length=0.92),
    "codenames.turn_end": synth("pair", "G5", "D5", gap=0.07, length=0.22),
    "gartic.step_start": synth("pair", "C5", "E5", gap=0.065, length=0.21),
    "gartic.ready": synth("pair", "G5", "C6", gap=0.065, length=0.22),
    "gartic.pass_book": one("rpg", "bookFlip2"),
    "gartic.album_next": one("rpg", "bookFlip3", rate=0.85),
    "gartic.react": synth("bubble", 285.0, 435.0, 0.055),
    "petitbac.letter_spin": one("casino", "dice-throw-2"),
    "petitbac.letter_lock": synth("pair", "G4", "G5", gap=0.065, length=0.22),
    "petitbac.stop_alert": synth("phrase", ("G5", "G5", "C5"), 0.11, 0.4),
    "petitbac.contest": synth("pair", "D5", "E5", gap=0.07, length=0.22),
    "petitbac.vote": synth("bubble", 255.0, 395.0, 0.06),
    "petitbac.round_score": synth("arpeggio", ("C5", "E5", "G5"), step=0.11, length=0.85),
}


def source_files():
    used = {}
    for recipe in SOUNDS.values():
        if isinstance(recipe, Recipe):
            for layer in recipe.layers:
                used.setdefault(layer.pack, set()).add(layer.name)
    return {pack: sorted(names) for pack, names in used.items()}


def retained_files():
    kept = {pack: set(names) for pack, names in source_files().items()}
    for pack, names in KEPT_SOURCES.items():
        kept.setdefault(pack, set()).update(names)
    return {pack: sorted(names) for pack, names in kept.items()}


def custom_files():
    return sorted({recipe.file for recipe in SOUNDS.values() if isinstance(recipe, Custom)})
