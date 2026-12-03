from __future__ import annotations

from dataclasses import dataclass
from typing import Protocol

from rcord_bot import NotFoundError, RcordBot
from rcord_bot.models import Role

AUDIT_REASON_MAX = 512


@dataclass(frozen=True)
class MemberInfo:
    user_id: str
    name: str
    role_ids: tuple[str, ...]
    timed_out_until: int | None
    bot: bool
    avatar_url: str | None = None


@dataclass(frozen=True)
class BanInfo:
    user_id: str
    name: str
    reason: str | None


class GuildPort(Protocol):
    @property
    def bot_id(self) -> str: ...

    async def guild_name(self, guild_id: str) -> str: ...

    async def owner_id(self, guild_id: str) -> str: ...

    async def roles(self, guild_id: str) -> list[Role]: ...

    async def member(self, guild_id: str, user_id: str) -> MemberInfo | None: ...

    async def permissions(self, guild_id: str, user_id: str) -> int: ...

    async def channel_permissions(self, channel_id: str, user_id: str) -> int: ...

    async def channel_guild(self, channel_id: str) -> str | None: ...

    async def kick(self, guild_id: str, user_id: str, reason: str | None) -> None: ...

    async def ban(self, guild_id: str, user_id: str, reason: str | None, delete_seconds: int) -> None: ...

    async def unban(self, guild_id: str, user_id: str, reason: str | None) -> None: ...

    async def timeout(self, guild_id: str, user_id: str, seconds: int, reason: str | None) -> None: ...

    async def untimeout(self, guild_id: str, user_id: str, reason: str | None) -> None: ...

    async def bans(self, guild_id: str) -> list[BanInfo]: ...


def audit_reason(reason: str | None) -> str | None:
    if reason is None or not reason.strip():
        return None
    cleaned = " ".join(reason.split())
    return cleaned if len(cleaned) <= AUDIT_REASON_MAX else cleaned[: AUDIT_REASON_MAX - 1] + chr(0x2026)


class BotGuilds:
    def __init__(self, bot: RcordBot) -> None:
        self._bot = bot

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
