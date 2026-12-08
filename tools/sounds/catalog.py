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


PACKS = {
    "interface": Pack(
        "Interface Sounds 1.0",
        "https://opengameart.org/content/interface-sounds",
        "https://opengameart.org/sites/default/files/kenney_interfaceSounds.zip",
        "f2193d072726d6758a5f7871b2dcc54dcce0d5c35c6f0a62f92549b327c81232",
        "kenney_interfaceSounds/Audio",
        "kenney_interfaceSounds/License.txt",
    ),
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
    "jingles": Pack(
        "Short Jingles",
        "https://opengameart.org/content/85-short-music-jingles",
        "https://opengameart.org/sites/default/files/jingleSounds_Kenney.zip",
        "be324b6cf26e35c95c2a344569a2470512819d0246cc81328bef3499de3682e5",
        "jingleSounds_Kenney/OGG",
        "jingleSounds_Kenney/license.txt",
    ),
}

SHORT_MS = 250
MEDIUM_MS = 450
JINGLE_MS = 1200
LOOP_MS = 2600

SHORT = {
    "voice.mute", "voice.unmute", "voice.deafen", "voice.undeafen", "voice.ptt_on", "voice.ptt_off",
    "chat.message", "chat.mention", "game.countdown_tick", "game.timer_low", "connect4.hover",
    "codenames.mark", "petitbac.vote", "trivia.lock",
}
JINGLES = {
    "game.win", "game.lose", "game.draw", "game.podium", "chess.game_end", "connect4.win_line",
    "connect4.round_end", "poker.pot_win", "poker.eliminated", "trivia.leaderboard",
    "sketch.round_clear", "codenames.assassin", "petitbac.round_score",
}
LOOPS = {"call.incoming", "call.outgoing"}

GAME_PREFIXES = ("game.", "chess.", "connect4.", "sketch.", "trivia.", "poker.", "codenames.", "gartic.", "petitbac.")
UI_LUFS = -18.0
GAME_LUFS = -16.0


def cap_ms(name):
    if name in LOOPS:
        return LOOP_MS
    if name in JINGLES:
        return JINGLE_MS
    if name in SHORT:
        return SHORT_MS
    return MEDIUM_MS


def target_lufs(name):
    return GAME_LUFS if name.startswith(GAME_PREFIXES) else UI_LUFS


def one(pack, name, rate=1.0, **options):
    return Recipe((Layer(pack, name, rate=rate),), **options)


def jingle(name, lowpass=12000.0):
    family = name.rstrip("0123456789")
    return Recipe((Layer("jingles", f"jingles_{family}/jingles_{name}"),), lowpass=lowpass)


SOUNDS = {
    "call.incoming": Recipe(
        (Layer("interface", "glass_004"), Layer("interface", "glass_004", at=0.42, rate=0.89, gain=0.85)),
        lowpass=5000.0,
    ),
    "call.outgoing": Recipe(
        (Layer("interface", "glass_001", rate=0.75), Layer("interface", "glass_001", at=0.36, rate=0.75, gain=0.8)),
        lowpass=4000.0,
    ),
    "call.connected": one("interface", "confirmation_001"),
    "call.ended": one("interface", "minimize_003"),
    "voice.join_self": one("interface", "maximize_008"),
    "voice.leave_self": one("interface", "minimize_008"),
    "voice.join_other": one("interface", "maximize_009", rate=1.12),
    "voice.leave_other": one("interface", "minimize_009", rate=1.12),
    "voice.mute": one("interface", "toggle_002"),
    "voice.unmute": one("interface", "toggle_001"),
    "voice.deafen": one("interface", "toggle_003", rate=0.8),
    "voice.undeafen": one("interface", "toggle_004", rate=0.9),
    "voice.ptt_on": one("interface", "select_001"),
    "voice.ptt_off": one("interface", "select_002", rate=0.9),
    "voice.moved": one("interface", "drop_002"),
    "voice.disconnected": one("interface", "close_004"),
    "voice.whisper": one("interface", "glass_005", rate=0.9, lowpass=5000.0),
    "stream.start": one("interface", "open_002"),
    "stream.stop": one("interface", "close_002"),
    "chat.message": one("interface", "pluck_001"),
    "chat.mention": one("interface", "glass_002"),
    "chat.vip": one("interface", "glass_001"),
    "chat.reminder": one("interface", "question_003"),
    "ui.activity_invite": one("interface", "confirmation_003"),
    "ui.error": one("interface", "error_008"),
    "game.lobby_join": one("interface", "maximize_007"),
    "game.countdown_tick": one("interface", "tick_004"),
    "game.start": jingle("SAX16"),
    "game.timer_low": Recipe((Layer("interface", "tick_002"), Layer("interface", "tick_002", at=0.11, rate=0.8))),
    "game.win": jingle("PIZZA02"),
    "game.lose": jingle("PIZZA01"),
    "game.draw": jingle("PIZZA03"),
    "game.podium": jingle("STEEL15"),
    "game.your_turn": jingle("SAX04"),
    "chess.move": one("rpg", "bookPlace3", rate=1.3, highpass=150.0),
    "chess.capture": Recipe(
        (Layer("rpg", "bookPlace1", rate=1.2), Layer("casino", "chips-collide-2", at=0.01, gain=0.6)),
        highpass=150.0,
    ),
    "chess.castle": Recipe(
        (Layer("rpg", "bookPlace3", rate=1.35), Layer("rpg", "bookPlace2", at=0.14, rate=1.35)),
        highpass=150.0,
    ),
    "chess.check": one("interface", "bong_001"),
    "chess.promote": jingle("HIT00"),
    "chess.premove": one("rpg", "bookPlace2", rate=1.5, highpass=150.0, lowpass=4000.0),
    "chess.illegal": one("interface", "error_004"),
    "chess.offer": one("interface", "question_004"),
    "chess.game_end": jingle("STEEL13"),
    "connect4.hover": one("interface", "click_001"),
    "connect4.drop": one("casino", "chip-lay-2"),
    "connect4.win_line": jingle("NES12", lowpass=7000.0),
    "connect4.round_end": jingle("NES13", lowpass=7000.0),
    "connect4.full": one("interface", "minimize_004"),
    "sketch.word_pick": one("interface", "select_003"),
    "sketch.hint_reveal": one("interface", "maximize_002"),
    "sketch.warm": one("interface", "pluck_002"),
    "sketch.found_self": jingle("NES14", lowpass=7000.0),
    "sketch.found_other": jingle("SAX08"),
    "sketch.round_clear": jingle("PIZZA15"),
    "sketch.react": one("interface", "drop_001"),
    "trivia.question": one("interface", "question_002"),
    "trivia.lock": one("interface", "select_007"),
    "trivia.correct": jingle("HIT12"),
    "trivia.wrong": one("interface", "error_002"),
    "trivia.streak": jingle("HIT08"),
    "trivia.leaderboard": jingle("STEEL10"),
    "poker.deal": one("casino", "card-slide-4", rate=1.15),
    "poker.flip": one("casino", "card-place-2"),
    "poker.check": Recipe(
        (Layer("rpg", "bookPlace2", rate=1.4), Layer("rpg", "bookPlace2", at=0.13, rate=1.4)),
        highpass=150.0,
    ),
    "poker.chips": one("casino", "chips-stack-1"),
    "poker.all_in": one("casino", "chips-handle-4"),
    "poker.fold": one("casino", "cards-pack-take-out-1", rate=1.2),
    "poker.pot_win": one("casino", "chips-handle-5"),
    "poker.blinds_up": one("interface", "maximize_004"),
    "poker.eliminated": jingle("SAX01"),
    "codenames.clue": one("rpg", "bookOpen"),
    "codenames.mark": one("interface", "select_008"),
    "codenames.ally": one("interface", "maximize_001"),
    "codenames.neutral": one("interface", "drop_004"),
    "codenames.enemy": one("interface", "error_001"),
    "codenames.assassin": jingle("STEEL16"),
    "codenames.turn_end": one("interface", "switch_003"),
    "gartic.step_start": one("interface", "open_003"),
    "gartic.ready": jingle("HIT13"),
    "gartic.pass_book": one("rpg", "bookFlip2"),
    "gartic.album_next": one("rpg", "bookFlip3", rate=0.85),
    "gartic.react": one("interface", "drop_003"),
    "petitbac.letter_spin": one("casino", "dice-throw-2"),
    "petitbac.letter_lock": one("interface", "back_002"),
    "petitbac.stop_alert": jingle("NES10", lowpass=7000.0),
    "petitbac.contest": one("interface", "scratch_002"),
    "petitbac.vote": one("interface", "back_001"),
    "petitbac.round_score": jingle("PIZZA12"),
}


def source_files():
    used = {}
    for recipe in SOUNDS.values():
        for layer in recipe.layers:
            used.setdefault(layer.pack, set()).add(layer.name)
    return {pack: sorted(names) for pack, names in used.items()}
