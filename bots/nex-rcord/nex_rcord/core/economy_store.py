from __future__ import annotations

import random
import sqlite3
from dataclasses import dataclass, replace
from typing import cast

from .economy import (
    AMOUNT_MAX,
    DAY,
    ROB_MIN_WALLET,
    WorkOutcome,
    chance,
    daily_bonus,
    fine_of,
    job_level,
    known_job,
    percent_of,
    rob_take,
    streak_after,
    wait_text,
    work_outcome,
)
from .errors import InvalidArgument
from .store import Store

ECO_COLUMNS: frozenset[str] = frozenset(
    {
        "enabled",
        "currency",
        "start_balance",
        "daily_amount",
        "streak_pct",
        "work_cooldown",
        "work_pct",
        "crime_cooldown",
        "crime_min",
        "crime_max",
        "crime_fail_pct",
        "fine_pct",
        "jail_minutes",
        "rob_cooldown",
        "rob_success_pct",
        "rob_max_pct",
        "pay_tax_pct",
        "pay_limit",
        "pay_min_age_days",
        "casino_enabled",
        "bet_min",
        "bet_max",
        "market_enabled",
        "market_tick_at",
        "market_event",
        "market_event_symbol",
        "market_event_at",
    }
)
HISTORY_RETENTION_DAYS = 90


@dataclass(frozen=True)
class EcoSettings:
    guild_id: str
    enabled: bool = False
    currency: str = "\U0001FA99"
    start_balance: int = 500
    daily_amount: int = 250
    streak_pct: int = 10
    work_cooldown: int = 3_600
    work_pct: int = 100
    crime_cooldown: int = 7_200
    crime_min: int = 300
    crime_max: int = 900
    crime_fail_pct: int = 50
    fine_pct: int = 15
    jail_minutes: int = 10
    rob_cooldown: int = 14_400
    rob_success_pct: int = 40
    rob_max_pct: int = 30
    pay_tax_pct: int = 0
    pay_limit: int = 0
    pay_min_age_days: int = 0
    casino_enabled: bool = True
    bet_min: int = 10
    bet_max: int = 100_000
    market_enabled: bool = True
    market_tick_at: int = 0
    market_event: str | None = None
    market_event_symbol: str | None = None
    market_event_at: int = 0


@dataclass(frozen=True)
class Account:
    guild_id: str
    user_id: str
    wallet: int = 0
    bank: int = 0
    job: str | None = None
    job_level: int = 1
    job_count: int = 0
    jailed_until: int = 0
    daily_at: int = 0
    daily_streak: int = 0
    work_at: int = 0
    crime_at: int = 0
    rob_at: int = 0
    exists: bool = False

    @property
    def total(self) -> int:
        return self.wallet + self.bank


@dataclass(frozen=True)
class Entry:
    entry_id: int
    user_id: str
    kind: str
    amount: int
    wallet: int
    bank: int
    other_id: str | None
    detail: str | None
    created_at: int


@dataclass(frozen=True)
class Daily:
    amount: int
    bonus: int
    streak: int
    account: Account


@dataclass(frozen=True)
class Work:
    outcome: WorkOutcome
    paid: int
    promoted: bool
    account: Account


@dataclass(frozen=True)
class Crime:
    success: bool
    amount: int
    account: Account


@dataclass(frozen=True)
class Robbery:
    success: bool
    amount: int
    account: Account
    victim: Account


@dataclass(frozen=True)
class Payment:
    sent: int
    received: int
    tax: int
    sender: Account
    recipient: Account


class Waiting(InvalidArgument):
    def __init__(self, key: str, until: int, now: int) -> None:
        super().__init__(key, time=wait_text(until - now))
        self.seconds = max(1, until - now)


def _settings(guild_id: str, row: sqlite3.Row | None) -> EcoSettings:
    if row is None:
        return EcoSettings(guild_id)
    return EcoSettings(
        guild_id,
        bool(row["enabled"]),
        str(row["currency"]),
        int(row["start_balance"]),
        int(row["daily_amount"]),
        int(row["streak_pct"]),
        int(row["work_cooldown"]),
        int(row["work_pct"]),
        int(row["crime_cooldown"]),
        int(row["crime_min"]),
        int(row["crime_max"]),
        int(row["crime_fail_pct"]),
        int(row["fine_pct"]),
        int(row["jail_minutes"]),
        int(row["rob_cooldown"]),
        int(row["rob_success_pct"]),
        int(row["rob_max_pct"]),
        int(row["pay_tax_pct"]),
        int(row["pay_limit"]),
        int(row["pay_min_age_days"]),
        bool(row["casino_enabled"]),
        int(row["bet_min"]),
        int(row["bet_max"]),
        bool(row["market_enabled"]),
        int(row["market_tick_at"]),
        cast("str | None", row["market_event"]),
        cast("str | None", row["market_event_symbol"]),
        int(row["market_event_at"]),
    )


def _account(guild_id: str, user_id: str, row: sqlite3.Row | None) -> Account:
    if row is None:
        return Account(guild_id, user_id)
    return Account(
        guild_id,
        user_id,
        int(row["wallet"]),
        int(row["bank"]),
        cast("str | None", row["job"]),
        int(row["job_level"]),
        int(row["job_count"]),
        int(row["jailed_until"]),
        int(row["daily_at"]),
        int(row["daily_streak"]),
        int(row["work_at"]),
        int(row["crime_at"]),
        int(row["rob_at"]),
        True,
    )


def _stored(value: object) -> object:
    return int(value) if isinstance(value, bool) else value


class EconomyStore:
    def __init__(self, store: Store) -> None:
        self.store = store
        self.db = store.db

    def settings(self, guild_id: str) -> EcoSettings:
        return _settings(guild_id, self.db.one("SELECT * FROM eco_settings WHERE guild_id = ?", (guild_id,)))

    def ensure_settings(self, guild_id: str) -> None:
        self.store.ensure_guild(guild_id)
        self.db.execute("INSERT INTO eco_settings (guild_id, updated_at) VALUES (?, ?) ON CONFLICT (guild_id) DO NOTHING", (guild_id, self.store.now()))

    def update(self, guild_id: str, **values: object) -> EcoSettings:
        unknown = set(values) - ECO_COLUMNS
        if unknown:
            raise ValueError(f"unknown eco_settings columns: {', '.join(sorted(unknown))}")
        columns = sorted(values)
        stored = [_stored(values[column]) for column in columns]
        assignments = "".join(f"{column} = ?, " for column in columns)
        with self.db.transaction():
            self.ensure_settings(guild_id)
            self.db.execute(f"UPDATE eco_settings SET {assignments}updated_at = ? WHERE guild_id = ?", (*stored, self.store.now(), guild_id))
        return self.settings(guild_id)

    def enabled_guilds(self) -> list[str]:
        rows = self.db.all("SELECT e.guild_id FROM eco_settings e JOIN guild_settings g ON g.guild_id = e.guild_id WHERE e.enabled = 1 AND g.left_at IS NULL ORDER BY e.guild_id")
        return [str(row["guild_id"]) for row in rows]

    def account(self, guild_id: str, user_id: str) -> Account:
        return _account(guild_id, user_id, self.db.one("SELECT * FROM eco_accounts WHERE guild_id = ? AND user_id = ?", (guild_id, user_id)))

    def accounts(self, guild_id: str) -> list[Account]:
        rows = self.db.all("SELECT * FROM eco_accounts WHERE guild_id = ?", (guild_id,))
        return [_account(guild_id, str(row["user_id"]), row) for row in rows]

    def open_account(self, guild_id: str, user_id: str, now: int) -> Account:
        found = self.db.one("SELECT * FROM eco_accounts WHERE guild_id = ? AND user_id = ?", (guild_id, user_id))
        if found is not None:
            return _account(guild_id, user_id, found)
        self.ensure_settings(guild_id)
        start = self.settings(guild_id).start_balance
        self.db.execute("INSERT INTO eco_accounts (guild_id, user_id, wallet, created_at, updated_at) VALUES (?, ?, ?, ?, ?)", (guild_id, user_id, start, now, now))
        opened = Account(guild_id, user_id, wallet=start, exists=True)
        if start > 0:
            self.log(opened, "start", start, now)
        return opened

    def write(self, account: Account, now: int) -> Account:
        self.db.execute(
            "UPDATE eco_accounts SET wallet = ?, bank = ?, job = ?, job_level = ?, job_count = ?, jailed_until = ?, daily_at = ?, daily_streak = ?,"
            " work_at = ?, crime_at = ?, rob_at = ?, updated_at = ? WHERE guild_id = ? AND user_id = ?",
            (
                account.wallet,
                account.bank,
                account.job,
                account.job_level,
                account.job_count,
                account.jailed_until,
                account.daily_at,
                account.daily_streak,
                account.work_at,
                account.crime_at,
                account.rob_at,
                now,
                account.guild_id,
                account.user_id,
            ),
        )
        return account

    def log(self, account: Account, kind: str, amount: int, now: int, *, other: str | None = None, detail: str | None = None) -> None:
        self.db.execute(
            "INSERT INTO eco_transactions (guild_id, user_id, kind, amount, wallet, bank, other_id, detail, created_at) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?)",
            (account.guild_id, account.user_id, kind, amount, account.wallet, account.bank, other, None if detail is None else detail[:200], now),
        )

    def debit(self, account: Account, amount: int) -> Account:
        if amount <= 0:
            raise InvalidArgument("economy.amount_positive")
        if account.wallet < amount:
            raise InvalidArgument("economy.not_enough", missing=amount - account.wallet)
        return replace(account, wallet=account.wallet - amount)

    def credit(self, account: Account, amount: int, *, clamp: bool) -> tuple[Account, int]:
        if amount < 0:
            raise ValueError("a credit is never negative")
        room = AMOUNT_MAX - account.wallet
        if amount > room and not clamp:
            raise InvalidArgument("economy.wallet_full")
        applied = min(amount, room)
        return replace(account, wallet=account.wallet + applied), applied

    def move(self, guild_id: str, user_id: str, kind: str, amount: int, now: int, *, clamp: bool = True, other: str | None = None, detail: str | None = None) -> tuple[Account, int]:
        with self.db.transaction():
            account = self.open_account(guild_id, user_id, now)
            if amount >= 0:
                account, applied = self.credit(account, amount, clamp=clamp)
            else:
                account = self.debit(account, -amount)
                applied = amount
            self.write(account, now)
            if applied:
                self.log(account, kind, applied, now, other=other, detail=detail)
            return account, applied

    def deposit(self, guild_id: str, user_id: str, amount: int | None, now: int) -> tuple[int, Account]:
        with self.db.transaction():
            account = self.open_account(guild_id, user_id, now)
            wanted = account.wallet if amount is None else amount
            room = AMOUNT_MAX - account.bank
            if wanted <= 0:
                raise InvalidArgument("economy.nothing_to_deposit")
            if wanted > account.wallet:
                raise InvalidArgument("economy.not_enough", missing=wanted - account.wallet)
            if wanted > room:
                raise InvalidArgument("economy.bank_full")
            account = self.write(replace(account, wallet=account.wallet - wanted, bank=account.bank + wanted), now)
            self.log(account, "deposit", -wanted, now)
            return wanted, account

    def withdraw(self, guild_id: str, user_id: str, amount: int | None, now: int) -> tuple[int, Account]:
        with self.db.transaction():
            account = self.open_account(guild_id, user_id, now)
            wanted = account.bank if amount is None else amount
            if wanted <= 0:
                raise InvalidArgument("economy.nothing_to_withdraw")
            if wanted > account.bank:
                raise InvalidArgument("economy.bank_not_enough", missing=wanted - account.bank)
            if account.wallet + wanted > AMOUNT_MAX:
                raise InvalidArgument("economy.wallet_full")
            account = self.write(replace(account, wallet=account.wallet + wanted, bank=account.bank - wanted), now)
            self.log(account, "withdraw", wanted, now)
            return wanted, account

    def daily(self, guild_id: str, user_id: str, now: int) -> Daily:
        settings = self.settings(guild_id)
        with self.db.transaction():
            account = self.open_account(guild_id, user_id, now)
            if account.daily_at and now - account.daily_at < DAY:
                raise Waiting("economy.daily_wait", account.daily_at + DAY, now)
            streak = streak_after(account.daily_at, account.daily_streak, now)
            bonus = daily_bonus(settings.daily_amount, streak, settings.streak_pct)
            account, paid = self.credit(account, settings.daily_amount + bonus, clamp=True)
            account = self.write(replace(account, daily_at=now, daily_streak=streak), now)
            self.log(account, "daily", paid, now, detail=f"streak:{streak}")
            return Daily(settings.daily_amount, bonus, streak, account)

    def free(self, account: Account, now: int) -> None:
        if account.jailed_until > now:
            raise Waiting("economy.jailed", account.jailed_until, now)

    def choose_job(self, guild_id: str, user_id: str, job: str, now: int) -> tuple[Account, bool]:
        known_job(job)
        with self.db.transaction():
            account = self.open_account(guild_id, user_id, now)
            if account.job == job:
                raise InvalidArgument("economy.job_same")
            lost = account.job is not None and account.job_count > 0
            account = self.write(replace(account, job=job, job_level=1, job_count=0), now)
            return account, lost

    def work(self, guild_id: str, user_id: str, now: int, rng: random.Random) -> Work:
        settings = self.settings(guild_id)
        with self.db.transaction():
            account = self.open_account(guild_id, user_id, now)
            if account.job is None:
                raise InvalidArgument("economy.job_none")
            self.free(account, now)
            if account.work_at and now - account.work_at < settings.work_cooldown:
                raise Waiting("economy.work_wait", account.work_at + settings.work_cooldown, now)
            before = account.job_level
            outcome = work_outcome(known_job(account.job), before, settings.work_pct, rng)
            count = account.job_count + 1
            level = job_level(count)
            account, paid = self.credit(account, outcome.total, clamp=True)
            account = self.write(replace(account, job_count=count, job_level=level, work_at=now), now)
            self.log(account, "work", paid, now, detail=f"{outcome.job}:{outcome.event}")
            return Work(outcome, paid, level > before, account)

    def crime(self, guild_id: str, user_id: str, now: int, rng: random.Random) -> Crime:
        settings = self.settings(guild_id)
        with self.db.transaction():
            account = self.open_account(guild_id, user_id, now)
            self.free(account, now)
            if account.crime_at and now - account.crime_at < settings.crime_cooldown:
                raise Waiting("economy.crime_wait", account.crime_at + settings.crime_cooldown, now)
            account = replace(account, crime_at=now)
            if chance(rng, settings.crime_fail_pct):
                fine = fine_of(account.wallet, settings.fine_pct)
                account = replace(account, wallet=account.wallet - fine, jailed_until=now + settings.jail_minutes * 60 if settings.jail_minutes else account.jailed_until)
                self.write(account, now)
                self.log(account, "crime_fine", -fine, now)
                return Crime(False, fine, account)
            account, paid = self.credit(account, rng.randint(settings.crime_min, settings.crime_max), clamp=True)
            self.write(account, now)
            self.log(account, "crime", paid, now)
            return Crime(True, paid, account)

    def rob(self, guild_id: str, user_id: str, victim_id: str, now: int, rng: random.Random) -> Robbery:
        if user_id == victim_id:
            raise InvalidArgument("economy.rob_self")
        settings = self.settings(guild_id)
        with self.db.transaction():
            account = self.open_account(guild_id, user_id, now)
            self.free(account, now)
            if account.rob_at and now - account.rob_at < settings.rob_cooldown:
                raise Waiting("economy.rob_wait", account.rob_at + settings.rob_cooldown, now)
            victim = self.open_account(guild_id, victim_id, now)
            if victim.wallet < ROB_MIN_WALLET:
                raise InvalidArgument("economy.rob_poor", minimum=ROB_MIN_WALLET)
            account = replace(account, rob_at=now)
            if chance(rng, settings.rob_success_pct):
                taken = min(victim.wallet, rob_take(victim.wallet, settings.rob_max_pct, rng))
                victim = replace(victim, wallet=victim.wallet - taken)
                account, taken = self.credit(account, taken, clamp=True)
                self.write(victim, now)
                self.write(account, now)
                self.log(account, "rob", taken, now, other=victim_id)
                self.log(victim, "robbed", -taken, now, other=user_id)
                return Robbery(True, taken, account, victim)
            fine = fine_of(account.wallet, settings.fine_pct)
            account = replace(account, wallet=account.wallet - fine, jailed_until=now + settings.jail_minutes * 60 if settings.jail_minutes else account.jailed_until)
            self.write(account, now)
            self.log(account, "rob_fine", -fine, now, other=victim_id)
            return Robbery(False, fine, account, victim)

    def sent_since(self, guild_id: str, user_id: str, since: int) -> int:
        row = self.db.one(
            "SELECT COALESCE(SUM(-amount), 0) AS total FROM eco_transactions WHERE guild_id = ? AND user_id = ? AND kind = 'pay_sent' AND created_at > ?",
            (guild_id, user_id, since),
        )
        return 0 if row is None else int(row["total"])

    def pay(self, guild_id: str, sender_id: str, recipient_id: str, amount: int, now: int) -> Payment:
        if sender_id == recipient_id:
            raise InvalidArgument("economy.pay_self")
        if not 0 < amount <= AMOUNT_MAX:
            raise InvalidArgument("economy.amount_positive")
        settings = self.settings(guild_id)
        with self.db.transaction():
            sender = self.open_account(guild_id, sender_id, now)
            if settings.pay_limit:
                used = self.sent_since(guild_id, sender_id, now - DAY)
                if used + amount > settings.pay_limit:
                    raise InvalidArgument("economy.pay_limit", left=max(0, settings.pay_limit - used))
            sender = self.debit(sender, amount)
            tax = percent_of(amount, settings.pay_tax_pct)
            received = amount - tax
            recipient = self.open_account(guild_id, recipient_id, now)
            recipient, _ = self.credit(recipient, received, clamp=False)
            self.write(sender, now)
            self.write(recipient, now)
            self.log(sender, "pay_sent", -amount, now, other=recipient_id, detail=f"tax:{tax}")
            if received:
                self.log(recipient, "pay_received", received, now, other=sender_id)
            return Payment(amount, received, tax, sender, recipient)

    def jail(self, guild_id: str, user_id: str, until: int, now: int) -> Account:
        with self.db.transaction():
            account = self.open_account(guild_id, user_id, now)
            return self.write(replace(account, jailed_until=max(account.jailed_until, until)), now)

    def history(self, guild_id: str, user_id: str, offset: int, limit: int) -> tuple[list[Entry], int]:
        count = self.db.one("SELECT COUNT(*) AS total FROM eco_transactions WHERE guild_id = ? AND user_id = ?", (guild_id, user_id))
        rows = self.db.all(
            "SELECT * FROM eco_transactions WHERE guild_id = ? AND user_id = ? ORDER BY id DESC LIMIT ? OFFSET ?",
            (guild_id, user_id, limit, max(0, offset)),
        )
        entries = [
            Entry(
                int(row["id"]),
                str(row["user_id"]),
                str(row["kind"]),
                int(row["amount"]),
                int(row["wallet"]),
                int(row["bank"]),
                cast("str | None", row["other_id"]),
                cast("str | None", row["detail"]),
                int(row["created_at"]),
            )
            for row in rows
        ]
        return entries, 0 if count is None else int(count["total"])

    def prune_history(self, now: int, days: int = HISTORY_RETENTION_DAYS) -> int:
        return self.db.execute("DELETE FROM eco_transactions WHERE created_at < ?", (now - days * DAY,)).rowcount

