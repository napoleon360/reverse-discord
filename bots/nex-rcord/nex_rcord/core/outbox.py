from __future__ import annotations

import logging
from collections.abc import Iterable, Mapping, Sequence
from typing import Protocol, cast

from rcord_bot import DirectMessageError, Interaction, RcordApiError
from rcord_bot.builders import EmbedBuilder, EmbedInput, RowInput
from rcord_bot.files import FileInput
from rcord_bot.models import DmMessage, Message, Role

from .mentions import AllowedMentions, neutralize, role_tokens

CONTENT_MAX = 2_000


class Sender(Protocol):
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
    ) -> Message: ...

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
    ) -> Message: ...

    async def send_dm(
        self,
        user: str,
        content: str = "",
        *,
        embeds: Iterable[EmbedInput] | None = None,
        components: Iterable[RowInput] | None = None,
        files: Sequence[FileInput] | None = None,
    ) -> DmMessage: ...


def embed_text(embed: EmbedInput) -> str:
    raw: Mapping[str, object] = embed.to_dict() if isinstance(embed, EmbedBuilder) else embed
    parts: list[str] = []
    for key in ("title", "description"):
        value = raw.get(key)
        if isinstance(value, str) and value.strip():
            parts.append(value.strip())
    fields: object = raw.get("fields")
    for entry in cast("list[object]", fields) if isinstance(fields, list) else []:
        if isinstance(entry, Mapping):
            pair = cast("Mapping[str, object]", entry)
            name, value = pair.get("name"), pair.get("value")
            if isinstance(name, str) and isinstance(value, str):
                parts.append(f"{name} : {value}")
    return "\n".join(parts)


def flattened(content: str, embeds: Iterable[EmbedInput]) -> str:
    return "\n\n".join(part for part in [content.strip(), *(embed_text(embed) for embed in embeds)] if part)


class RoleLookup(Protocol):
    def get_role(self, role_id: str) -> Role | None: ...


class Outbox:
    def __init__(self, sender: Sender, roles: RoleLookup | None = None, logger: logging.Logger | None = None) -> None:
        self._sender = sender
        self._roles = roles
        self._log = logger or logging.getLogger("nex.outbox")
        self.rich_dms = False

    def clean(self, content: str, allowed: AllowedMentions | None = None, names: Mapping[str, str] | None = None) -> str:
        role_names: dict[str, str] = {}
        if self._roles is not None:
            for role_id in role_tokens(content):
                role = self._roles.get_role(role_id)
                if role is not None:
                    role_names[role_id] = role["name"]
        cleaned = neutralize(content, allowed, role_names, names)
        return cleaned if len(cleaned) <= CONTENT_MAX else cleaned[: CONTENT_MAX - 1] + chr(0x2026)

    async def send(
        self,
        channel_id: str,
        content: str = "",
        *,
        embeds: Iterable[EmbedInput] | None = None,
        components: Iterable[RowInput] | None = None,
        reply_to: str | None = None,
        files: Sequence[FileInput] | None = None,
        allowed: AllowedMentions | None = None,
        silent: bool = False,
    ) -> Message:
        return await self._sender.send_message(
            channel_id,
            self.clean(content, allowed),
            embeds=embeds,
            components=components,
            reply_to=reply_to,
            files=files,
            silent=silent,
        )

    async def edit(
        self,
        channel_id: str,
        message_id: str,
        content: str | None = None,
        *,
        embeds: Iterable[EmbedInput] | None = None,
        components: Iterable[RowInput] | None = None,
        allowed: AllowedMentions | None = None,
    ) -> Message:
        return await self._sender.edit_message(
            channel_id,
            message_id,
            None if content is None else self.clean(content, allowed),
            embeds=embeds,
            components=components,
        )

    async def dm(
        self,
        user_id: str,
        content: str = "",
        *,
        embeds: Iterable[EmbedInput] | None = None,
        components: Iterable[RowInput] | None = None,
    ) -> bool:
        listed = list(embeds or [])
        rows = list(components or [])
        nobody = AllowedMentions.nobody()
        try:
            if self.rich_dms and (listed or rows):
                await self._sender.send_dm(user_id, self.clean(content, nobody), embeds=listed, components=rows)
            else:
                await self._sender.send_dm(user_id, self.clean(flattened(content, listed), nobody))
        except DirectMessageError as error:
            self._log.info("direct message to %s refused: %s", user_id, error.code_name or error.status)
            return False
        except RcordApiError as error:
            self._log.warning("direct message to %s failed: %s", user_id, error)
            return False
        return True

    async def respond(
        self,
        interaction: Interaction,
        content: str = "",
        *,
        embeds: Iterable[EmbedInput] | None = None,
        components: Iterable[RowInput] | None = None,
        files: Sequence[FileInput] | None = None,
        ephemeral: bool = False,
        allowed: AllowedMentions | None = None,
    ) -> Message:
        return await interaction.respond(self.clean(content, allowed), embeds=embeds, components=components, files=files, ephemeral=ephemeral)

    async def update(
        self,
        interaction: Interaction,
        content: str = "",
        *,
        embeds: Iterable[EmbedInput] | None = None,
        components: Iterable[RowInput] | None = None,
        allowed: AllowedMentions | None = None,
    ) -> Message:
        return await interaction.update(self.clean(content, allowed), embeds=embeds, components=components)

    async def close(self, interaction: Interaction) -> None:
        if interaction.state == "pending":
            await interaction.defer_update()
        await interaction.delete_reply()

    async def edit_original(
        self,
        interaction: Interaction,
        content: str = "",
        *,
        embeds: Iterable[EmbedInput] | None = None,
        components: Iterable[RowInput] | None = None,
        files: Sequence[FileInput] | None = None,
        allowed: AllowedMentions | None = None,
    ) -> Message:
        if files:
            return await interaction.edit_reply(self.clean(content, allowed), embeds=embeds, components=components, files=files, attachments=[])
        return await interaction.edit_reply(self.clean(content, allowed), embeds=embeds, components=components)

