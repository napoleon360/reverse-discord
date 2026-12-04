from __future__ import annotations

from dataclasses import dataclass

from rcord_bot import Permissions

from .errors import InvalidArgument
from .guilds import GuildPort, Overwrite
from .store import ChannelLock, Store

SEND = Permissions.SEND_MESSAGES


@dataclass(frozen=True)
class EveryoneRule:
    present: bool
    allow: int
    deny: int

    @classmethod
    def of(cls, overwrite: Overwrite | None) -> EveryoneRule:
        if overwrite is None:
            return cls(False, 0, 0)
        return cls(True, overwrite.allow, overwrite.deny)


def everyone_rule(overwrites: list[Overwrite], guild_id: str) -> EveryoneRule:
    return EveryoneRule.of(next((entry for entry in overwrites if entry.target_id == guild_id and entry.kind == "role"), None))


class ChannelLocker:
    def __init__(self, store: Store, guilds: GuildPort) -> None:
        self.store = store
        self.guilds = guilds

    async def lockable(self, guild_id: str, channel_id: str) -> EveryoneRule:
        if self.store.lock_of(channel_id) is not None:
            raise InvalidArgument("lock.already", channel=f"<#{channel_id}>")
        rule = everyone_rule(await self.guilds.overwrites(channel_id), guild_id)
        if rule.deny & SEND:
            raise InvalidArgument("lock.already", channel=f"<#{channel_id}>")
        return rule

    async def apply(self, guild_id: str, channel_id: str, rule: EveryoneRule, actor_id: str, reason: str | None, origin: str = "manual") -> ChannelLock:
        await self.guilds.set_overwrite(channel_id, guild_id, "role", rule.allow & ~SEND, rule.deny | SEND, reason)
        lock = ChannelLock(channel_id, guild_id, rule.present, rule.allow, rule.deny, actor_id, self.store.now(), origin)
        self.store.save_lock(lock)
        return lock

    async def release(self, guild_id: str, channel_id: str, reason: str | None) -> None:
        current = everyone_rule(await self.guilds.overwrites(channel_id), guild_id)
        saved = self.store.lock_of(channel_id)
        if saved is None and not current.deny & SEND:
            raise InvalidArgument("unlock.not_locked", channel=f"<#{channel_id}>")
        previous_allow = 0 if saved is None else saved.previous_allow & SEND
        previous_deny = 0 if saved is None else saved.previous_deny & SEND
        new_allow = (current.allow & ~SEND) | previous_allow
        new_deny = (current.deny & ~SEND) | previous_deny
        if new_allow == 0 and new_deny == 0 and (saved is None or not saved.had_overwrite):
            await self.guilds.remove_overwrite(channel_id, guild_id, "role", reason)
        else:
            await self.guilds.set_overwrite(channel_id, guild_id, "role", new_allow, new_deny, reason)
        self.store.remove_lock(channel_id)
