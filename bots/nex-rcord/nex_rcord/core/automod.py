from __future__ import annotations

import re
import unicodedata
from collections import deque
from collections.abc import Iterable, Sequence
from dataclasses import dataclass, field

from .errors import InvalidArgument
from .mention_scan import live_mentions
from .migrations import AUTOMOD_RULES

ACTIONS: tuple[str, ...] = ("delete", "warn", "timeout", "kick")
CONTENT_RULES: frozenset[str] = frozenset({"words", "invites", "links", "mentions", "zalgo", "emojis", "caps"})
CHECK_ORDER: tuple[str, ...] = ("words", "invites", "links", "mentions", "zalgo", "emojis", "caps", "duplicates", "spam")
SANCTION_COOLDOWN = 30.0
FLOOD_MEMORY = 3_600.0
FLOOD_DEPTH = 60
LIST_MAX = 100
ENTRY_MAX = 100
EXEMPT_CHANNELS_MAX = 25
EXEMPT_ROLES_MAX = 20
WORD_MIN = 2
PLURALS: tuple[str, ...] = ("s", "x", "e", "es")


@dataclass(frozen=True)
class Limits:
    limit: int
    window: int
    low: int
    high: int
    window_low: int = 1
    window_high: int = 3_600


LIMITS: dict[str, Limits] = {
    "spam": Limits(5, 5, 2, 50, 1, 60),
    "duplicates": Limits(3, 60, 2, 20, 5, 3_600),
    "mentions": Limits(5, 60, 2, 50),
    "caps": Limits(10, 60, 5, 100),
    "emojis": Limits(8, 60, 2, 100),
    "zalgo": Limits(4, 60, 1, 50),
    "invites": Limits(1, 60, 1, 1),
    "links": Limits(1, 60, 1, 1),
    "words": Limits(1, 60, 1, 1),
}
PERCENT_LOW = 50
PERCENT_HIGH = 100
LISTED_RULES: frozenset[str] = frozenset({"invites", "links", "words"})
WINDOW_RULES: frozenset[str] = frozenset({"spam", "duplicates"})


@dataclass(frozen=True)
class RuleConfig:
    rule: str
    enabled: bool = False
    action: str = "delete"
    timeout_secs: int = 600
    limit: int = 1
    window: int = 60
    percent: int = 70
    exempt_moderators: bool = True
    log: bool = True
    channels: frozenset[str] = field(default_factory=frozenset[str])
    roles: frozenset[str] = field(default_factory=frozenset[str])
    entries: tuple[str, ...] = ()

    @classmethod
    def default(cls, rule: str) -> RuleConfig:
        limits = LIMITS[rule]
        return cls(rule, limit=limits.limit, window=limits.window)


@dataclass(frozen=True)
class Hit:
    rule: str
    detail: str


_HOMOGLYPHS = str.maketrans(
    {
        "а": "a", "е": "e", "о": "o", "р": "p", "с": "c", "у": "y", "х": "x", "к": "k", "м": "m", "т": "t", "в": "b", "н": "h", "і": "i", "ј": "j", "ѕ": "s",
        "α": "a", "ε": "e", "ο": "o", "ι": "i", "κ": "k", "ν": "v", "ρ": "p", "τ": "t", "υ": "u", "χ": "x",
        "l": "i",
    }
)
_DIGITS = {"0": "o", "1": "i", "3": "e", "4": "a", "5": "s", "7": "t", "8": "b", "9": "g"}
_SYMBOLS = {"@": "a", "$": "s", "€": "e", "!": "i", "|": "i", "+": "t", "£": "e"}
_CUSTOM_EMOJI = re.compile(r"<a?:[A-Za-z0-9_]{1,32}:\d{1,20}>")
_USER_MENTION = re.compile(r"<@!?(\d{1,20})>")
_ROLE_MENTION = re.compile(r"<@&(\d{1,20})>")
_URL = re.compile(r"\b[a-z][a-z0-9+.-]{1,15}://([^\s/?#<>\"']+)", re.IGNORECASE)
_WWW = re.compile(r"(?<![\w.@/-])(www\.[^\s/?#<>\"']+)", re.IGNORECASE)
_INVITE = re.compile(r"(?:\bhttps?://(?P<host>[A-Za-z0-9.-]+(?::\d{1,5})?)/invite/|\brcord://invite/)(?P<code>[A-Za-z0-9_-]{1,64})", re.IGNORECASE)
_DISCORD_INVITE = re.compile(r"\b(?:discord(?:app)?\.com/invite|discord\.gg)/[A-Za-z0-9-]+", re.IGNORECASE)
_DOMAIN = re.compile(r"^(?=.{1,253}$)(?:[a-z0-9](?:[a-z0-9-]{0,61}[a-z0-9])?\.)+[a-z0-9-]{2,63}$")
_SPACES = re.compile(r"\s+")
UNDRAWN = dict.fromkeys(
    (
        *(0x0C, 0x0D, 0x0605, 0x06E5, 0x06E6, 0x070F, 0x1843, 0x2028, 0x2029, 0x23E1, 0xA8FA, 0xF301),
        *range(0x2E0F, 0x2E12),
        *range(0xFBB2, 0xFBC2),
        *range(0xFC5E, 0xFC64),
    )
)


def _strip_marks(text: str) -> str:
    return "".join(char for char in unicodedata.normalize("NFKD", text) if not unicodedata.combining(char))


def collapse(text: str) -> str:
    out: list[str] = []
    for char in text:
        if not out or out[-1] != char:
            out.append(char)
    return "".join(out)


def clean_chunk(chunk: str) -> str:
    folded = _strip_marks(chunk).casefold().translate(_HOMOGLYPHS)
    out: list[str] = []
    for index, char in enumerate(folded):
        if char.isalpha():
            out.append(char)
        elif char in _DIGITS:
            out.append(_DIGITS[char])
        elif char in _SYMBOLS and 0 < index < len(folded) - 1 and folded[index - 1].isalnum() and folded[index + 1].isalnum():
            out.append(_SYMBOLS[char])
    return collapse("".join(out))


@dataclass(frozen=True)
class WordPattern:
    source: str
    tokens: tuple[str, ...]
    leading: bool
    trailing: bool

    @classmethod
    def parse(cls, raw: str) -> WordPattern | None:
        text = raw.strip()
        leading = text.startswith("*")
        trailing = text.endswith("*") and len(text) > 1
        core = text.strip("*").strip()
        tokens = tuple(token for token in (clean_chunk(part) for part in core.split()) if token)
        if not tokens or sum(len(token) for token in tokens) < WORD_MIN:
            return None
        return cls(raw.strip(), tokens, leading, trailing)


def _one(token: str, core: str, leading: bool, trailing: bool) -> bool:
    if leading and trailing:
        return core in token
    if trailing:
        return token.startswith(core)
    forms = {core, *(collapse(core + suffix) for suffix in PLURALS)}
    if leading:
        return any(token.endswith(form) for form in forms)
    return token in forms


@dataclass(frozen=True)
class Tokens:
    words: tuple[str, ...]
    runs: tuple[str, ...]


def tokenize(text: str) -> Tokens:
    words: list[str] = []
    runs: list[str] = []
    current: list[str] = []
    for chunk in text.split():
        token = clean_chunk(chunk)
        if not token:
            continue
        words.append(token)
        if len(token) == 1:
            current.append(token)
            continue
        if len(current) >= 2:
            runs.append(collapse("".join(current)))
        current = []
    if len(current) >= 2:
        runs.append(collapse("".join(current)))
    return Tokens(tuple(words), tuple(runs))


def match_words(text: str, patterns: Sequence[WordPattern]) -> WordPattern | None:
    found = _match_tokens(tokenize(text), patterns)
    drawn = text.translate(UNDRAWN)
    if found is not None or drawn == text:
        return found
    return _match_tokens(tokenize(drawn), patterns)


def _match_tokens(tokens: Tokens, patterns: Sequence[WordPattern]) -> WordPattern | None:
    for pattern in patterns:
        size = len(pattern.tokens)
        if size == 1:
            core = pattern.tokens[0]
            if any(_one(token, core, pattern.leading, pattern.trailing) for token in tokens.words):
                return pattern
            if any(core in run for run in tokens.runs):
                return pattern
            continue
        for start in range(len(tokens.words) - size + 1):
            window = tokens.words[start : start + size]
            last = size - 1
            if all(
                _one(window[index], pattern.tokens[index], pattern.leading and index == 0, pattern.trailing and index == last)
                if index in (0, last)
                else window[index] == pattern.tokens[index]
                for index in range(size)
            ):
                return pattern
        joined = "".join(pattern.tokens)
        if any(joined in run for run in tokens.runs):
            return pattern
    return None


def mention_count(text: str) -> int:
    return len({found for found in live_mentions(text) if not found.startswith("c:")})


def _visible(text: str) -> str:
    stripped = _CUSTOM_EMOJI.sub(" ", text)
    stripped = _USER_MENTION.sub(" ", stripped)
    stripped = _ROLE_MENTION.sub(" ", stripped)
    stripped = _URL.sub(" ", stripped)
    return _WWW.sub(" ", stripped)


def caps_percent(text: str, minimum: int) -> int | None:
    letters = [char for char in _visible(text) if char.isalpha() and char.lower() != char.upper()]
    if len(letters) < minimum:
        return None
    upper = sum(1 for char in letters if char.isupper())
    return upper * 100 // len(letters)


def _pictograph(code: int) -> bool:
    return 0x1F000 <= code <= 0x1FAFF or 0x2600 <= code <= 0x27BF or 0x2300 <= code <= 0x23FF or 0x2B00 <= code <= 0x2BFF or code in (0x3030, 0x303D, 0x3297, 0x3299)


def _modifier(code: int) -> bool:
    return code in (0xFE0F, 0xFE0E, 0x20E3) or 0x1F3FB <= code <= 0x1F3FF or 0xE0020 <= code <= 0xE007F


def emoji_count(text: str) -> int:
    count = len(_CUSTOM_EMOJI.findall(text))
    plain = _CUSTOM_EMOJI.sub(" ", text)
    index = 0
    size = len(plain)
    while index < size:
        code = ord(plain[index])
        if plain[index] in "0123456789#*" and index + 1 < size and (ord(plain[index + 1]) == 0x20E3 or (ord(plain[index + 1]) == 0xFE0F and index + 2 < size and ord(plain[index + 2]) == 0x20E3)):
            count += 1
            index += 3 if ord(plain[index + 1]) == 0xFE0F else 2
            continue
        if not _pictograph(code):
            index += 1
            continue
        count += 1
        regional = 0x1F1E6 <= code <= 0x1F1FF
        index += 1
        if regional and index < size and 0x1F1E6 <= ord(plain[index]) <= 0x1F1FF:
            index += 1
        while index < size:
            following = ord(plain[index])
            if _modifier(following):
                index += 1
            elif following == 0x200D and index + 1 < size and _pictograph(ord(plain[index + 1])):
                index += 2
            else:
                break
    return count


def zalgo_excess(text: str) -> int:
    excess = 0
    stack = 0
    for char in unicodedata.normalize("NFC", text):
        if unicodedata.combining(char) or unicodedata.category(char) in ("Mn", "Me"):
            stack += 1
            if stack > 2:
                excess += 1
        else:
            stack = 0
    return excess


def normalize_host(raw: str) -> str:
    host = raw.rsplit("@", 1)[-1].lower().strip().rstrip(".")
    if host.startswith("["):
        return host.split("]", 1)[0] + "]"
    return host.split(":", 1)[0]


def link_hosts(text: str) -> list[str]:
    hosts = [normalize_host(found) for found in _URL.findall(text)]
    hosts.extend(normalize_host(found) for found in _WWW.findall(text))
    return [host for host in hosts if host]


def host_allowed(host: str, allowed: Iterable[str]) -> bool:
    return any(host == domain or host.endswith("." + domain) for domain in allowed)


def clean_domain(raw: str) -> str:
    text = raw.strip().lower()
    if "://" in text:
        text = text.split("://", 1)[1]
    text = text.split("/", 1)[0].split("?", 1)[0].split("#", 1)[0]
    text = normalize_host(text)
    while text.startswith("*."):
        text = text[2:]
    if not _DOMAIN.fullmatch(text):
        raise InvalidArgument("automod.bad_domain", value=raw.strip()[:80])
    return text


@dataclass(frozen=True)
class InviteRef:
    host: str | None
    code: str


@dataclass(frozen=True)
class Invites:
    local: tuple[InviteRef, ...]
    foreign: int


def invite_refs(text: str) -> Invites:
    found = [InviteRef(None if match.group("host") is None else normalize_host(match.group("host")), match.group("code")) for match in _INVITE.finditer(text)]
    return Invites(tuple(found), len(_DISCORD_INVITE.findall(text)))


def duplicate_key(text: str) -> str:
    return _SPACES.sub(" ", _strip_marks(text).casefold()).strip()


class FloodTracker:
    def __init__(self) -> None:
        self._times: dict[tuple[str, str], deque[float]] = {}
        self._texts: dict[tuple[str, str], deque[tuple[float, str]]] = {}
        self._recorded = 0

    def record(self, guild_id: str, user_id: str, text: str, now: float) -> None:
        key = (guild_id, user_id)
        times = self._times.setdefault(key, deque(maxlen=FLOOD_DEPTH))
        times.append(now)
        normalized = duplicate_key(text)
        if normalized:
            texts = self._texts.setdefault(key, deque(maxlen=FLOOD_DEPTH))
            texts.append((now, normalized))
        self._recorded += 1
        if self._recorded % 500 == 0:
            self.sweep(now)

    def messages(self, guild_id: str, user_id: str, window: float, now: float) -> int:
        return sum(1 for moment in self._times.get((guild_id, user_id), ()) if now - moment < window)

    def repeats(self, guild_id: str, user_id: str, text: str, window: float, now: float) -> int:
        normalized = duplicate_key(text)
        if not normalized:
            return 0
        return sum(1 for moment, seen in self._texts.get((guild_id, user_id), ()) if seen == normalized and now - moment < window)

    def forget(self, guild_id: str) -> None:
        for book in (self._times, self._texts):
            for key in [key for key in book if key[0] == guild_id]:
                del book[key]

    def sweep(self, now: float) -> None:
        for key in [key for key, times in self._times.items() if not times or now - times[-1] > FLOOD_MEMORY]:
            del self._times[key]
        for key in [key for key, texts in self._texts.items() if not texts or now - texts[-1][0] > FLOOD_MEMORY]:
            del self._texts[key]

    @property
    def tracked(self) -> int:
        return len(self._times)


class BurstGuard:
    def __init__(self, cooldown: float = SANCTION_COOLDOWN) -> None:
        self.cooldown = cooldown
        self._last: dict[tuple[str, ...], float] = {}

    def allow(self, key: tuple[str, ...], now: float) -> bool:
        last = self._last.get(key)
        if last is not None and now - last < self.cooldown:
            return False
        self._last[key] = now
        if len(self._last) > 10_000:
            for stale in [entry for entry, moment in self._last.items() if now - moment >= self.cooldown]:
                del self._last[stale]
        return True


def check_content(config: RuleConfig, text: str, instance_host: str | None) -> Hit | None:
    rule = config.rule
    if rule == "words":
        patterns = [pattern for pattern in (WordPattern.parse(entry) for entry in config.entries) if pattern is not None]
        found = match_words(text, patterns)
        return None if found is None else Hit(rule, found.source)
    if rule == "links":
        allowed = [*config.entries, *([instance_host] if instance_host else [])]
        blocked = [host for host in link_hosts(text) if not host_allowed(host, allowed)]
        return Hit(rule, blocked[0]) if blocked else None
    if rule == "mentions":
        count = mention_count(text)
        return Hit(rule, str(count)) if count >= config.limit else None
    if rule == "zalgo":
        excess = zalgo_excess(text)
        return Hit(rule, str(excess)) if excess >= config.limit else None
    if rule == "emojis":
        count = emoji_count(text)
        return Hit(rule, str(count)) if count >= config.limit else None
    if rule == "caps":
        percent = caps_percent(text, config.limit)
        return Hit(rule, f"{percent} %") if percent is not None and percent >= config.percent else None
    return None


def check_flood(config: RuleConfig, tracker: FloodTracker, guild_id: str, user_id: str, text: str, now: float) -> Hit | None:
    if config.rule == "spam":
        count = tracker.messages(guild_id, user_id, config.window, now)
        return Hit("spam", str(count)) if count >= config.limit else None
    if config.rule == "duplicates":
        count = tracker.repeats(guild_id, user_id, text, config.window, now)
        return Hit("duplicates", str(count)) if count >= config.limit else None
    return None


def validate_rule(rule: str) -> str:
    if rule not in AUTOMOD_RULES:
        raise InvalidArgument("errors.bad_choice", value=rule, choices=", ".join(AUTOMOD_RULES))
    return rule
