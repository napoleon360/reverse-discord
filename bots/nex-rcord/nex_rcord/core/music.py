from __future__ import annotations

import math
from dataclasses import dataclass
from typing import Literal

from .errors import InvalidArgument

FRAME_MS = 20
FilterName = Literal["aucun", "bassboost", "nightcore"]
FILTERS: tuple[FilterName, ...] = ("aucun", "bassboost", "nightcore")
SPEEDS: dict[str, float] = {"aucun": 1.0, "bassboost": 1.0, "nightcore": 1.25}
TrackKind = Literal["station", "file", "url", "web"]
TRACK_KINDS: tuple[TrackKind, ...] = ("station", "file", "url", "web")
LoopMode = Literal["off", "track", "queue"]
LOOP_MODES: tuple[LoopMode, ...] = ("off", "track", "queue")
VoteAction = Literal["skip", "stop", "clearqueue"]
VOTE_ACTIONS: tuple[VoteAction, ...] = ("skip", "stop", "clearqueue")
QUEUE_MAX = 200
VOLUME_DEFAULT = 100
VOLUME_MAX = 200
POSITION_MAX_SECONDS = 24 * 3600
BAR_CELLS = 14


@dataclass(frozen=True)
class Track:
    kind: TrackKind
    ref: str
    title: str
    requester_id: str
    duration_ms: int | None = None
    live: bool = False
    author: str = ""
    thumbnail: str | None = None

    @property
    def seekable(self) -> bool:
        return not self.live

    def same(self, other: Track) -> bool:
        return self.kind == other.kind and self.ref == other.ref


class PlaybackClock:
    def __init__(self, speed: float = 1.0) -> None:
        self.base_ms = 0
        self.frames = 0
        self.speed = speed
        self.paused = False

    @property
    def position_ms(self) -> int:
        return self.base_ms + round(self.frames * FRAME_MS * self.speed)

    def tick(self, frames: int = 1) -> None:
        if not self.paused and frames > 0:
            self.frames += frames

    def seek(self, position_ms: int) -> None:
        self.base_ms = max(0, position_ms)
        self.frames = 0

    def set_speed(self, speed: float) -> None:
        self.base_ms = self.position_ms
        self.frames = 0
        self.speed = speed

    def pause(self) -> None:
        self.paused = True

    def resume(self) -> None:
        self.paused = False

    def restart(self, position_ms: int = 0) -> None:
        self.seek(position_ms)
        self.paused = False


def vote_threshold(listeners: int) -> int:
    return max(1, math.ceil(max(0, listeners) / 2))


def parse_position(raw: str) -> int:
    text = raw.strip()
    parts = text.split(":")
    if not text or len(parts) > 3 or not all(part.isdigit() and len(part) <= 5 for part in parts):
        raise InvalidArgument("music.bad_position", value=raw)
    numbers = [int(part) for part in parts]
    if len(numbers) > 1 and any(value >= 60 for value in numbers[1:]):
        raise InvalidArgument("music.bad_position", value=raw)
    seconds = 0
    for value in numbers:
        seconds = seconds * 60 + value
    if seconds > POSITION_MAX_SECONDS:
        raise InvalidArgument("music.bad_position", value=raw)
    return seconds * 1000


def format_position(position_ms: int) -> str:
    total = max(0, position_ms) // 1000
    hours, rest = divmod(total, 3600)
    minutes, seconds = divmod(rest, 60)
    if hours:
        return f"{hours}:{minutes:02d}:{seconds:02d}"
    return f"{minutes}:{seconds:02d}"


def progress_bar(position_ms: int, duration_ms: int | None) -> str:
    if not duration_ms:
        return "▬" * (BAR_CELLS // 2) + "🔴" + "▬" * (BAR_CELLS // 2 - 1)
    ratio = min(1.0, max(0.0, position_ms / duration_ms))
    cursor = min(BAR_CELLS - 1, int(ratio * BAR_CELLS))
    return "▬" * cursor + "🔘" + "▬" * (BAR_CELLS - 1 - cursor)


def gain_of(volume: int) -> float:
    return max(0, min(VOLUME_MAX, volume)) / VOLUME_DEFAULT


def needs_encoder(volume: int, filter_name: str) -> bool:
    return filter_name != "aucun" or volume not in (0, VOLUME_DEFAULT)


def move_item(items: list[Track], source: int, target: int) -> Track:
    if not 1 <= source <= len(items) or not 1 <= target <= len(items):
        raise InvalidArgument("music.bad_index", size=len(items))
    track = items.pop(source - 1)
    items.insert(target - 1, track)
    return track


def remove_item(items: list[Track], index: int) -> Track:
    if not 1 <= index <= len(items):
        raise InvalidArgument("music.bad_index", size=len(items))
    return items.pop(index - 1)


class Votes:
    def __init__(self) -> None:
        self._token = -1
        self._voters: dict[VoteAction, set[str]] = {}

    def reset(self, token: int) -> None:
        self._token = token
        self._voters = {}

    def cast(self, token: int, action: VoteAction, user_id: str, listeners: set[str]) -> tuple[int, int]:
        if token != self._token:
            self.reset(token)
        voters = self._voters.setdefault(action, set())
        voters.add(user_id)
        voters.intersection_update(listeners)
        return len(voters), vote_threshold(len(listeners))

    def count(self, action: VoteAction) -> int:
        return len(self._voters.get(action, set()))
