from __future__ import annotations

import random
import re
import sqlite3
import unicodedata
from dataclasses import dataclass, replace
from typing import cast

from .economy_store import Account, EconomyStore
from .errors import InvalidArgument

ITEMS_MAX = 50
STOCK_MAX = 1_000_000
HELD_MAX = 1_000_000
NAME_MAX = 50
CATEGORY_MAX = 30
DESCRIPTION_MAX = 200
DEFAULT_CATEGORY = "divers"
ROLE_KINDS = frozenset({"role", "temp_role"})
CONSUMABLE_KINDS = frozenset({"xp", "money", "jail"})
INVENTORY_KINDS = frozenset({"item", "xp", "money", "jail"})
NUMBER_TEXT = re.compile(r"^#?(\d{1,6})$")


def name_key(text: str) -> str:
    folded = unicodedata.normalize("NFKD", text.strip().casefold())
    plain = "".join(char for char in folded if not unicodedata.combining(char))
    return re.sub(r"\s+", " ", plain)


@dataclass(frozen=True)
class Item:
    guild_id: str
    number: int
    name: str
    description: str | None
    category: str
    kind: str
    price: int
    stock: int | None
    role_id: str | None
    duration_secs: int | None
    value_min: int | None
    value_max: int | None
    enabled: bool
    sold: int

    @property
    def sold_out(self) -> bool:
        return self.stock is not None and self.stock <= 0


@dataclass(frozen=True)
class Draft:
    name: str
    category: str
    kind: str
    price: int
    description: str | None = None
    stock: int | None = None
    role_id: str | None = None
    duration_secs: int | None = None
    value_min: int | None = None
    value_max: int | None = None


@dataclass(frozen=True)
class Purchase:
    item: Item
    account: Account
    previous_expiry: int | None
    expires_at: int | None


@dataclass(frozen=True)
class Holding:
    item: Item
    quantity: int


@dataclass(frozen=True)
class TempRole:
    guild_id: str
    user_id: str
    role_id: str
    expires_at: int
    attempts: int


def _item(row: sqlite3.Row) -> Item:
    return Item(
        str(row["guild_id"]),
        int(row["number"]),
        str(row["name"]),
        cast("str | None", row["description"]),
        str(row["category"]),
        str(row["kind"]),
        int(row["price"]),
        cast("int | None", row["stock"]),
        cast("str | None", row["role_id"]),
        cast("int | None", row["duration_secs"]),
        cast("int | None", row["value_min"]),
        cast("int | None", row["value_max"]),
        bool(row["enabled"]),
        int(row["sold"]),
    )


def _temp(row: sqlite3.Row) -> TempRole:
    return TempRole(str(row["guild_id"]), str(row["user_id"]), str(row["role_id"]), int(row["expires_at"]), int(row["attempts"]))


def check_draft(draft: Draft) -> Draft:
    name = " ".join(draft.name.split())
    category = " ".join(draft.category.split()).lower() or DEFAULT_CATEGORY
    if not 1 <= len(name) <= NAME_MAX or NUMBER_TEXT.match(name):
        raise InvalidArgument("shop.name_invalid", maximum=NAME_MAX)
    if len(category) > CATEGORY_MAX:
        raise InvalidArgument("shop.category_invalid", maximum=CATEGORY_MAX)
    description = None if not draft.description else " ".join(draft.description.split())[:DESCRIPTION_MAX]
    if draft.kind in ROLE_KINDS and draft.role_id is None:
        raise InvalidArgument("shop.role_needed")
    if draft.kind == "temp_role" and draft.duration_secs is None:
        raise InvalidArgument("shop.duration_needed")
    if draft.kind in {"xp", "money"} and (draft.value_min is None or draft.value_max is None):
        raise InvalidArgument("shop.value_needed")
    if draft.stock is not None and not 0 <= draft.stock <= STOCK_MAX:
        raise InvalidArgument("shop.stock_invalid", maximum=STOCK_MAX)
    return replace(
        draft,
        name=name,
        category=category,
        description=description,
        role_id=draft.role_id if draft.kind in ROLE_KINDS else None,
        duration_secs=draft.duration_secs if draft.kind == "temp_role" else None,
        value_min=draft.value_min if draft.kind in {"xp", "money"} else None,
        value_max=draft.value_max if draft.kind in {"xp", "money"} else None,
    )


class ShopStore:
    def __init__(self, economy: EconomyStore) -> None:
        self.economy = economy
        self.db = economy.db

    def items(self, guild_id: str, *, category: str | None = None, enabled_only: bool = True) -> list[Item]:
        clauses = ["guild_id = ?"]
        params: list[object] = [guild_id]
        if category is not None:
            clauses.append("category = ?")
            params.append(category)
        if enabled_only:
            clauses.append("enabled = 1")
        rows = self.db.all(f"SELECT * FROM shop_items WHERE {' AND '.join(clauses)} ORDER BY category, price, number", tuple(params))
        return [_item(row) for row in rows]

    def categories(self, guild_id: str, *, enabled_only: bool = True) -> list[str]:
        rows = self.db.all(f"SELECT DISTINCT category FROM shop_items WHERE guild_id = ?{' AND enabled = 1' if enabled_only else ''} ORDER BY category", (guild_id,))
        return [str(row["category"]) for row in rows]

    def item(self, guild_id: str, number: int) -> Item | None:
        row = self.db.one("SELECT * FROM shop_items WHERE guild_id = ? AND number = ?", (guild_id, number))
        return None if row is None else _item(row)

    def find(self, guild_id: str, text: str) -> Item:
        raw = text.strip()
        numbered = NUMBER_TEXT.match(raw)
        row = None
        if numbered is not None:
            row = self.db.one("SELECT * FROM shop_items WHERE guild_id = ? AND number = ?", (guild_id, int(numbered.group(1))))
        if row is None:
            row = self.db.one("SELECT * FROM shop_items WHERE guild_id = ? AND name_key = ?", (guild_id, name_key(raw)))
        if row is None:
            raise InvalidArgument("shop.item_unknown", item=raw[:NAME_MAX])
        return _item(row)

    def add(self, guild_id: str, draft: Draft, now: int) -> Item:
        checked = check_draft(draft)
        with self.db.transaction():
            self.economy.ensure_settings(guild_id)
            count = self.db.one("SELECT COUNT(*) AS total, COALESCE(MAX(number), 0) AS top FROM shop_items WHERE guild_id = ?", (guild_id,))
            total = 0 if count is None else int(count["total"])
            top = 0 if count is None else int(count["top"])
            if total >= ITEMS_MAX:
                raise InvalidArgument("shop.items_full", maximum=ITEMS_MAX)
            if self.db.one("SELECT 1 FROM shop_items WHERE guild_id = ? AND name_key = ?", (guild_id, name_key(checked.name))) is not None:
                raise InvalidArgument("shop.name_taken", item=checked.name)
            number = top + 1
            self.db.execute(
                "INSERT INTO shop_items (guild_id, number, name, name_key, description, category, kind, price, stock, role_id, duration_secs, value_min, value_max, created_at, updated_at)"
                " VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)",
                (
                    guild_id,
                    number,
                    checked.name,
                    name_key(checked.name),
                    checked.description,
                    checked.category,
                    checked.kind,
                    checked.price,
                    checked.stock,
                    checked.role_id,
                    checked.duration_secs,
                    checked.value_min,
                    checked.value_max,
                    now,
                    now,
                ),
            )
        found = self.item(guild_id, number)
        if found is None:
            raise RuntimeError("the item just added is missing")
        return found

    def set_enabled(self, guild_id: str, number: int, enabled: bool, now: int) -> Item:
        return self._change(guild_id, number, "enabled = ?", int(enabled), now)

    def restock(self, guild_id: str, number: int, stock: int | None, now: int) -> Item:
        if stock is not None and not 0 <= stock <= STOCK_MAX:
            raise InvalidArgument("shop.stock_invalid", maximum=STOCK_MAX)
        return self._change(guild_id, number, "stock = ?", stock, now)

    def reprice(self, guild_id: str, number: int, price: int, now: int) -> Item:
        return self._change(guild_id, number, "price = ?", price, now)

    def _change(self, guild_id: str, number: int, assignment: str, value: object, now: int) -> Item:
        with self.db.transaction():
            changed = self.db.execute(f"UPDATE shop_items SET {assignment}, updated_at = ? WHERE guild_id = ? AND number = ?", (value, now, guild_id, number)).rowcount
        found = self.item(guild_id, number) if changed else None
        if found is None:
            raise InvalidArgument("shop.item_unknown", item=f"#{number}")
        return found

    def remove(self, guild_id: str, number: int) -> bool:
        with self.db.transaction():
            return self.db.execute("DELETE FROM shop_items WHERE guild_id = ? AND number = ?", (guild_id, number)).rowcount > 0

    def buy(self, guild_id: str, user_id: str, number: int, now: int) -> Purchase:
        with self.db.transaction():
            row = self.db.one("SELECT * FROM shop_items WHERE guild_id = ? AND number = ?", (guild_id, number))
            if row is None or not bool(row["enabled"]):
                raise InvalidArgument("shop.item_unknown", item=f"#{number}")
            item = _item(row)
            if item.sold_out:
                raise InvalidArgument("shop.sold_out", item=item.name)
            account = self.economy.open_account(guild_id, user_id, now)
            if item.kind in INVENTORY_KINDS:
                held = self.held(guild_id, user_id, number)
                if held >= HELD_MAX:
                    raise InvalidArgument("shop.inventory_full", item=item.name)
            account = self.economy.write(self.economy.debit(account, item.price), now)
            if item.stock is not None:
                taken = self.db.execute("UPDATE shop_items SET stock = stock - 1, sold = sold + 1 WHERE guild_id = ? AND number = ? AND stock > 0", (guild_id, number)).rowcount
                if not taken:
                    raise InvalidArgument("shop.sold_out", item=item.name)
            else:
                self.db.execute("UPDATE shop_items SET sold = sold + 1 WHERE guild_id = ? AND number = ?", (guild_id, number))
            self.economy.log(account, "shop_buy", -item.price, now, detail=f"#{number} {item.name}")
            previous: int | None = None
            expires: int | None = None
            if item.kind in INVENTORY_KINDS:
                self.db.execute(
                    "INSERT INTO shop_inventory (guild_id, user_id, number, quantity, updated_at) VALUES (?, ?, ?, 1, ?)"
                    " ON CONFLICT (guild_id, user_id, number) DO UPDATE SET quantity = quantity + 1, updated_at = excluded.updated_at",
                    (guild_id, user_id, number, now),
                )
            elif item.kind == "temp_role" and item.role_id is not None and item.duration_secs is not None:
                previous, expires = self._extend(guild_id, user_id, item.role_id, item.duration_secs, now)
            return Purchase(item, account, previous, expires)

    def refund(self, purchase: Purchase, now: int) -> Account:
        item = purchase.item
        guild_id, user_id = item.guild_id, purchase.account.user_id
        with self.db.transaction():
            account = self.economy.open_account(guild_id, user_id, now)
            account, applied = self.economy.credit(account, item.price, clamp=True)
            self.economy.write(account, now)
            self.economy.log(account, "shop_refund", applied, now, detail=f"#{item.number} {item.name}")
            if item.stock is not None:
                self.db.execute("UPDATE shop_items SET stock = MIN(stock + 1, ?), sold = MAX(sold - 1, 0) WHERE guild_id = ? AND number = ?", (STOCK_MAX, guild_id, item.number))
            else:
                self.db.execute("UPDATE shop_items SET sold = MAX(sold - 1, 0) WHERE guild_id = ? AND number = ?", (guild_id, item.number))
            if item.kind == "temp_role" and item.role_id is not None:
                if purchase.previous_expiry is None:
                    self.db.execute("DELETE FROM temp_roles WHERE guild_id = ? AND user_id = ? AND role_id = ?", (guild_id, user_id, item.role_id))
                else:
                    self.db.execute(
                        "UPDATE temp_roles SET expires_at = ? WHERE guild_id = ? AND user_id = ? AND role_id = ?",
                        (purchase.previous_expiry, guild_id, user_id, item.role_id),
                    )
            return account

    def held(self, guild_id: str, user_id: str, number: int) -> int:
        row = self.db.one("SELECT quantity FROM shop_inventory WHERE guild_id = ? AND user_id = ? AND number = ?", (guild_id, user_id, number))
        return 0 if row is None else int(row["quantity"])

    def inventory(self, guild_id: str, user_id: str) -> list[Holding]:
        rows = self.db.all(
            "SELECT i.*, v.quantity AS held FROM shop_inventory v JOIN shop_items i ON i.guild_id = v.guild_id AND i.number = v.number"
            " WHERE v.guild_id = ? AND v.user_id = ? ORDER BY i.category, i.name",
            (guild_id, user_id),
        )
        return [Holding(_item(row), int(row["held"])) for row in rows]

    def take(self, guild_id: str, user_id: str, number: int, now: int) -> Item:
        with self.db.transaction():
            item = self.item(guild_id, number)
            if item is None or self.held(guild_id, user_id, number) <= 0:
                raise InvalidArgument("shop.not_owned", item=f"#{number}" if item is None else item.name)
            if item.kind not in CONSUMABLE_KINDS:
                raise InvalidArgument("shop.not_usable", item=item.name)
            emptied = self.db.execute("DELETE FROM shop_inventory WHERE guild_id = ? AND user_id = ? AND number = ? AND quantity <= 1", (guild_id, user_id, number)).rowcount
            if not emptied:
                self.db.execute("UPDATE shop_inventory SET quantity = quantity - 1, updated_at = ? WHERE guild_id = ? AND user_id = ? AND number = ?", (now, guild_id, user_id, number))
            return item

    def use_money(self, guild_id: str, user_id: str, number: int, now: int, rng: random.Random) -> tuple[Item, int, Account]:
        with self.db.transaction():
            item = self.item(guild_id, number)
            if item is None or item.kind != "money" or item.value_min is None or item.value_max is None:
                raise InvalidArgument("shop.not_usable", item=f"#{number}" if item is None else item.name)
            self.take(guild_id, user_id, number, now)
            amount = rng.randint(item.value_min, item.value_max)
            account, applied = self.economy.move(guild_id, user_id, "item_money", amount, now, detail=f"#{number} {item.name}")
            return item, applied, account

    def use_jail(self, guild_id: str, user_id: str, number: int, now: int) -> tuple[Item, Account]:
        with self.db.transaction():
            item = self.item(guild_id, number)
            if item is None or item.kind != "jail":
                raise InvalidArgument("shop.not_usable", item=f"#{number}" if item is None else item.name)
            account = self.economy.open_account(guild_id, user_id, now)
            if account.jailed_until <= now:
                raise InvalidArgument("shop.not_jailed")
            self.take(guild_id, user_id, number, now)
            return item, self.economy.write(replace(account, jailed_until=0), now)

    def _extend(self, guild_id: str, user_id: str, role_id: str, duration: int, now: int) -> tuple[int | None, int]:
        row = self.db.one("SELECT expires_at FROM temp_roles WHERE guild_id = ? AND user_id = ? AND role_id = ?", (guild_id, user_id, role_id))
        previous = None if row is None else int(row["expires_at"])
        expires = max(now, previous or now) + duration
        self.db.execute(
            "INSERT INTO temp_roles (guild_id, user_id, role_id, expires_at) VALUES (?, ?, ?, ?)"
            " ON CONFLICT (guild_id, user_id, role_id) DO UPDATE SET expires_at = excluded.expires_at, attempts = 0, next_attempt_at = 0",
            (guild_id, user_id, role_id, expires),
        )
        return previous, expires

    def temp_role(self, guild_id: str, user_id: str, role_id: str) -> TempRole | None:
        row = self.db.one("SELECT * FROM temp_roles WHERE guild_id = ? AND user_id = ? AND role_id = ?", (guild_id, user_id, role_id))
        return None if row is None else _temp(row)

    def temp_roles_of(self, guild_id: str, user_id: str) -> list[TempRole]:
        rows = self.db.all("SELECT * FROM temp_roles WHERE guild_id = ? AND user_id = ? ORDER BY expires_at", (guild_id, user_id))
        return [_temp(row) for row in rows]

    def due_temp_roles(self, now: int, limit: int) -> list[TempRole]:
        rows = self.db.all(
            "SELECT t.* FROM temp_roles t JOIN guild_settings g ON g.guild_id = t.guild_id"
            " WHERE t.expires_at <= ? AND t.next_attempt_at <= ? AND g.left_at IS NULL ORDER BY t.expires_at LIMIT ?",
            (now, now, limit),
        )
        return [_temp(row) for row in rows]

    def drop_temp_role(self, entry: TempRole) -> bool:
        with self.db.transaction():
            return (
                self.db.execute(
                    "DELETE FROM temp_roles WHERE guild_id = ? AND user_id = ? AND role_id = ? AND expires_at = ?",
                    (entry.guild_id, entry.user_id, entry.role_id, entry.expires_at),
                ).rowcount
                > 0
            )

    def defer_temp_role(self, entry: TempRole, wait: int, now: int) -> None:
        with self.db.transaction():
            self.db.execute(
                "UPDATE temp_roles SET attempts = attempts + 1, next_attempt_at = ? WHERE guild_id = ? AND user_id = ? AND role_id = ?",
                (now + wait, entry.guild_id, entry.user_id, entry.role_id),
            )
