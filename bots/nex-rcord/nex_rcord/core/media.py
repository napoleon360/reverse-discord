from __future__ import annotations

import asyncio
import logging
from collections.abc import Callable
from urllib.parse import urlsplit

from rcord_bot import RcordApiError

from .events import EventHub
from .guilds import GuildPort

PREVIEW_SECONDS = 600.0


def instance_origin(base_url: str) -> str:
    parts = urlsplit(base_url)
    return f"{parts.scheme}://{parts.netloc}".lower()


def instance_path(reference: str, origin: str) -> str | None:
    text = reference.strip()
    if text.lower().startswith(origin + "/"):
        text = text[len(origin) :]
    return text if text.startswith("/") else None


async def image_bytes(guilds: GuildPort, origin: str, fetch: Callable[[str], bytes | None], reference: str | None) -> bytes | None:
    if not reference:
        return None
    path = instance_path(reference, origin)
    if path is not None:
        return await guilds.instance_image(path.split("?", 1)[0])
    return await asyncio.to_thread(fetch, reference.strip())


def vanish(events: EventHub, guilds: GuildPort, log: logging.Logger, channel_id: str, message_id: str, seconds: float = PREVIEW_SECONDS) -> None:
    async def remove() -> None:
        try:
            await guilds.delete_message(channel_id, message_id, None)
        except RcordApiError as error:
            log.info("a preview %s stayed in %s: %s", message_id, channel_id, error)

    events.later("preview removal", seconds, remove)


async def channel_chain(guilds: GuildPort, guild_id: str, channel_id: str, thread_id: str | None = None) -> list[str]:
    chain = [] if thread_id is None else [thread_id]
    chain.append(channel_id)
    found = next((entry for entry in await guilds.channels(guild_id) if entry.channel_id == channel_id), None)
    if found is not None and found.parent_id is not None:
        chain.append(found.parent_id)
    return chain


async def adult_channels(guilds: GuildPort, guild_id: str) -> set[str]:
    return {entry.channel_id for entry in await guilds.channels(guild_id) if entry.nsfw}


async def adult_elsewhere(guilds: GuildPort, guild_id: str, source_id: str, shown_id: str | None) -> bool:
    try:
        adult = await adult_channels(guilds, guild_id)
    except RcordApiError:
        return True
    return source_id in adult and shown_id not in adult
