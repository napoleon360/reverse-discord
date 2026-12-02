from __future__ import annotations

from collections.abc import Mapping, Sequence
from dataclasses import dataclass
from typing import Any

from .constants import ALL_PERMISSIONS, CHANNEL_SCOPED_PERMISSIONS, Permissions
from .models import ChannelPermissionOverwrite

AnyOverwrite = Mapping[str, Any]


@dataclass(frozen=True)
class MemberAccess:
    guild_id: str
    user_id: str
    role_ids: Sequence[str]
    base: int


def _is_role(overwrite: AnyOverwrite) -> bool:
    return overwrite.get("type") in (0, "role")


def _typed(overwrite: AnyOverwrite) -> ChannelPermissionOverwrite:
    return {"id": str(overwrite["id"]), "type": "role" if _is_role(overwrite) else "member", "allow": int(overwrite["allow"]), "deny": int(overwrite["deny"])}


def _apply(granted: int, allow: int, deny: int) -> int:
    return (granted & ~(deny & CHANNEL_SCOPED_PERMISSIONS)) | (allow & CHANNEL_SCOPED_PERMISSIONS)


def layered_overwrites(inherited: Sequence[AnyOverwrite], own: Sequence[AnyOverwrite]) -> list[ChannelPermissionOverwrite]:
    layered: list[ChannelPermissionOverwrite] = []
    for base in inherited:
        specific = next((entry for entry in own if entry["id"] == base["id"]), None)
        if specific is None:
            layered.append(_typed(base))
            continue
        merged = _typed(specific)
        merged["allow"] = (int(base["allow"]) & ~int(specific["deny"])) | int(specific["allow"])
        merged["deny"] = (int(base["deny"]) & ~int(specific["allow"])) | int(specific["deny"])
        layered.append(merged)
    inherited_ids = {base["id"] for base in inherited}
    layered.extend(_typed(entry) for entry in own if entry["id"] not in inherited_ids)
    return layered


def channel_permissions(access: MemberAccess, overwrites: Sequence[AnyOverwrite]) -> int:
    if access.base == 0:
        return 0
    if access.base & Permissions.ADMINISTRATOR:
        return ALL_PERMISSIONS
    granted = access.base
    everyone = next((entry for entry in overwrites if _is_role(entry) and entry["id"] == access.guild_id), None)
    if everyone is not None:
        granted = _apply(granted, int(everyone["allow"]), int(everyone["deny"]))
    allow = 0
    deny = 0
    for entry in overwrites:
        if _is_role(entry) and entry["id"] != access.guild_id and entry["id"] in access.role_ids:
            allow |= int(entry["allow"])
            deny |= int(entry["deny"])
    granted = _apply(granted, allow, deny)
    member = next((entry for entry in overwrites if not _is_role(entry) and entry["id"] == access.user_id), None)
    if member is not None:
        granted = _apply(granted, int(member["allow"]), int(member["deny"]))
    return granted if granted & Permissions.VIEW_CHANNEL else 0


def permission_names(bits: int) -> list[str]:
    return [name for name, value in vars(Permissions).items() if name.isupper() and isinstance(value, int) and bits & value]
