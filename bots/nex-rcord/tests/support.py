from __future__ import annotations

import asyncio
import dataclasses
import logging
import tempfile
from collections.abc import Iterable, Sequence
from pathlib import Path

from rcord_bot import ALL_PERMISSIONS, DmClosedError, ForbiddenError, NotFoundError, Permissions
from rcord_bot.builders import EmbedInput, RowInput
from rcord_bot.files import FileInput
from rcord_bot.models import DmMessage, Message, Role

from nex_rcord.core.access import Access
from nex_rcord.core.db import Database
from nex_rcord.core.guilds import AuditEntry, BanInfo, ChannelInfo, GuildInfo, HistoryMessage, MemberInfo, MemberProfile, Overwrite, OverwriteKind, RosterEntry, StoredMessage, VoiceMember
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
GENERAL = "2001"
PRIVATE = "2002"
VERIFY = "2003"
THREAD_PARENT = "2004"
CATEGORY = "2005"
NESTED = "2006"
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
        self.channel_guilds: dict[str, str] = {LOGS: GUILD, GENERAL: GUILD, PRIVATE: GUILD, VERIFY: GUILD, THREAD_PARENT: GUILD, CATEGORY: GUILD, NESTED: GUILD}
        self.channel_list: list[ChannelInfo] = [
            ChannelInfo(LOGS, "journal", "text", None),
            ChannelInfo(GENERAL, "general", "text", None),
            ChannelInfo(PRIVATE, "staff", "text", None),
            ChannelInfo(VERIFY, "verification", "text", None),
            ChannelInfo(THREAD_PARENT, "aide", "forum", None),
            ChannelInfo(CATEGORY, "communaute", "category", None),
            ChannelInfo(NESTED, "discussions", "text", CATEGORY),
        ]
        self.overwrite_map: dict[tuple[str, str], Overwrite] = {
            (PRIVATE, GUILD): Overwrite(PRIVATE, GUILD, "role", 0, Permissions.VIEW_CHANNEL),
            (LOGS, GUILD): Overwrite(LOGS, GUILD, "role", 0, Permissions.VIEW_CHANNEL),
        }
        self.channel_overrides: dict[tuple[str, str], int] = {}
        self.failing: set[str] = set()
        self.scripted: dict[str, list[Exception]] = {}
        self.audit: list[AuditEntry] = []
        self.invites: dict[str, str] = {}
        self.images: dict[str, bytes] = {}
        self.attachments: dict[str, bytes] = {}
        self.attachment_delay = 0.0
        self.voice: list[VoiceMember] = []
        self.online: int | None = 4
        self.shared_activities: dict[str, tuple[tuple[str, str], ...]] = {}
        self.stored: dict[tuple[str, str], StoredMessage] = {}
        self.deleted: list[tuple[str, str]] = []
        self.joined_at_map: dict[str, int] = {}
        self.user_limits: dict[str, int] = {}
        self.histories: dict[str, list[HistoryMessage]] = {}
        self.created: int = 0
        self.banners: dict[str, str] = {}
        self.adult_until: dict[str, int] = {}

    @property
    def bot_id(self) -> str:
        return BOT

    def adults_only(self, *channel_ids: str) -> None:
        self.channel_list = [dataclasses.replace(entry, nsfw=entry.channel_id in channel_ids) for entry in self.channel_list]

    async def ordinary_after(self, channel_id: str) -> int | None:
        room = next((entry for entry in self.channel_list if entry.channel_id == channel_id), None)
        return None if room is None or room.nsfw else self.adult_until.get(channel_id, 0)

    async def guild_name(self, guild_id: str) -> str:
        return "Café des modos"

    async def owner_id(self, guild_id: str) -> str:
        return OWNER

    async def roles(self, guild_id: str) -> list[Role]:
        return list(self.role_list)

    async def member(self, guild_id: str, user_id: str) -> MemberInfo | None:
        return self.members.get(user_id)

    async def profile(self, guild_id: str, user_id: str) -> MemberProfile | None:
        member = self.members.get(user_id)
        if member is None:
            return None
        username = member.name.lower()
        return MemberProfile(user_id, username, member.name, None, member.avatar_url, self.banners.get(user_id), member.bot, member.role_ids, member.timed_out_until)

    async def guild_info(self, guild_id: str) -> GuildInfo:
        return GuildInfo(guild_id, await self.guild_name(guild_id), await self.owner_id(guild_id), None, None)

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
        return self.channel_guilds.get(channel_id)

    def _check(self, action: str) -> None:
        queued = self.scripted.get(action)
        if queued:
            raise queued.pop(0)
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

    async def channels(self, guild_id: str) -> list[ChannelInfo]:
        self._check("channels")
        return list(self.channel_list)

    async def overwrites(self, channel_id: str) -> list[Overwrite]:
        return [entry for (channel, _), entry in self.overwrite_map.items() if channel == channel_id]

    async def guild_overwrites(self, guild_id: str) -> list[Overwrite]:
        return list(self.overwrite_map.values())

    async def set_overwrite(self, channel_id: str, target_id: str, kind: OverwriteKind, allow: int, deny: int, reason: str | None) -> None:
        self._check("set_overwrite")
        self.calls.append(("set_overwrite", channel_id, target_id, str(allow), str(deny)))
        self.overwrite_map[(channel_id, target_id)] = Overwrite(channel_id, target_id, kind, allow, deny)

    async def remove_overwrite(self, channel_id: str, target_id: str, kind: OverwriteKind, reason: str | None) -> None:
        self._check("remove_overwrite")
        self.calls.append(("remove_overwrite", channel_id, target_id))
        self.overwrite_map.pop((channel_id, target_id), None)

    async def _role_change_allowed(self, role_id: str, method: str) -> None:
        granted = await self.permissions(GUILD, BOT)
        wanted = next((entry["permissions"] for entry in self.role_list if entry["id"] == role_id), 0)
        if not granted & Permissions.MANAGE_GUILD or wanted & ~granted:
            raise ForbiddenError(403, 40003, "missing permission", method=method, path="/fake")

    async def add_role(self, guild_id: str, user_id: str, role_id: str, reason: str | None) -> None:
        self._check("add_role")
        self.calls.append(("add_role", user_id, role_id))
        await self._role_change_allowed(role_id, "PUT")
        member = self.members.get(user_id)
        if member is None:
            raise NotFoundError(404, 10007, "unknown member", method="PUT", path="/fake")
        if role_id not in member.role_ids:
            self.members[user_id] = dataclasses.replace(member, role_ids=(*member.role_ids, role_id))

    async def remove_role(self, guild_id: str, user_id: str, role_id: str, reason: str | None) -> None:
        self._check("remove_role")
        self.calls.append(("remove_role", user_id, role_id))
        await self._role_change_allowed(role_id, "DELETE")
        member = self.members.get(user_id)
        if member is None:
            raise NotFoundError(404, 10007, "unknown member", method="DELETE", path="/fake")
        self.members[user_id] = dataclasses.replace(member, role_ids=tuple(held for held in member.role_ids if held != role_id))

    async def roster(self, guild_id: str) -> list[RosterEntry]:
        return [RosterEntry(member.user_id, member.name, member.name, member.bot) for member in self.members.values()]

    async def online_count(self, guild_id: str) -> int | None:
        return self.online

    async def activities(self, guild_id: str, user_id: str) -> tuple[tuple[str, str], ...]:
        self.calls.append(("activities", guild_id, user_id))
        return self.shared_activities.get(user_id, ())

    async def member_role_map(self, guild_id: str) -> dict[str, tuple[str, ...]]:
        return {member.user_id: member.role_ids for member in self.members.values()}

    async def delete_message(self, channel_id: str, message_id: str, reason: str | None) -> None:
        self._check("delete_message")
        self.calls.append(("delete_message", channel_id, message_id))
        self.deleted.append((channel_id, message_id))

    async def bulk_delete(self, channel_id: str, message_ids: Sequence[str], reason: str | None) -> None:
        self._check("bulk_delete")
        for message_id in message_ids:
            self.deleted.append((channel_id, message_id))

    async def stored_message(self, channel_id: str, message_id: str) -> StoredMessage | None:
        return self.stored.get((channel_id, message_id))

    async def audit_entries(self, guild_id: str, after: str | None, limit: int) -> list[AuditEntry]:
        self._check("audit_entries")
        newer = [entry for entry in self.audit if after is None or int(entry.entry_id) > int(after)]
        return sorted(newer, key=lambda entry: int(entry.entry_id))[:limit]

    async def latest_audit_id(self, guild_id: str) -> str | None:
        return max((entry.entry_id for entry in self.audit), key=int, default=None)

    async def invite_guild(self, code: str) -> str | None:
        return self.invites.get(code)

    async def instance_image(self, path: str) -> bytes | None:
        return self.images.get(path)

    async def instance_attachment(self, path: str) -> bytes | None:
        if self.attachment_delay:
            await asyncio.sleep(self.attachment_delay)
        return self.attachments.get(path)

    async def voice_members(self, guild_id: str) -> list[VoiceMember]:
        return list(self.voice)

    async def create_channel(self, guild_id: str, name: str, parent_id: str | None, reason: str | None) -> ChannelInfo:
        self._check("create_channel")
        self.created += 1
        channel = ChannelInfo(str(2100 + self.created), name, "text", parent_id)
        self.channel_list.append(channel)
        self.channel_guilds[channel.channel_id] = guild_id
        self.calls.append(("create_channel", channel.channel_id, name, parent_id or ""))
        return channel

    async def create_voice_channel(self, guild_id: str, name: str, parent_id: str | None, user_limit: int, reason: str | None) -> ChannelInfo:
        self._check("create_voice_channel")
        self.created += 1
        channel = ChannelInfo(str(2100 + self.created), name, "voice", parent_id)
        self.channel_list.append(channel)
        self.channel_guilds[channel.channel_id] = guild_id
        self.user_limits[channel.channel_id] = user_limit
        self.calls.append(("create_voice_channel", channel.channel_id, name, parent_id or "", str(user_limit)))
        return channel

    async def create_category(self, guild_id: str, name: str, reason: str | None) -> ChannelInfo:
        self._check("create_category")
        self.created += 1
        channel = ChannelInfo(str(2100 + self.created), name, "category", None)
        self.channel_list.append(channel)
        self.channel_guilds[channel.channel_id] = guild_id
        self.calls.append(("create_category", channel.channel_id, name))
        return channel

    async def create_role(self, guild_id: str, name: str, color: int, hoist: bool, reason: str | None) -> Role:
        self._check("create_role")
        granted = await self.permissions(GUILD, BOT)
        if not granted & Permissions.MANAGE_GUILD:
            raise ForbiddenError(403, 40003, "missing permission", method="POST", path="/fake")
        if len(self.role_list) >= 250:
            raise ForbiddenError(403, 30005, "maximum number of roles reached", method="POST", path="/fake")
        self.created += 1
        created: Role = {"id": str(3100 + self.created), "guild_id": GUILD, "name": name, "permissions": 0, "position": 1, "color": color, "hoist": hoist}
        self.role_list.append(created)
        self.calls.append(("create_role", created["id"], name))
        return created

    async def edit_channel(self, channel_id: str, *, name: str | None = None, user_limit: int | None = None, reason: str | None = None) -> None:
        self._check("edit_channel")
        self.calls.append(("edit_channel", channel_id, name or "", "" if user_limit is None else str(user_limit)))
        if name is not None:
            self.channel_list = [dataclasses.replace(entry, name=name) if entry.channel_id == channel_id else entry for entry in self.channel_list]
        if user_limit is not None:
            self.user_limits[channel_id] = user_limit

    async def move_member(self, guild_id: str, user_id: str, channel_id: str, reason: str | None) -> None:
        self._check("move_member")
        self.calls.append(("move_member", user_id, channel_id))
        self.voice = [entry for entry in self.voice if entry.user_id != user_id]
        member = self.members.get(user_id)
        self.voice.append(VoiceMember(user_id, channel_id, member.bot if member else False, True))

    async def joined_at(self, guild_id: str, user_id: str) -> int | None:
        return self.joined_at_map.get(user_id) if user_id in self.members else None

    async def delete_channel(self, channel_id: str, reason: str | None) -> None:
        self._check("delete_channel")
        self.calls.append(("delete_channel", channel_id))
        self.channel_list = [entry for entry in self.channel_list if entry.channel_id != channel_id]
        self.channel_guilds.pop(channel_id, None)

    async def history(self, channel_id: str, limit: int) -> list[HistoryMessage]:
        self._check("history")
        return list(self.histories.get(channel_id, []))[-limit:]


@dataclasses.dataclass
class Post:
    message_id: str
    channel_id: str
    content: str
    embeds: list[EmbedInput]
    components: list[RowInput]
    files: list[FileInput]


class FakeSender:
    def __init__(self) -> None:
        self.sent: list[tuple[str, str, int]] = []
        self.posts: list[Post] = []
        self.edits: list[Post] = []
        self.dms: list[tuple[str, str]] = []
        self.rich_dms: list[Post] = []
        self.closed_dms: set[str] = set()
        self.timeline: list[str] = []
        self.gone: set[str] = set()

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
        embedded = list(embeds or [])
        self.sent.append((channel_id, content, len(embedded)))
        self.timeline.append(f"send:{channel_id}")
        message_id = str(9000 + len(self.sent))
        self.posts.append(Post(message_id, channel_id, content, embedded, list(components or []), list(files or [])))
        return {"id": message_id, "channel_id": channel_id, "author_id": BOT, "content": content}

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
        if message_id in self.gone:
            raise NotFoundError(404, 10008, "unknown message", method="PATCH", path="/fake")
        self.edits.append(Post(message_id, channel_id, content or "", list(embeds or []), list(components or []), list(files or [])))
        return {"id": message_id, "channel_id": channel_id, "author_id": BOT, "content": content or ""}

    async def send_dm(
        self,
        user: str,
        content: str = "",
        *,
        embeds: Iterable[EmbedInput] | None = None,
        components: Iterable[RowInput] | None = None,
        files: Sequence[FileInput] | None = None,
    ) -> DmMessage:
        self.timeline.append(f"dm:{user}")
        if user in self.closed_dms:
            raise DmClosedError(403, 40108, "direct messages closed", method="POST", path="/fake")
        self.dms.append((user, content))
        embedded = list(embeds or [])
        rows = list(components or [])
        if embedded or rows:
            self.rich_dms.append(Post(str(7000 + len(self.dms)), user, content, embedded, rows, list(files or [])))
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
