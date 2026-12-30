from __future__ import annotations

import asyncio
import logging
import re
import urllib.error
import urllib.request
from collections.abc import Mapping, Sequence
from dataclasses import dataclass
from typing import Any, Literal, Protocol, cast

from rcord_bot import NotFoundError, RcordApiError, RcordBot
from rcord_bot.models import Role

AUDIT_REASON_MAX = 512
IMAGE_BYTES_MAX = 2 * 1024 * 1024
IMAGE_TIMEOUT = 5.0
INSTANCE_IMAGE_PATH = re.compile(r"^/api/v1/avatars/[A-Za-z0-9_.-]{1,200}$")
INSTANCE_ATTACHMENT_PATH = re.compile(r"^/api/v1/attachments/[0-9]{1,20}/download\?exp=[0-9]{1,20}&sig=[0-9a-f]{16,128}$")
ATTACHMENT_BYTES_MAX = 5 * 1024 * 1024
INVITE_CODE = re.compile(r"^[A-Za-z0-9_-]{1,64}$")
OverwriteKind = Literal["role", "member"]


@dataclass(frozen=True)
class MemberInfo:
    user_id: str
    name: str
    role_ids: tuple[str, ...]
    timed_out_until: int | None
    bot: bool
    avatar_url: str | None = None


@dataclass(frozen=True)
class MemberProfile:
    user_id: str
    username: str
    display_name: str
    nick: str | None
    avatar_url: str | None
    banner_url: str | None
    bot: bool
    role_ids: tuple[str, ...]
    timed_out_until: int | None


@dataclass(frozen=True)
class GuildInfo:
    guild_id: str
    name: str
    owner_id: str
    icon_url: str | None
    banner_url: str | None


@dataclass(frozen=True)
class BanInfo:
    user_id: str
    name: str
    reason: str | None


@dataclass(frozen=True)
class ChannelInfo:
    channel_id: str
    name: str
    kind: str
    parent_id: str | None
    generator: bool = False
    nsfw: bool = False


@dataclass(frozen=True)
class Overwrite:
    channel_id: str
    target_id: str
    kind: OverwriteKind
    allow: int
    deny: int


@dataclass(frozen=True)
class RosterEntry:
    user_id: str
    username: str
    display_name: str
    bot: bool
    avatar_url: str | None = None


@dataclass(frozen=True)
class AuditEntry:
    entry_id: str
    actor_id: str | None
    target_id: str | None
    action: str
    created_at: int


@dataclass(frozen=True)
class StoredMessage:
    author_id: str
    content: str


@dataclass(frozen=True)
class VoiceMember:
    user_id: str
    channel_id: str
    bot: bool
    active: bool
    deaf: bool = False


@dataclass(frozen=True)
class HistoryEmbed:
    title: str
    description: str
    fields: tuple[tuple[str, str], ...]


@dataclass(frozen=True)
class HistoryMessage:
    message_id: str
    author_id: str
    bot: bool
    content: str
    embeds: tuple[HistoryEmbed, ...] = ()
    attachments: tuple[str, ...] = ()
    edited: bool = False
    spoiler: bool = False
    veiled_files: tuple[str, ...] = ()


def _text(value: object) -> str:
    return value if isinstance(value, str) else ""


def history_message(raw: Mapping[str, object]) -> HistoryMessage:
    embeds: list[HistoryEmbed] = []
    listed = raw.get("embeds")
    for entry in cast("list[object]", listed) if isinstance(listed, list) else []:
        if not isinstance(entry, dict):
            continue
        embed = cast("dict[str, object]", entry)
        fields: list[tuple[str, str]] = []
        found = embed.get("fields")
        for field in cast("list[object]", found) if isinstance(found, list) else []:
            if isinstance(field, dict):
                pair = cast("dict[str, object]", field)
                fields.append((_text(pair.get("name")), _text(pair.get("value"))))
        embeds.append(HistoryEmbed(_text(embed.get("title")), _text(embed.get("description")), tuple(fields)))
    names: list[str] = []
    veiled: list[str] = []
    files = raw.get("attachments")
    for entry in cast("list[object]", files) if isinstance(files, list) else []:
        if isinstance(entry, dict):
            item = cast("dict[str, object]", entry)
            (veiled if item.get("spoiler") is True else names).append(_text(item.get("filename")) or "fichier")
    return HistoryMessage(
        _text(raw.get("id")),
        _text(raw.get("author_id")),
        bool(raw.get("author_bot")) or raw.get("app") is not None,
        _text(raw.get("content")),
        tuple(embeds),
        tuple(names),
        bool(raw.get("edited")),
        raw.get("spoiler") is True,
        tuple(veiled),
    )


def voice_member(state: Mapping[str, object]) -> VoiceMember | None:
    channel = state.get("channel_id")
    user = state.get("user_id")
    if not isinstance(channel, str) or not isinstance(user, str):
        return None
    silenced = any(bool(state.get(flag)) for flag in ("self_mute", "self_deaf", "server_mute", "server_deaf", "suppress"))
    listening = state.get("stage_role") == "listener"
    deaf = bool(state.get("self_deaf")) or bool(state.get("server_deaf"))
    return VoiceMember(user, channel, bool(state.get("bot")), not silenced and not listening, deaf)


class _NoRedirect(urllib.request.HTTPRedirectHandler):
    def redirect_request(self, req: urllib.request.Request, fp: Any, code: int, msg: str, headers: Any, newurl: str) -> urllib.request.Request | None:
        return None


def _read_image(url: str, limit: int = IMAGE_BYTES_MAX) -> bytes | None:
    opener = urllib.request.build_opener(_NoRedirect())
    request = urllib.request.Request(url, headers={"User-Agent": "nex-rcord", "Accept": "image/png,image/*"})
    try:
        with opener.open(request, timeout=IMAGE_TIMEOUT) as response:
            if response.status != 200:
                return None
            data: bytes = response.read(limit + 1)
    except (urllib.error.URLError, OSError, ValueError):
        return None
    return None if len(data) > limit else data


class GuildPort(Protocol):
    @property
    def bot_id(self) -> str: ...

    async def guild_name(self, guild_id: str) -> str: ...

    async def owner_id(self, guild_id: str) -> str: ...

    async def roles(self, guild_id: str) -> list[Role]: ...

    async def member(self, guild_id: str, user_id: str) -> MemberInfo | None: ...

    async def profile(self, guild_id: str, user_id: str) -> MemberProfile | None: ...

    async def guild_info(self, guild_id: str) -> GuildInfo: ...

    async def permissions(self, guild_id: str, user_id: str) -> int: ...

    async def channel_permissions(self, channel_id: str, user_id: str) -> int: ...

    async def channel_guild(self, channel_id: str) -> str | None: ...

    async def kick(self, guild_id: str, user_id: str, reason: str | None) -> None: ...

    async def ban(self, guild_id: str, user_id: str, reason: str | None, delete_seconds: int) -> None: ...

    async def unban(self, guild_id: str, user_id: str, reason: str | None) -> None: ...

    async def timeout(self, guild_id: str, user_id: str, seconds: int, reason: str | None) -> None: ...

    async def untimeout(self, guild_id: str, user_id: str, reason: str | None) -> None: ...

    async def bans(self, guild_id: str) -> list[BanInfo]: ...

    async def channels(self, guild_id: str) -> list[ChannelInfo]: ...

    async def ordinary_after(self, channel_id: str) -> int | None: ...

    async def overwrites(self, channel_id: str) -> list[Overwrite]: ...

    async def guild_overwrites(self, guild_id: str) -> list[Overwrite]: ...

    async def set_overwrite(self, channel_id: str, target_id: str, kind: OverwriteKind, allow: int, deny: int, reason: str | None) -> None: ...

    async def remove_overwrite(self, channel_id: str, target_id: str, kind: OverwriteKind, reason: str | None) -> None: ...

    async def add_role(self, guild_id: str, user_id: str, role_id: str, reason: str | None) -> None: ...

    async def remove_role(self, guild_id: str, user_id: str, role_id: str, reason: str | None) -> None: ...

    async def roster(self, guild_id: str) -> list[RosterEntry]: ...

    async def online_count(self, guild_id: str) -> int | None: ...

    async def activities(self, guild_id: str, user_id: str) -> tuple[tuple[str, str], ...]: ...

    async def member_role_map(self, guild_id: str) -> dict[str, tuple[str, ...]]: ...

    async def delete_message(self, channel_id: str, message_id: str, reason: str | None) -> None: ...

    async def bulk_delete(self, channel_id: str, message_ids: Sequence[str], reason: str | None) -> None: ...

    async def stored_message(self, channel_id: str, message_id: str) -> StoredMessage | None: ...

    async def audit_entries(self, guild_id: str, after: str | None, limit: int) -> list[AuditEntry]: ...

    async def latest_audit_id(self, guild_id: str) -> str | None: ...

    async def invite_guild(self, code: str) -> str | None: ...

    async def instance_image(self, path: str) -> bytes | None: ...

    async def instance_attachment(self, path: str) -> bytes | None: ...

    async def voice_members(self, guild_id: str) -> list[VoiceMember]: ...

    async def create_channel(self, guild_id: str, name: str, parent_id: str | None, reason: str | None) -> ChannelInfo: ...

    async def create_voice_channel(self, guild_id: str, name: str, parent_id: str | None, user_limit: int, reason: str | None) -> ChannelInfo: ...

    async def create_category(self, guild_id: str, name: str, reason: str | None) -> ChannelInfo: ...

    async def create_role(self, guild_id: str, name: str, color: int, hoist: bool, reason: str | None) -> Role: ...

    async def edit_channel(self, channel_id: str, *, name: str | None = None, user_limit: int | None = None, reason: str | None = None) -> None: ...

    async def move_member(self, guild_id: str, user_id: str, channel_id: str, reason: str | None) -> None: ...

    async def joined_at(self, guild_id: str, user_id: str) -> int | None: ...

    async def delete_channel(self, channel_id: str, reason: str | None) -> None: ...

    async def history(self, channel_id: str, limit: int) -> list[HistoryMessage]: ...


def audit_reason(reason: str | None) -> str | None:
    if reason is None or not reason.strip():
        return None
    cleaned = " ".join(reason.split())
    return cleaned if len(cleaned) <= AUDIT_REASON_MAX else cleaned[: AUDIT_REASON_MAX - 1] + chr(0x2026)


class BotGuilds:
    def __init__(self, bot: RcordBot) -> None:
        self._bot = bot
        self._log = logging.getLogger("nex.guilds")

    @property
    def bot_id(self) -> str:
        user = self._bot.user
        if user is None:
            raise RuntimeError("the bot identity is known after READY")
        return user["id"]

    async def guild_name(self, guild_id: str) -> str:
        return (await self._bot.cache.guild(guild_id))["name"]

    async def owner_id(self, guild_id: str) -> str:
        return (await self._bot.cache.guild(guild_id))["owner_id"]

    async def roles(self, guild_id: str) -> list[Role]:
        return await self._bot.cache.guild_roles(guild_id)

    async def member(self, guild_id: str, user_id: str) -> MemberInfo | None:
        try:
            detail = await self._bot.cache.member(guild_id, user_id)
        except NotFoundError:
            return None
        user = detail["user"]
        name = detail.get("nick") or user.get("display_name") or user["username"]
        return MemberInfo(user["id"], name, tuple(detail["role_ids"]), detail.get("timed_out_until"), bool(user.get("bot", False)), user.get("avatar_url"))

    async def profile(self, guild_id: str, user_id: str) -> MemberProfile | None:
        try:
            detail = await self._bot.api.member(guild_id, user_id)
        except NotFoundError:
            return None
        user = detail["user"]
        return MemberProfile(
            user["id"],
            user["username"],
            user.get("display_name") or user["username"],
            detail.get("nick"),
            user.get("avatar_url"),
            user.get("banner_url"),
            bool(user.get("bot", False)),
            tuple(detail["role_ids"]),
            detail.get("timed_out_until"),
        )

    async def guild_info(self, guild_id: str) -> GuildInfo:
        guild = await self._bot.cache.guild(guild_id)
        return GuildInfo(guild["id"], guild["name"], guild["owner_id"], guild.get("icon_url"), guild.get("banner_url"))

    async def permissions(self, guild_id: str, user_id: str) -> int:
        return await self._bot.cache.member_permissions(guild_id, user_id)

    async def channel_permissions(self, channel_id: str, user_id: str) -> int:
        return await self._bot.cache.member_channel_permissions(channel_id, user_id)

    async def channel_guild(self, channel_id: str) -> str | None:
        try:
            channel = await self._bot.cache.channel(channel_id)
        except NotFoundError:
            return None
        return channel["guild_id"]

    async def kick(self, guild_id: str, user_id: str, reason: str | None) -> None:
        await self._bot.kick(guild_id, user_id, audit_reason(reason))

    async def ban(self, guild_id: str, user_id: str, reason: str | None, delete_seconds: int) -> None:
        await self._bot.ban(guild_id, user_id, reason=audit_reason(reason), delete_message_seconds=delete_seconds or None)

    async def unban(self, guild_id: str, user_id: str, reason: str | None) -> None:
        await self._bot.unban(guild_id, user_id, reason=audit_reason(reason))

    async def timeout(self, guild_id: str, user_id: str, seconds: int, reason: str | None) -> None:
        await self._bot.timeout(guild_id, user_id, seconds, audit_reason(reason))

    async def untimeout(self, guild_id: str, user_id: str, reason: str | None) -> None:
        await self._bot.untimeout(guild_id, user_id, audit_reason(reason))

    async def bans(self, guild_id: str) -> list[BanInfo]:
        listed = await self._bot.api.bans(guild_id)
        return [BanInfo(entry["user"]["id"], entry["user"].get("display_name") or entry["user"]["username"], entry.get("reason")) for entry in listed]

    async def channels(self, guild_id: str) -> list[ChannelInfo]:
        listed = await self._bot.cache.guild_channels(guild_id)
        return [
            ChannelInfo(channel["id"], channel["name"], channel["kind"], channel.get("parent_id"), bool(channel.get("is_temp_voice_generator", False)), bool(channel.get("nsfw", False)))
            for channel in listed
        ]

    async def ordinary_after(self, channel_id: str) -> int | None:
        room = await self._bot.api.channel(channel_id)
        return None if room.get("nsfw", False) else int(room.get("adult_until", "0"))

    async def overwrites(self, channel_id: str) -> list[Overwrite]:
        listed = await self._bot.permission_overwrites(channel_id)
        return [Overwrite(channel_id, entry["id"], entry["type"], entry["allow"], entry["deny"]) for entry in listed]

    async def guild_overwrites(self, guild_id: str) -> list[Overwrite]:
        listed = await self._bot.api.guild_overwrites(guild_id)
        return [Overwrite(entry["channel_id"], entry["target_id"], entry["target_kind"], entry["allow"], entry["deny"]) for entry in listed]

    async def set_overwrite(self, channel_id: str, target_id: str, kind: OverwriteKind, allow: int, deny: int, reason: str | None) -> None:
        await self._bot.set_permissions(channel_id, target_id, allow=allow, deny=deny, type=kind, reason=audit_reason(reason))

    async def remove_overwrite(self, channel_id: str, target_id: str, kind: OverwriteKind, reason: str | None) -> None:
        await self._bot.remove_permissions(channel_id, target_id, type=kind, reason=audit_reason(reason))

    async def add_role(self, guild_id: str, user_id: str, role_id: str, reason: str | None) -> None:
        await self._bot.add_role(guild_id, user_id, role_id, reason=audit_reason(reason))

    async def remove_role(self, guild_id: str, user_id: str, role_id: str, reason: str | None) -> None:
        await self._bot.remove_role(guild_id, user_id, role_id, reason=audit_reason(reason))

    async def roster(self, guild_id: str) -> list[RosterEntry]:
        listed = await self._bot.api.members(guild_id)
        return [RosterEntry(user["id"], user["username"], user.get("display_name") or user["username"], bool(user.get("bot", False)), user.get("avatar_url")) for user in listed]

    async def online_count(self, guild_id: str) -> int | None:
        try:
            counts = await self._bot.api.guild_counts(guild_id)
        except RcordApiError as error:
            self._log.info("online members of %s not read: %s", guild_id, error)
            return None
        return max(0, int(counts["online_count"]))

    async def activities(self, guild_id: str, user_id: str) -> tuple[tuple[str, str], ...]:
        try:
            shared = await self._bot.api.member_activities(guild_id, user_id)
        except RcordApiError as error:
            self._log.info("activities of %s in %s not read: %s", user_id, guild_id, error)
            return ()
        return tuple((str(entry["kind"]), str(entry["name"])) for entry in shared["activities"])

    async def member_role_map(self, guild_id: str) -> dict[str, tuple[str, ...]]:
        listed = await self._bot.api.member_roles(guild_id)
        return {entry["user_id"]: tuple(entry["role_ids"]) for entry in listed}

    async def delete_message(self, channel_id: str, message_id: str, reason: str | None) -> None:
        await self._bot.api.delete_message(channel_id, message_id, reason=audit_reason(reason))

    async def bulk_delete(self, channel_id: str, message_ids: Sequence[str], reason: str | None) -> None:
        await self._bot.bulk_delete(channel_id, list(message_ids), reason=audit_reason(reason))

    async def stored_message(self, channel_id: str, message_id: str) -> StoredMessage | None:
        try:
            found = await self._bot.api.message(channel_id, message_id)
        except NotFoundError:
            return None
        return StoredMessage(found["author_id"], found.get("content", ""))

    async def audit_entries(self, guild_id: str, after: str | None, limit: int) -> list[AuditEntry]:
        page = await self._bot.api.audit_logs(guild_id, after=after, limit=limit)
        entries = [AuditEntry(entry["id"], entry.get("actor_id"), entry.get("target_id"), entry["action_type"], int(entry["created_at"])) for entry in page["entries"]]
        return sorted(entries, key=lambda entry: int(entry.entry_id))

    async def latest_audit_id(self, guild_id: str) -> str | None:
        page = await self._bot.api.audit_logs(guild_id, limit=1)
        return page["entries"][0]["id"] if page["entries"] else None

    async def invite_guild(self, code: str) -> str | None:
        if not INVITE_CODE.fullmatch(code):
            return None
        try:
            preview: object = await self._bot.rest.get(f"/invites/{code}", auth=False)
        except (NotFoundError, RcordApiError):
            return None
        if not isinstance(preview, dict):
            return None
        guild_id: object = cast("dict[str, Any]", preview).get("guild_id")
        return str(guild_id) if guild_id is not None else None

    async def instance_image(self, path: str) -> bytes | None:
        if not INSTANCE_IMAGE_PATH.fullmatch(path):
            return None
        return await asyncio.to_thread(_read_image, self._bot.rest.base_url + path)

    async def instance_attachment(self, path: str) -> bytes | None:
        if not INSTANCE_ATTACHMENT_PATH.fullmatch(path):
            return None
        return await asyncio.to_thread(_read_image, self._bot.rest.base_url + path, ATTACHMENT_BYTES_MAX)

    async def voice_members(self, guild_id: str) -> list[VoiceMember]:
        found: list[VoiceMember] = []
        for state in self._bot.cache.voice_states.values():
            if state.get("guild_id") != guild_id:
                continue
            member = voice_member(cast("Mapping[str, object]", state))
            if member is not None:
                found.append(member)
        return found

    async def create_channel(self, guild_id: str, name: str, parent_id: str | None, reason: str | None) -> ChannelInfo:
        created = await self._bot.create_channel(guild_id, name, "text", parent_id, reason=audit_reason(reason))
        return ChannelInfo(created["id"], created["name"], created["kind"], created.get("parent_id"))

    async def create_voice_channel(self, guild_id: str, name: str, parent_id: str | None, user_limit: int, reason: str | None) -> ChannelInfo:
        created = await self._bot.create_voice_channel(guild_id, name, parent_id=parent_id, user_limit=user_limit or None, reason=audit_reason(reason))
        return ChannelInfo(created["id"], created["name"], created["kind"], created.get("parent_id"))

    async def create_category(self, guild_id: str, name: str, reason: str | None) -> ChannelInfo:
        created = await self._bot.create_category(guild_id, name, reason=audit_reason(reason))
        return ChannelInfo(created["id"], created["name"], created["kind"], created.get("parent_id"))

    async def create_role(self, guild_id: str, name: str, color: int, hoist: bool, reason: str | None) -> Role:
        return await self._bot.api.create_role(guild_id, name=name, color=color, hoist=hoist, permissions=0, mentionable=False, reason=audit_reason(reason))

    async def edit_channel(self, channel_id: str, *, name: str | None = None, user_limit: int | None = None, reason: str | None = None) -> None:
        await self._bot.edit_channel(channel_id, name=name, user_limit=user_limit, reason=audit_reason(reason))

    async def move_member(self, guild_id: str, user_id: str, channel_id: str, reason: str | None) -> None:
        await self._bot.api.moderate_voice(guild_id, user_id, channel_id=channel_id, reason=audit_reason(reason))

    async def joined_at(self, guild_id: str, user_id: str) -> int | None:
        try:
            found: object = await self._bot.rest.get(f"/guilds/{guild_id}/members/{user_id}/joined")
        except NotFoundError:
            return None
        if not isinstance(found, dict):
            return None
        value: object = cast("dict[str, Any]", found).get("joined_at")
        return value if isinstance(value, int) and not isinstance(value, bool) else None

    async def delete_channel(self, channel_id: str, reason: str | None) -> None:
        await self._bot.delete_channel(channel_id, reason=audit_reason(reason))

    async def history(self, channel_id: str, limit: int) -> list[HistoryMessage]:
        collected: list[HistoryMessage] = []
        before: str | None = None
        while len(collected) < limit:
            page = await self._bot.api.messages(channel_id, before=before, limit=min(100, limit - len(collected)))
            if not page:
                break
            ordered = sorted(page, key=lambda entry: int(entry["id"]))
            collected = [history_message(cast("Mapping[str, object]", entry)) for entry in ordered] + collected
            before = ordered[0]["id"]
            if len(page) < 100:
                break
        return collected[-limit:]
