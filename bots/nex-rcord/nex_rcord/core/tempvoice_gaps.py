from __future__ import annotations

from collections.abc import Callable
from dataclasses import dataclass
from typing import Final

from rcord_bot import Permissions

from .access import Access
from .permissions import names_of
from .tempvoice_store import TempVoiceStore

SERVER_BITS: Final = Permissions.MANAGE_CHANNELS | Permissions.MANAGE_ROLES | Permissions.MOVE_MEMBERS | Permissions.VIEW_CHANNEL | Permissions.CONNECT | Permissions.SPEAK | Permissions.SEND_MESSAGES
PLACE_BITS: Final = Permissions.VIEW_CHANNEL | Permissions.MANAGE_ROLES | Permissions.MOVE_MEMBERS


@dataclass(frozen=True)
class Gap:
    channel_id: str | None
    missing: int

    @property
    def names(self) -> list[str]:
        return names_of(self.missing)


def gap_text(t: Callable[..., str], gap: Gap) -> str:
    permissions = ", ".join(t(f"permissions.{name}") for name in gap.names)
    if gap.channel_id is None:
        return t("tempvoice.gap_server", permissions=permissions)
    return t("tempvoice.gap_place", channel=f"<#{gap.channel_id}>", permissions=permissions)


async def tempvoice_gaps(access: Access, tv: TempVoiceStore, guild_id: str) -> list[Gap] | None:
    hubs = tv.hubs(guild_id)
    if not hubs:
        return None
    gaps: list[Gap] = []
    lacking = await access.bot_missing(guild_id, SERVER_BITS)
    if lacking:
        gaps.append(Gap(None, lacking))
    channels = {entry.channel_id: entry for entry in await access.guilds.channels(guild_id)}
    configured = tv.settings(guild_id).category_id
    places: list[str] = []
    if configured is not None and configured in channels and channels[configured].kind == "category":
        places.append(configured)
    else:
        for hub_id in hubs:
            hub = channels.get(hub_id)
            if hub is not None and hub.parent_id is not None and hub.parent_id not in places:
                places.append(hub.parent_id)
    for place in places:
        refused = await access.bot_missing(guild_id, PLACE_BITS, place) & ~lacking
        if refused:
            gaps.append(Gap(place, refused))
    return gaps
