from __future__ import annotations

import logging
import tempfile
from collections.abc import Iterable, Sequence
from pathlib import Path

from rcord_bot import ALL_PERMISSIONS, DmClosedError, NotFoundError, Permissions
from rcord_bot.builders import EmbedInput, RowInput
from rcord_bot.files import FileInput
from rcord_bot.models import DmMessage, Message, Role

from nex_rcord.core.access import Access
from nex_rcord.core.db import Database
from nex_rcord.core.guilds import BanInfo, MemberInfo
from nex_rcord.core.i18n import Catalog
from nex_rcord.core.outbox import Outbox
from nex_rcord.core.sanctions import Sanctions
from nex_rcord.core.store import Store

GUILD = "1000"
OWNER = "1001"
BOT = "1002"
MODERATOR = "1003"
MEMBER = "1004"
OTHER = "1005"
CHIEF = "1006"
LOGS = "2000"
MOD_ROLE = "3001"
CHIEF_ROLE = "3002"
BOT_ROLE = "3003"
HELPER_ROLE = "3004"


class Clock:
    def __init__(self, now: float = 1_800_000_000.0) -> None:
        self.now = now

    def __call__(self) -> float:
        return self.now

    def advance(self, seconds: float) -> None:
        self.now += seconds


def role(identifier: str, name: str, position: int, permissions: int = 0) -> Role:
    return {"id": identifier, "guild_id": GUILD, "name": name, "permissions": permissions, "position": position}


class FakeGuilds:
    def __init__(self) -> None:
        self.role_list: list[Role] = [
            role(GUILD, "@everyone", 0, Permissions.VIEW_CHANNEL | Permissions.SEND_MESSAGES),
            role(HELPER_ROLE, "Aide", 1),
            role(MOD_ROLE, "Modérateurs", 2, Permissions.MODERATE_MEMBERS | Permissions.KICK_MEMBERS),
            role(BOT_ROLE, "Nex", 5, Permissions.MODERATE_MEMBERS | Permissions.KICK_MEMBERS | Permissions.BAN_MEMBERS | Permissions.MANAGE_MESSAGES),
            role(CHIEF_ROLE, "Chefs", 8, Permissions.ADMINISTRATOR),
        ]
        self.members: dict[str, MemberInfo] = {
            OWNER: MemberInfo(OWNER, "Patronne", (), None, False),
            BOT: MemberInfo(BOT, "Nex", (BOT_ROLE,), None, True),
            MODERATOR: MemberInfo(MODERATOR, "Modo", (MOD_ROLE,), None, False),
            MEMBER: MemberInfo(MEMBER, "Camille", (), None, False),
            OTHER: MemberInfo(OTHER, "Dominique", (HELPER_ROLE,), None, False),
            CHIEF: MemberInfo(CHIEF, "Cheffe", (CHIEF_ROLE,), None, False),
        }
        self.calls: list[tuple[str, ...]] = []
        self.banned: dict[str, str | None] = {}
        self.channels: dict[str, str] = {LOGS: GUILD}
        self.channel_overrides: dict[tuple[str, str], int] = {}
        self.failing: set[str] = set()

    @property
    def bot_id(self) -> str:
        return BOT

    async def guild_name(self, guild_id: str) -> str:
        return "Café des modos"

    async def owner_id(self, guild_id: str) -> str:
        return OWNER

    async def roles(self, guild_id: str) -> list[Role]:
        return list(self.role_list)

    async def member(self, guild_id: str, user_id: str) -> MemberInfo | None:
        return self.members.get(user_id)

    async def permissions(self, guild_id: str, user_id: str) -> int:
        if user_id == OWNER:
            return ALL_PERMISSIONS
        member = self.members.get(user_id)
        held = {GUILD, *(member.role_ids if member else ())}
        granted = 0
        for entry in self.role_list:
            if entry["id"] in held:
                granted |= entry["permissions"]
        return ALL_PERMISSIONS if granted & Permissions.ADMINISTRATOR else granted

    async def channel_permissions(self, channel_id: str, user_id: str) -> int:
        return self.channel_overrides.get((channel_id, user_id), await self.permissions(GUILD, user_id))

    async def channel_guild(self, channel_id: str) -> str | None:
        return self.channels.get(channel_id)

    def _check(self, action: str) -> None:
        if action in self.failing:
            raise NotFoundError(404, 10013, f"{action} refused by the fake", method="PUT", path="/fake")

    async def kick(self, guild_id: str, user_id: str, reason: str | None) -> None:
        self._check("kick")
        self.calls.append(("kick", user_id, reason or ""))
        self.members.pop(user_id, None)

    async def ban(self, guild_id: str, user_id: str, reason: str | None, delete_seconds: int) -> None:
        self._check("ban")
        self.calls.append(("ban", user_id, reason or "", str(delete_seconds)))
        self.banned[user_id] = reason
        self.members.pop(user_id, None)

    async def unban(self, guild_id: str, user_id: str, reason: str | None) -> None:
        if user_id not in self.banned:
            raise NotFoundError(404, 10026, "unknown ban", method="DELETE", path="/fake")
        self._check("unban")
        self.calls.append(("unban", user_id, reason or ""))
        del self.banned[user_id]

    async def timeout(self, guild_id: str, user_id: str, seconds: int, reason: str | None) -> None:
        self._check("timeout")
        self.calls.append(("timeout", user_id, str(seconds), reason or ""))

    async def untimeout(self, guild_id: str, user_id: str, reason: str | None) -> None:
        self.calls.append(("untimeout", user_id, reason or ""))

    async def bans(self, guild_id: str) -> list[BanInfo]:
        return [BanInfo(user_id, f"banni-{user_id}", reason) for user_id, reason in self.banned.items()]


class FakeSender:
    def __init__(self) -> None:
        self.sent: list[tuple[str, str, int]] = []
        self.dms: list[tuple[str, str]] = []
        self.closed_dms: set[str] = set()
        self.timeline: list[str] = []

    async def send_message(
        self,
        channel_id: str,
        content: str = "",
        *,
        embeds: Iterable[EmbedInput] | None = None,
        components: Iterable[RowInput] | None = None,
        reply_to: str | None = None,
        silent: bool = False,
        files: Sequence[FileInput] | None = None,
    ) -> Message:
        self.sent.append((channel_id, content, len(list(embeds or []))))
        self.timeline.append(f"send:{channel_id}")
        return {"id": str(9000 + len(self.sent)), "channel_id": channel_id, "author_id": BOT, "content": content}

    async def edit_message(
        self,
        channel_id: str,
        message_id: str,
        content: str | None = None,
        *,
        embeds: Iterable[EmbedInput] | None = None,
        components: Iterable[RowInput] | None = None,
        files: Sequence[FileInput] | None = None,
        attachments: Sequence[str] | None = None,
    ) -> Message:
        return {"id": message_id, "channel_id": channel_id, "author_id": BOT, "content": content or ""}

    async def send_dm(self, user: str, content: str) -> DmMessage:
        self.timeline.append(f"dm:{user}")
        if user in self.closed_dms:
            raise DmClosedError(403, 40108, "direct messages closed", method="POST", path="/fake")
        self.dms.append((user, content))
        return {"id": str(7000 + len(self.dms)), "dm_id": "1", "author_id": BOT, "content": content}


class TimelineGuilds(FakeGuilds):
    def __init__(self, sender: FakeSender) -> None:
        super().__init__()
        self._sender = sender

    async def kick(self, guild_id: str, user_id: str, reason: str | None) -> None:
        self._sender.timeline.append(f"kick:{user_id}")
        await super().kick(guild_id, user_id, reason)


def quiet_logger() -> logging.Logger:
    logger = logging.getLogger("nex.test")
    logger.disabled = True
    return logger


class World:
    def __init__(self, folder: Path | None = None, clock: Clock | None = None) -> None:
        self._temp: tempfile.TemporaryDirectory[str] | None = None
        if folder is None:
            self._temp = tempfile.TemporaryDirectory()
            folder = Path(self._temp.name)
        self.folder = folder
        self.clock = clock or Clock()
        self.catalog = Catalog.load()
        self.sender = FakeSender()
        self.guilds = TimelineGuilds(self.sender)
        self.open()

    def open(self) -> None:
        self.db = Database(self.folder / "nex.db", self.folder / "backups", clock=self.clock, logger=quiet_logger())
        self.db.open()
        self.store = Store(self.db, self.clock)
        self.access = Access(self.guilds, self.store)
        self.outbox = Outbox(self.sender)
        self.sanctions = Sanctions(self.store, self.access, self.outbox, self.catalog, clock=self.clock, logger=quiet_logger())

    def reopen(self) -> None:
        self.db.close()
        self.open()

    def close(self) -> None:
        self.db.close()
        if self._temp is not None:
            self._temp.cleanup()
