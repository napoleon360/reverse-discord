from __future__ import annotations

from rcord_bot.models import Role

from .access import Access
from .errors import InvalidArgument
from .permissions import assert_auto_assignable, top_position


async def bot_top(access: Access, guild_id: str, roles: list[Role]) -> int:
    standing = await access.standing(guild_id, access.guilds.bot_id)
    return top_position(standing.role_ids, roles, guild_id)


async def assignable_role(access: Access, guild_id: str, role_id: str | None) -> Role:
    roles = await access.guilds.roles(guild_id)
    role = next((entry for entry in roles if entry["id"] == role_id), None)
    if role is None or role_id == guild_id:
        raise InvalidArgument("config.role_invalid")
    assert_auto_assignable(role, guild_id)
    if role["position"] >= await bot_top(access, guild_id, roles):
        raise InvalidArgument("autoroles.above_bot", role=role["name"])
    if await access.bot_missing(guild_id, role["permissions"]):
        raise InvalidArgument("autoroles.role_permissions_missing", role=role["name"])
    return role
