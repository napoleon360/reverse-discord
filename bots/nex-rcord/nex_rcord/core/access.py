from __future__ import annotations

from rcord_bot import ALL_PERMISSIONS, Permissions

from .errors import HierarchyError, NotFound
from .guilds import GuildPort, MemberInfo
from .permissions import Standing, assert_can_sanction, holds, missing
from .store import Store


class Access:
    def __init__(self, guilds: GuildPort, store: Store) -> None:
        self.guilds = guilds
        self.store = store

    async def permissions(self, guild_id: str, user_id: str) -> int:
        if await self.guilds.owner_id(guild_id) == user_id:
            return ALL_PERMISSIONS
        return await self.guilds.permissions(guild_id, user_id)

    async def is_admin(self, guild_id: str, user_id: str) -> bool:
        return bool(await self.permissions(guild_id, user_id) & Permissions.ADMINISTRATOR)

    async def is_owner(self, guild_id: str, user_id: str) -> bool:
        return await self.guilds.owner_id(guild_id) == user_id

    async def is_moderator_role_holder(self, guild_id: str, user_id: str) -> bool:
        configured = set(self.store.settings(guild_id).moderator_roles)
        if not configured:
            return False
        member = await self.guilds.member(guild_id, user_id)
        return member is not None and bool(configured & set(member.role_ids))

    async def has(self, guild_id: str, user_id: str, bits: int, *, moderator_roles: bool = False) -> bool:
        if holds(await self.permissions(guild_id, user_id), bits):
            return True
        return moderator_roles and await self.is_moderator_role_holder(guild_id, user_id)

    async def has_any(self, guild_id: str, user_id: str, options: tuple[int, ...], *, moderator_roles: bool = False) -> bool:
        granted = await self.permissions(guild_id, user_id)
        if any(holds(granted, bits) for bits in options):
            return True
        return moderator_roles and await self.is_moderator_role_holder(guild_id, user_id)

    async def user_missing(self, guild_id: str, user_id: str, bits: int) -> int:
        return missing(await self.permissions(guild_id, user_id), bits)

    async def bot_missing(self, guild_id: str, bits: int, channel_id: str | None = None) -> int:
        bot_id = self.guilds.bot_id
        if channel_id is None:
            return missing(await self.permissions(guild_id, bot_id), bits)
        return missing(await self.guilds.channel_permissions(channel_id, bot_id), bits)

    async def member_or_none(self, guild_id: str, user_id: str) -> MemberInfo | None:
        return await self.guilds.member(guild_id, user_id)

    async def require_member(self, guild_id: str, user_id: str) -> MemberInfo:
        member = await self.guilds.member(guild_id, user_id)
        if member is None:
            raise NotFound("errors.member_not_found", member=f"<@{user_id}>")
        return member

    async def standing(self, guild_id: str, user_id: str) -> Standing:
        owner = await self.guilds.owner_id(guild_id)
        member = await self.guilds.member(guild_id, user_id)
        return Standing.of(user_id, () if member is None else member.role_ids, owner)

    async def check_target(self, guild_id: str, actor_id: str, target_id: str, *, require_member: bool = True) -> MemberInfo | None:
        member = await self.guilds.member(guild_id, target_id)
        if member is None:
            if require_member:
                raise NotFound("errors.member_not_found", member=f"<@{target_id}>")
            if target_id in (actor_id, self.guilds.bot_id):
                raise HierarchyError("hierarchy.target_self" if target_id == actor_id else "hierarchy.target_bot", member=f"<@{target_id}>")
            if target_id == await self.guilds.owner_id(guild_id):
                raise HierarchyError("hierarchy.target_owner", member=f"<@{target_id}>")
            return None
        roles = await self.guilds.roles(guild_id)
        actor = await self.standing(guild_id, actor_id)
        bot = await self.standing(guild_id, self.guilds.bot_id)
        target = await self.standing(guild_id, target_id)
        assert_can_sanction(actor, target, bot, roles, guild_id)
        return member

    async def check_timeout_target(self, guild_id: str, target_id: str) -> None:
        if await self.is_admin(guild_id, target_id):
            raise HierarchyError("hierarchy.target_admin", member=f"<@{target_id}>")
