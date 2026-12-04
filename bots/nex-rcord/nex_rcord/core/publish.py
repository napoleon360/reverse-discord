from __future__ import annotations

from collections.abc import Sequence

from rcord_bot import ActionRowBuilder, EmbedBuilder
from rcord_bot.files import AttachmentBuilder
from rcord_bot.models import Message

from .commands import Context
from .mentions import AllowedMentions


async def defer_public(ctx: Context) -> None:
    await ctx.settle()
    await ctx.defer(ephemeral=False)


async def publish(ctx: Context, embeds: Sequence[EmbedBuilder], rows: Sequence[ActionRowBuilder], image: AttachmentBuilder) -> Message:
    interaction = ctx.interaction
    if interaction is None:
        raise RuntimeError("a public card needs an interaction")
    if interaction.auto_deferred:
        return await ctx.answer("", embeds=embeds, components=rows, files=[image], allowed=AllowedMentions.nobody())
    return await ctx.services.outbox.edit_original(interaction, "", embeds=embeds, components=rows, files=[image], allowed=AllowedMentions.nobody())
