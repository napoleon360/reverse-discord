from __future__ import annotations

import sqlite3
from dataclasses import dataclass
from typing import cast

from .errors import InvalidArgument
from .music import TRACK_KINDS, VOLUME_DEFAULT, VOLUME_MAX, TrackKind
from .store import Store

IDLE_DEFAULT = 180
IDLE_MIN = 30
IDLE_MAX = 3600
PLAYLISTS_MAX = 10
PLAYLIST_TRACKS_MAX = 100
LIKES_MAX = 200
NAME_MAX = 32
TITLE_MAX = 100
REF_MAX = 512
MUSIC_COLUMNS = frozenset({"volume", "dj_role_id", "idle_secs"})


@dataclass(frozen=True)
class MusicSettings:
    guild_id: str
    volume: int = VOLUME_DEFAULT
    dj_role_id: str | None = None
    idle_secs: int = IDLE_DEFAULT


@dataclass(frozen=True)
class SavedTrack:
    kind: TrackKind
    ref: str
    title: str


@dataclass(frozen=True)
class Playlist:
    playlist_id: int
    name: str
    tracks: tuple[SavedTrack, ...]


def name_key(name: str) -> str:
    return " ".join(name.split()).casefold()


def clean_name(name: str) -> str:
    cleaned = " ".join(name.split())
    if not 1 <= len(cleaned) <= NAME_MAX:
        raise InvalidArgument("music.bad_playlist_name", maximum=NAME_MAX)
    return cleaned


def _track(row: sqlite3.Row) -> SavedTrack:
    kind = str(row["kind"])
    return SavedTrack(kind if kind in TRACK_KINDS else "station", str(row["ref"]), str(row["title"]))


def _checked(track: SavedTrack) -> SavedTrack:
    if track.kind not in TRACK_KINDS or not 1 <= len(track.ref) <= REF_MAX:
        raise InvalidArgument("music.bad_track")
    title = track.title.strip()[:TITLE_MAX] or track.ref[:TITLE_MAX]
    return SavedTrack(track.kind, track.ref, title)


class MusicStore:
    def __init__(self, store: Store) -> None:
        self.store = store
        self.db = store.db

    def settings(self, guild_id: str) -> MusicSettings:
        row = self.db.one("SELECT * FROM music_settings WHERE guild_id = ?", (guild_id,))
        if row is None:
            return MusicSettings(guild_id)
        return MusicSettings(guild_id, int(row["volume"]), cast("str | None", row["dj_role_id"]), int(row["idle_secs"]))

    def update(self, guild_id: str, **values: object) -> MusicSettings:
        unknown = set(values) - MUSIC_COLUMNS
        if unknown:
            raise ValueError(f"unknown music_settings columns: {', '.join(sorted(unknown))}")
        volume = values.get("volume")
        if isinstance(volume, int) and not 0 <= volume <= VOLUME_MAX:
            raise InvalidArgument("music.bad_volume", maximum=VOLUME_MAX)
        idle = values.get("idle_secs")
        if isinstance(idle, int) and not IDLE_MIN <= idle <= IDLE_MAX:
            raise InvalidArgument("music.bad_idle", minimum=IDLE_MIN, maximum=IDLE_MAX // 60)
        columns = sorted(values)
        assignments = "".join(f"{column} = ?, " for column in columns)
        with self.db.transaction():
            self.store.ensure_guild(guild_id)
            self.db.execute("INSERT INTO music_settings (guild_id, updated_at) VALUES (?, ?) ON CONFLICT (guild_id) DO NOTHING", (guild_id, self.store.now()))
            self.db.execute(f"UPDATE music_settings SET {assignments}updated_at = ? WHERE guild_id = ?", (*[values[column] for column in columns], self.store.now(), guild_id))
        return self.settings(guild_id)

    def playlists(self, guild_id: str, user_id: str) -> list[Playlist]:
        rows = self.db.all("SELECT playlist_id, name FROM music_playlists WHERE guild_id = ? AND user_id = ? ORDER BY name_key", (guild_id, user_id))
        return [Playlist(int(row["playlist_id"]), str(row["name"]), self._tracks(int(row["playlist_id"]))) for row in rows]

    def _tracks(self, playlist_id: int) -> tuple[SavedTrack, ...]:
        return tuple(_track(row) for row in self.db.all("SELECT kind, ref, title FROM music_tracks WHERE playlist_id = ? ORDER BY position", (playlist_id,)))

    def playlist(self, guild_id: str, user_id: str, name: str) -> Playlist | None:
        row = self.db.one("SELECT playlist_id, name FROM music_playlists WHERE guild_id = ? AND user_id = ? AND name_key = ?", (guild_id, user_id, name_key(name)))
        if row is None:
            return None
        return Playlist(int(row["playlist_id"]), str(row["name"]), self._tracks(int(row["playlist_id"])))

    def playlist_by_id(self, guild_id: str, user_id: str, playlist_id: int) -> Playlist | None:
        row = self.db.one("SELECT playlist_id, name FROM music_playlists WHERE guild_id = ? AND user_id = ? AND playlist_id = ?", (guild_id, user_id, playlist_id))
        if row is None:
            return None
        return Playlist(int(row["playlist_id"]), str(row["name"]), self._tracks(int(row["playlist_id"])))

    def create_playlist(self, guild_id: str, user_id: str, name: str) -> Playlist:
        cleaned = clean_name(name)
        with self.db.transaction():
            self.store.ensure_guild(guild_id)
            row = self.db.one("SELECT COUNT(*) AS total FROM music_playlists WHERE guild_id = ? AND user_id = ?", (guild_id, user_id))
            if row is not None and int(row["total"]) >= PLAYLISTS_MAX:
                raise InvalidArgument("music.playlists_full", maximum=PLAYLISTS_MAX)
            try:
                cursor = self.db.execute(
                    "INSERT INTO music_playlists (guild_id, user_id, name, name_key, created_at) VALUES (?, ?, ?, ?, ?)",
                    (guild_id, user_id, cleaned, name_key(cleaned), self.store.now()),
                )
            except sqlite3.IntegrityError as error:
                raise InvalidArgument("music.playlist_exists", name=cleaned) from error
        return Playlist(int(cursor.lastrowid or 0), cleaned, ())

    def delete_playlist(self, guild_id: str, user_id: str, playlist_id: int) -> bool:
        cursor = self.db.execute("DELETE FROM music_playlists WHERE guild_id = ? AND user_id = ? AND playlist_id = ?", (guild_id, user_id, playlist_id))
        return cursor.rowcount > 0

    def add_tracks(self, guild_id: str, user_id: str, playlist_id: int, tracks: list[SavedTrack]) -> int:
        checked = [_checked(track) for track in tracks]
        with self.db.transaction():
            if self.playlist_by_id(guild_id, user_id, playlist_id) is None:
                raise InvalidArgument("music.unknown_playlist")
            row = self.db.one("SELECT COUNT(*) AS total FROM music_tracks WHERE playlist_id = ?", (playlist_id,))
            count = 0 if row is None else int(row["total"])
            if count + len(checked) > PLAYLIST_TRACKS_MAX:
                raise InvalidArgument("music.playlist_full", maximum=PLAYLIST_TRACKS_MAX)
            now = self.store.now()
            for offset, track in enumerate(checked):
                self.db.execute(
                    "INSERT INTO music_tracks (guild_id, playlist_id, position, kind, ref, title, added_at) VALUES (?, ?, ?, ?, ?, ?, ?)",
                    (guild_id, playlist_id, count + offset, track.kind, track.ref, track.title, now),
                )
        return count + len(checked)

    def remove_track(self, guild_id: str, user_id: str, playlist_id: int, index: int) -> SavedTrack:
        with self.db.transaction():
            playlist = self.playlist_by_id(guild_id, user_id, playlist_id)
            if playlist is None:
                raise InvalidArgument("music.unknown_playlist")
            if not 1 <= index <= len(playlist.tracks):
                raise InvalidArgument("music.bad_index", size=len(playlist.tracks))
            kept = list(playlist.tracks)
            removed = kept.pop(index - 1)
            self.db.execute("DELETE FROM music_tracks WHERE playlist_id = ?", (playlist_id,))
            now = self.store.now()
            for position, track in enumerate(kept):
                self.db.execute(
                    "INSERT INTO music_tracks (guild_id, playlist_id, position, kind, ref, title, added_at) VALUES (?, ?, ?, ?, ?, ?, ?)",
                    (guild_id, playlist_id, position, track.kind, track.ref, track.title, now),
                )
        return removed

    def likes(self, guild_id: str, user_id: str) -> list[SavedTrack]:
        rows = self.db.all("SELECT kind, ref, title FROM music_likes WHERE guild_id = ? AND user_id = ? ORDER BY liked_at DESC, title", (guild_id, user_id))
        return [_track(row) for row in rows]

    def is_liked(self, guild_id: str, user_id: str, kind: str, ref: str) -> bool:
        return self.db.one("SELECT 1 FROM music_likes WHERE guild_id = ? AND user_id = ? AND kind = ? AND ref = ?", (guild_id, user_id, kind, ref)) is not None

    def toggle_like(self, guild_id: str, user_id: str, track: SavedTrack) -> bool:
        checked = _checked(track)
        with self.db.transaction():
            removed = self.db.execute("DELETE FROM music_likes WHERE guild_id = ? AND user_id = ? AND kind = ? AND ref = ?", (guild_id, user_id, checked.kind, checked.ref))
            if removed.rowcount > 0:
                return False
            row = self.db.one("SELECT COUNT(*) AS total FROM music_likes WHERE guild_id = ? AND user_id = ?", (guild_id, user_id))
            if row is not None and int(row["total"]) >= LIKES_MAX:
                raise InvalidArgument("music.likes_full", maximum=LIKES_MAX)
            self.store.ensure_guild(guild_id)
            self.db.execute(
                "INSERT INTO music_likes (guild_id, user_id, kind, ref, title, liked_at) VALUES (?, ?, ?, ?, ?, ?)",
                (guild_id, user_id, checked.kind, checked.ref, checked.title, self.store.now()),
            )
        return True
