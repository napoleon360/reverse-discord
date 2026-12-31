from __future__ import annotations

from collections.abc import Iterable, Sequence
from dataclasses import dataclass

from rcord_bot import ALL_PERMISSIONS, Permissions
from rcord_bot.models import Role

from .errors import HierarchyError, InvalidArgument

SAFE_PERMISSIONS = (
    Permissions.VIEW_CHANNEL
    | Permissions.SEND_MESSAGES
    | Permissions.CONNECT
    | Permissions.SPEAK
    | Permissions.ATTACH_FILES
    | Permissions.ADD_REACTIONS
    | Permissions.STREAM
    | Permissions.USE_SOUNDBOARD
    | Permissions.USE_EXTERNAL_APPS
)

GRANT_ROLES = Permissions.MANAGE_GUILD

PERMISSION_NAMES: tuple[tuple[str, int], ...] = tuple(
    (name, value) for name, value in vars(Permissions).items() if name.isupper() and isinstance(value, int)
)


def holds(granted: int, wanted: int) -> bool:
    if granted & Permissions.ADMINISTRATOR:
        return True
    return granted & wanted == wanted


def missing(granted: int, wanted: int) -> int:
    if granted & Permissions.ADMINISTRATOR:
        return 0
    return wanted & ~granted


def names_of(bits: int) -> list[str]:
    return [name for name, value in PERMISSION_NAMES if bits & value]


def sensitive_bits(permissions: int) -> int:
    return permissions & ~SAFE_PERMISSIONS


def auto_assign_problem(role: Role, guild_id: str) -> str | None:
    if role["id"] == guild_id:
        return "permissions.auto_role_everyone"
    if role["permissions"] & Permissions.ADMINISTRATOR:
        return "permissions.auto_role_admin"
    if sensitive_bits(role["permissions"]):
        return "permissions.auto_role_sensitive"
    return None


def assert_auto_assignable(role: Role, guild_id: str) -> None:
    problem = auto_assign_problem(role, guild_id)
    if problem is not None:
        raise InvalidArgument(problem, role=role["name"], permissions=", ".join(names_of(sensitive_bits(role["permissions"]))))


@dataclass(frozen=True)
class Standing:
    user_id: str
    role_ids: tuple[str, ...]
    is_owner: bool

    @classmethod
    def of(cls, user_id: str, role_ids: Iterable[str], owner_id: str) -> Standing:
        return cls(user_id, tuple(role_ids), user_id == owner_id)


NO_ROLE_POSITION = -1


def top_position(role_ids: Sequence[str], roles: Sequence[Role], guild_id: str) -> int:
    positions = [role["position"] for role in roles if role["id"] in role_ids and role["id"] != guild_id]
    return max(positions, default=NO_ROLE_POSITION)


def guild_permissions(standing: Standing, roles: Sequence[Role], guild_id: str) -> int:
    if standing.is_owner:
        return ALL_PERMISSIONS
    granted = 0
    for role in roles:
        if role["id"] == guild_id or role["id"] in standing.role_ids:
            granted |= role["permissions"]
    return ALL_PERMISSIONS if granted & Permissions.ADMINISTRATOR else granted


def hierarchy_problem(actor: Standing, target: Standing, bot: Standing, roles: Sequence[Role], guild_id: str) -> str | None:
    if target.user_id == bot.user_id:
        return "hierarchy.target_bot"
    if target.user_id == actor.user_id:
        return "hierarchy.target_self"
    if target.is_owner:
        return "hierarchy.target_owner"
    target_top = top_position(target.role_ids, roles, guild_id)
    if not actor.is_owner and top_position(actor.role_ids, roles, guild_id) <= target_top:
        return "hierarchy.target_above_actor"
    if top_position(bot.role_ids, roles, guild_id) <= target_top:
        return "hierarchy.target_above_bot"
    return None


def assert_can_sanction(actor: Standing, target: Standing, bot: Standing, roles: Sequence[Role], guild_id: str) -> None:
    problem = hierarchy_problem(actor, target, bot, roles, guild_id)
    if problem is not None:
        raise HierarchyError(problem, member=f"<@{target.user_id}>")
