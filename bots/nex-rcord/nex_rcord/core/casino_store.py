from __future__ import annotations

import json
import secrets
import sqlite3
from collections.abc import Callable
from dataclasses import dataclass
from typing import TypeVar, cast

from .economy_store import Account, EcoSettings, EconomyStore
from .errors import InvalidArgument

T = TypeVar("T")


@dataclass(frozen=True)
class Game:
    guild_id: str
    game_id: str
    kind: str
    user_id: str
    opponent_id: str | None
    stake: int
    pot: int
    state: dict[str, object]
    version: int
    channel_id: str
    message_id: str | None
    created_at: int
    expires_at: int


@dataclass(frozen=True)
class Result:
    user_id: str
    wagered: int
    payout: int


@dataclass(frozen=True)
class Stats:
    played: int = 0
    won: int = 0
    wagered: int = 0
    returned: int = 0
    biggest: int = 0

    @property
    def net(self) -> int:
        return self.returned - self.wagered

    @property
    def ratio(self) -> int:
        return 0 if self.played == 0 else self.won * 10_000 // self.played


@dataclass(frozen=True)
class Instant:
    payout: int
    account: Account


class Stale(InvalidArgument):
    def __init__(self) -> None:
        super().__init__("casino.already_played")


def _game(row: sqlite3.Row) -> Game:
    loaded = json.loads(str(row["state"]))
    state = cast("dict[str, object]", loaded) if isinstance(loaded, dict) else {}
    return Game(
        str(row["guild_id"]),
        str(row["game_id"]),
        str(row["kind"]),
        str(row["user_id"]),
        cast("str | None", row["opponent_id"]),
        int(row["stake"]),
        int(row["pot"]),
        state,
        int(row["version"]),
        str(row["channel_id"]),
        cast("str | None", row["message_id"]),
        int(row["created_at"]),
        int(row["expires_at"]),
    )


def dump(state: dict[str, object]) -> str:
    return json.dumps(state, separators=(",", ":"), ensure_ascii=False)


class CasinoStore:
    def __init__(self, economy: EconomyStore) -> None:
        self.economy = economy
        self.db = economy.db

    def check_stake(self, settings: EcoSettings, stake: int) -> None:
        if not settings.casino_enabled:
            raise InvalidArgument("casino.disabled")
        if not settings.bet_min <= stake <= settings.bet_max:
            raise InvalidArgument("casino.stake_range", minimum=settings.bet_min, maximum=settings.bet_max)

    def _bet(self, guild_id: str, user_id: str, stake: int, kind: str, now: int) -> Account:
        account = self.economy.open_account(guild_id, user_id, now)
        account = self.economy.write(self.economy.debit(account, stake), now)
        self.economy.log(account, "casino_bet", -stake, now, detail=kind)
        return account

    def open(
        self,
        guild_id: str,
        user_id: str,
        kind: str,
        stake: int,
        state: dict[str, object],
        channel_id: str,
        now: int,
        expires_at: int,
        *,
        opponent_id: str | None = None,
    ) -> tuple[Game, Account]:
        settings = self.economy.settings(guild_id)
        with self.db.transaction():
            self.check_stake(settings, stake)
            if kind == "race" and self.race_running(guild_id, channel_id):
                raise InvalidArgument("casino.race_busy")
            if self.db.one("SELECT 1 FROM casino_games WHERE guild_id = ? AND user_id = ? AND kind = ?", (guild_id, user_id, kind)) is not None:
                raise InvalidArgument("casino.game_open")
            account = self._bet(guild_id, user_id, stake, kind, now)
            game_id = secrets.token_hex(5)
            self.db.execute(
                "INSERT INTO casino_games (guild_id, game_id, kind, user_id, opponent_id, stake, pot, state, channel_id, created_at, expires_at) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)",
                (guild_id, game_id, kind, user_id, opponent_id, stake, stake, dump(state), channel_id, now, expires_at),
            )
        found = self.game(guild_id, game_id)
        if found is None:
            raise RuntimeError("the game just opened is missing")
        return found, account

    def game(self, guild_id: str, game_id: str) -> Game | None:
        row = self.db.one("SELECT * FROM casino_games WHERE guild_id = ? AND game_id = ?", (guild_id, game_id))
        return None if row is None else _game(row)

    def live(self, guild_id: str, game_id: str, version: int) -> Game:
        found = self.game(guild_id, game_id)
        if found is None or found.version != version:
            raise Stale()
        return found

    def race_running(self, guild_id: str, channel_id: str) -> bool:
        return self.db.one("SELECT 1 FROM casino_games WHERE guild_id = ? AND channel_id = ? AND kind = 'race'", (guild_id, channel_id)) is not None

    def attach(self, guild_id: str, game_id: str, message_id: str) -> None:
        with self.db.transaction():
            self.db.execute("UPDATE casino_games SET message_id = ? WHERE guild_id = ? AND game_id = ?", (message_id, guild_id, game_id))

    def advance(self, game: Game, state: dict[str, object], now: int, expires_at: int, *, extra: int = 0) -> Game:
        with self.db.transaction():
            if extra:
                self._bet(game.guild_id, game.user_id, extra, game.kind, now)
            changed = self.db.execute(
                "UPDATE casino_games SET state = ?, version = version + 1, pot = pot + ?, expires_at = ? WHERE guild_id = ? AND game_id = ? AND version = ?",
                (dump(state), extra, expires_at, game.guild_id, game.game_id, game.version),
            ).rowcount
            if not changed:
                raise Stale()
        found = self.game(game.guild_id, game.game_id)
        if found is None:
            raise Stale()
        return found

    def settle(self, game: Game, results: list[Result], now: int) -> list[Account]:
        with self.db.transaction():
            claimed = self.db.execute("DELETE FROM casino_games WHERE guild_id = ? AND game_id = ? AND version = ?", (game.guild_id, game.game_id, game.version)).rowcount
            if not claimed:
                raise Stale()
            return [self._credit(game.guild_id, result, game.kind, now) for result in results]

    def _credit(self, guild_id: str, result: Result, kind: str, now: int) -> Account:
        account = self.economy.open_account(guild_id, result.user_id, now)
        paid = 0
        if result.payout > 0:
            account, paid = self.economy.credit(account, result.payout, clamp=True)
            self.economy.write(account, now)
            self.economy.log(account, "casino_win", paid, now, detail=kind)
        self.db.execute(
            "INSERT INTO casino_stats (guild_id, user_id, played, won, wagered, returned, biggest, updated_at) VALUES (?, ?, 1, ?, ?, ?, ?, ?)"
            " ON CONFLICT (guild_id, user_id) DO UPDATE SET played = played + 1, won = won + excluded.won, wagered = wagered + excluded.wagered,"
            " returned = returned + excluded.returned, biggest = MAX(biggest, excluded.biggest), updated_at = excluded.updated_at",
            (guild_id, result.user_id, int(paid > result.wagered), result.wagered, paid, max(0, paid - result.wagered), now),
        )
        return account

    def refund(self, game: Game, now: int) -> Account | None:
        with self.db.transaction():
            claimed = self.db.execute("DELETE FROM casino_games WHERE guild_id = ? AND game_id = ? AND version = ?", (game.guild_id, game.game_id, game.version)).rowcount
            if not claimed:
                return None
            account = self.economy.open_account(game.guild_id, game.user_id, now)
            account, paid = self.economy.credit(account, game.pot, clamp=True)
            self.economy.write(account, now)
            self.economy.log(account, "casino_refund", paid, now, detail=game.kind)
            return account

    def duel(self, game: Game, opponent_id: str, winner_of: Callable[[], str], now: int) -> tuple[str, list[Account]]:
        with self.db.transaction():
            current = self.live(game.guild_id, game.game_id, game.version)
            self._bet(game.guild_id, opponent_id, current.stake, current.kind, now)
            winner = winner_of()
            pot = current.stake * 2
            results = [Result(player, current.stake, pot if player == winner else 0) for player in (current.user_id, opponent_id)]
            return winner, self.settle(current, results, now)

    def instant(self, guild_id: str, user_id: str, stake: int, kind: str, play: Callable[[], tuple[int, T]], now: int) -> tuple[T, Instant]:
        settings = self.economy.settings(guild_id)
        with self.db.transaction():
            self.check_stake(settings, stake)
            self._bet(guild_id, user_id, stake, kind, now)
            payout, detail = play()
            account = self._credit(guild_id, Result(user_id, stake, payout), kind, now)
            return detail, Instant(payout, account)

    def stats(self, guild_id: str, user_id: str) -> Stats:
        row = self.db.one("SELECT * FROM casino_stats WHERE guild_id = ? AND user_id = ?", (guild_id, user_id))
        if row is None:
            return Stats()
        return Stats(int(row["played"]), int(row["won"]), int(row["wagered"]), int(row["returned"]), int(row["biggest"]))

    def due(self, now: int, limit: int) -> list[Game]:
        rows = self.db.all("SELECT * FROM casino_games WHERE expires_at <= ? ORDER BY expires_at LIMIT ?", (now, limit))
        return [_game(row) for row in rows]
