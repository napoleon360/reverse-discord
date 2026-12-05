from __future__ import annotations

from typing import Final

from rcord_bot import NotFoundError, Permissions, RcordApiError
from rcord_bot.builders import EmbedBuilder

from ..core.commands import Args, Command, Context, Param
from ..core.errors import ConfigurationMissing, InvalidArgument, MissingPermissions
from ..core.host import Host
from ..core.mentions import AllowedMentions
from ..core.sections import ConfigSection
from ..core.suggestion_store import CONTENT_MAX, REASON_MAX, STATUSES, Suggestion, SuggestionStore
from ..ui import Choice, Field, Panel, button, buttons, card, category_color, channel_menu, clip, menu, modal, notice, paginate, pager, public_id, role_menu, text_field, tone_color

NAME = "suggestions"
EMOJI: Final = "💡"
PANEL_BITS: Final = Permissions.VIEW_CHANNEL | Permissions.SEND_MESSAGES
STAFF_BITS: Final[tuple[int, ...]] = (Permissions.MANAGE_GUILD, Permissions.MANAGE_MESSAGES)
STATUS_EMOJIS: Final[dict[str, str]] = {"pending": "🕓", "review": "🔎", "accepted": "✅", "refused": "❌", "implemented": "🚀"}
STATUS_FILTERS: Final[dict[str, str]] = {"en-attente": "pending", "en-etude": "review", "acceptee": "accepted", "refusee": "refused", "implementee": "implemented"}
TOP_PAGE: Final = 10
EXCERPT: Final = 80


def status_color(status: str) -> int:
    if status in ("accepted", "implemented"):
        return tone_color("success")
    if status == "refused":
        return tone_color("error")
    if status == "review":
        return tone_color("info")
    return category_color("community")


class SuggestionsCog:
    def __init__(self, host: Host) -> None:
        self.host = host
        self.services = host.services
        self.suggestions = SuggestionStore(host.services.store)
        self.access = host.services.access
        self.guilds = host.services.access.guilds
        self.outbox = host.services.outbox
        self.catalog = host.services.catalog
        self.log = host.services.log.getChild("suggestions")

    async def is_staff(self, guild_id: str, user_id: str) -> bool:
        if await self.access.has_any(guild_id, user_id, STAFF_BITS):
            return True
        role_id = self.suggestions.settings(guild_id).staff_role_id
        if role_id is None:
            return False
        member = await self.guilds.member(guild_id, user_id)
        return member is not None and role_id in member.role_ids

    def _suggestion(self, ctx: Context, raw: object) -> Suggestion:
        identifier = int(raw) if isinstance(raw, str) and raw.isdigit() else None
        found = None if identifier is None else self.suggestions.suggestion(identifier)
        if found is None or found.guild_id != ctx.guild_id:
            raise InvalidArgument("suggestions.unknown")
        return found

    def public_card(self, suggestion: Suggestion) -> Panel:
        locale = self.services.store.settings(suggestion.guild_id).locale

        def t(key: str, **values: object) -> str:
            return self.catalog.text(locale, key, **values)

        status = f"{STATUS_EMOJIS[suggestion.status]} {t(f'suggestions.statuses.{suggestion.status}')}"
        fields = [
            Field(t("suggestions.field_author"), f"<@{suggestion.author_id}>", True),
            Field(t("suggestions.field_status"), status, True),
            Field(t("suggestions.field_score"), t("suggestions.score", score=f"{suggestion.score:+d}"), True),
        ]
        if suggestion.reason:
            fields.append(Field(t("suggestions.field_reason"), suggestion.reason))
        if suggestion.staff_id:
            fields.append(Field(t("suggestions.field_staff"), f"<@{suggestion.staff_id}>", True))
        embed = card(f"{EMOJI} {t('suggestions.card_title', number=suggestion.number)}", color=status_color(suggestion.status), description=suggestion.content, fields=fields, footer=t("suggestions.card_footer" if suggestion.open else "suggestions.card_closed"))
        sid = suggestion.suggestion_id
        row = buttons(
            button("success", public_id("sg", "vote", sid, "up"), str(suggestion.up), emoji="✅", disabled=not suggestion.open),
            button("danger", public_id("sg", "vote", sid, "down"), str(suggestion.down), emoji="❌", disabled=not suggestion.open),
            button("secondary", public_id("sg", "staff", sid), t("suggestions.staff_button"), emoji="🛠️"),
        )
        return Panel([embed]).with_rows(row)

    async def slash_create(self, ctx: Context, args: Args) -> None:
        settings = self.suggestions.settings(ctx.guild_id)
        if settings.channel_id is None:
            raise ConfigurationMissing("suggestions.no_channel")
        await ctx.require_bot(PANEL_BITS, settings.channel_id)
        suggestion = self.suggestions.create(ctx.guild_id, ctx.author_id, settings.channel_id, args.text("texte") or "")
        panel = self.public_card(suggestion)
        try:
            message = await self.outbox.send(settings.channel_id, "", embeds=panel.embeds, components=panel.rows, allowed=AllowedMentions.nobody())
        except RcordApiError:
            self.suggestions.discard(suggestion)
            raise
        self.suggestions.attach(suggestion.suggestion_id, str(message["id"]))
        text = ctx.t("suggestions.published", number=suggestion.number, channel=f"<#{settings.channel_id}>")
        await ctx.show(Panel([notice("success", ctx.t("suggestions.published_title"), text)]))

    async def click_vote(self, ctx: Context, parts: list[str]) -> None:
        suggestion = self._suggestion(ctx, parts[0] if parts else None)
        direction = parts[1] if len(parts) > 1 else ""
        if direction not in ("up", "down"):
            raise InvalidArgument("suggestions.unknown")
        self.suggestions.vote(suggestion.suggestion_id, ctx.author_id, 1 if direction == "up" else -1)
        updated = self.suggestions.suggestion(suggestion.suggestion_id) or suggestion
        await ctx.replace(self.public_card(updated))

    async def click_staff(self, ctx: Context, parts: list[str]) -> None:
        suggestion = self._suggestion(ctx, parts[0] if parts else None)
        if not await self.is_staff(ctx.guild_id, ctx.author_id):
            raise MissingPermissions(Permissions.MANAGE_MESSAGES, for_bot=False)
        await ctx.show(self.staff_panel(ctx, suggestion))

    def staff_panel(self, ctx: Context, suggestion: Suggestion, note: str | None = None) -> Panel:
        choices = [Choice(ctx.t(f"suggestions.statuses.{status}"), status, emoji=STATUS_EMOJIS[status], default=status == suggestion.status) for status in STATUSES]
        fields = [
            Field(ctx.t("suggestions.field_status"), f"{STATUS_EMOJIS[suggestion.status]} {ctx.t(f'suggestions.statuses.{suggestion.status}')}", True),
            Field(ctx.t("suggestions.field_score"), ctx.t("suggestions.votes", up=suggestion.up, down=suggestion.down), True),
        ]
        embeds: list[EmbedBuilder] = []
        if note:
            embeds.append(notice("success", ctx.t("config.saved"), note))
        embeds.append(card(f"🛠️ {ctx.t('suggestions.staff_title', number=suggestion.number)}", color=status_color(suggestion.status), description=clip(suggestion.content, 400), fields=fields))
        return Panel(embeds, [menu(ctx.pid("sgs", "status", suggestion.suggestion_id), ctx.t("suggestions.pick_status"), choices)])

    async def route_status(self, ctx: Context, parts: list[str]) -> None:
        suggestion = self._suggestion(ctx, parts[0] if parts else None)
        if not await self.is_staff(ctx.guild_id, ctx.author_id):
            raise MissingPermissions(Permissions.MANAGE_MESSAGES, for_bot=False)
        picked = [] if ctx.interaction is None else list(ctx.interaction.values)
        status = picked[0] if picked else ""
        if status not in STATUSES:
            raise InvalidArgument("errors.bad_choice", value=status, choices=", ".join(STATUSES))
        await ctx.modal(
            modal(
                ctx.pid("sgs", "save", suggestion.suggestion_id, status),
                ctx.t("suggestions.reason_title", status=ctx.t(f"suggestions.statuses.{status}")),
                text_field("raison", ctx.t("suggestions.form_reason"), max_length=REASON_MAX, paragraph=True, required=False, value=suggestion.reason if status == suggestion.status else None),
            )
        )

    async def route_save(self, ctx: Context, parts: list[str]) -> None:
        suggestion = self._suggestion(ctx, parts[0] if parts else None)
        if not await self.is_staff(ctx.guild_id, ctx.author_id):
            raise MissingPermissions(Permissions.MANAGE_MESSAGES, for_bot=False)
        status = parts[1] if len(parts) > 1 else ""
        reason = "" if ctx.interaction is None else (ctx.interaction.field("raison") or "")
        updated = self.suggestions.set_status(suggestion.suggestion_id, status, reason, ctx.author_id)
        await self.refresh(updated)
        notified = False
        if self.suggestions.settings(ctx.guild_id).dm_author:
            locale = self.services.locale_for(ctx.guild_id, updated.author_id)
            text = self.catalog.text(
                locale,
                "suggestions.dm_status",
                number=updated.number,
                guild=await self.guilds.guild_name(ctx.guild_id),
                status=self.catalog.text(locale, f"suggestions.statuses.{updated.status}"),
                reason=updated.reason or self.catalog.text(locale, "suggestions.no_reason"),
                excerpt=clip(updated.content, EXCERPT),
            )
            notified = await self.outbox.dm(updated.author_id, text)
        note = ctx.t("suggestions.status_saved", status=ctx.t(f"suggestions.statuses.{updated.status}")) + " " + ctx.t("suggestions.author_notified" if notified else "suggestions.author_not_notified")
        await ctx.replace(self.staff_panel(ctx, updated, note))

    async def refresh(self, suggestion: Suggestion) -> None:
        if suggestion.message_id is None:
            return
        panel = self.public_card(suggestion)
        try:
            await self.outbox.edit(suggestion.channel_id, suggestion.message_id, "", embeds=panel.embeds, components=panel.rows, allowed=AllowedMentions.nobody())
        except NotFoundError:
            self.log.info("suggestion %s card is gone", suggestion.suggestion_id)
        except RcordApiError as error:
            self.log.info("suggestion %s card not refreshed: %s", suggestion.suggestion_id, error)

    async def slash_top(self, ctx: Context, args: Args) -> None:
        raw = args.text("statut")
        status = STATUS_FILTERS.get(raw) if raw else None
        mine = bool(args.boolean("miennes"))
        await ctx.show(self.ranking(ctx, status, mine, args.integer("page") or 1))

    async def route_top_page(self, ctx: Context, parts: list[str]) -> None:
        number = int(parts[0]) if parts and parts[0].lstrip("-").isdigit() else 1
        status = parts[1] if len(parts) > 1 and parts[1] in STATUSES else None
        mine = len(parts) > 2 and parts[2] == "1"
        await ctx.replace(self.ranking(ctx, status, mine, number))

    def ranking(self, ctx: Context, status: str | None, mine: bool, wanted: int) -> Panel:
        author = ctx.author_id if mine else None
        page = paginate(self.suggestions.count(ctx.guild_id, status, author), wanted, TOP_PAGE)
        entries = self.suggestions.top(ctx.guild_id, status, author, page.offset, page.size)
        scope = [ctx.t(f"suggestions.statuses.{status}") if status else ctx.t("suggestions.all_statuses")]
        if mine:
            scope.append(ctx.t("suggestions.only_mine"))
        title = f"{EMOJI} {ctx.t('suggestions.top_title')}"
        if not entries:
            return Panel([card(title, color=category_color("community"), description=ctx.t("suggestions.top_empty"), footer=" · ".join(scope))])
        rows_out = [
            ctx.t(
                "suggestions.top_line",
                rank=page.offset + index,
                number=entry.number,
                score=f"{entry.score:+d}",
                up=entry.up,
                down=entry.down,
                status=STATUS_EMOJIS[entry.status],
                excerpt=clip(" ".join(entry.content.split()), EXCERPT),
            )
            for index, entry in enumerate(entries, start=1)
        ]
        embed = card(title, color=category_color("community"), description="\n".join(rows_out), footer=" · ".join(scope))
        token = status or "-"
        flag = "1" if mine else "0"
        return Panel([embed]).with_rows(pager(ctx.t, page, target=lambda number: ctx.pid("sgt", "page", number, token, flag), indicator=ctx.pid("sgt", "at", page.number, token, flag)))

    async def section_panel(self, ctx: Context, note: str | None = None) -> Panel:
        settings = self.suggestions.settings(ctx.guild_id)
        fields = [
            Field(ctx.t("suggestions.field_channel"), f"<#{settings.channel_id}>" if settings.channel_id else ctx.t("suggestions.channel_none"), True),
            Field(ctx.t("suggestions.field_staff_role"), f"<@&{settings.staff_role_id}>" if settings.staff_role_id else ctx.t("suggestions.staff_default"), True),
            Field(ctx.t("suggestions.field_dm"), ctx.t("config.enabled" if settings.dm_author else "config.disabled"), True),
        ]
        embeds: list[EmbedBuilder] = []
        if note:
            embeds.append(notice("success", ctx.t("config.saved"), note))
        embeds.append(card(f"{EMOJI} {ctx.t('config.sections.suggestions')}", color=category_color("community"), description=ctx.t("suggestions.section_text"), fields=fields))
        return Panel(
            embeds,
            [
                channel_menu(ctx.pid("sgc", "channel"), ctx.t("suggestions.pick_channel"), current=[settings.channel_id] if settings.channel_id else [], min_values=0),
                role_menu(ctx.pid("sgc", "role"), ctx.t("suggestions.pick_staff"), current=[settings.staff_role_id] if settings.staff_role_id else [], min_values=0),
            ],
        ).with_rows(
            buttons(
                button("secondary", ctx.pid("sgc", "dm"), ctx.t("suggestions.dm_turn_off" if settings.dm_author else "suggestions.dm_turn_on")),
                button("secondary", ctx.pid("cfg", "home"), ctx.t("kit.back")),
            )
        )

    async def route_channel(self, ctx: Context, parts: list[str]) -> None:
        await ctx.require(Permissions.MANAGE_GUILD)
        picked = [] if ctx.interaction is None else list(ctx.interaction.values)
        channel_id = picked[0] if picked else None
        if channel_id is not None:
            channel = next((entry for entry in await self.guilds.channels(ctx.guild_id) if entry.channel_id == channel_id), None)
            if channel is None or channel.kind != "text":
                raise InvalidArgument("suggestions.bad_channel")
            await ctx.require_bot(PANEL_BITS, channel_id)
        self.suggestions.update(ctx.guild_id, channel_id=channel_id)
        await ctx.replace(await self.section_panel(ctx, ctx.t("suggestions.channel_set", channel=f"<#{channel_id}>") if channel_id else ctx.t("suggestions.channel_cleared")))

    async def route_role(self, ctx: Context, parts: list[str]) -> None:
        await ctx.require(Permissions.MANAGE_GUILD)
        picked = [] if ctx.interaction is None else list(ctx.interaction.values)
        role_id = picked[0] if picked else None
        if role_id == ctx.guild_id:
            raise InvalidArgument("suggestions.everyone_role")
        self.suggestions.update(ctx.guild_id, staff_role_id=role_id)
        await ctx.replace(await self.section_panel(ctx, ctx.t("suggestions.staff_set", role=f"<@&{role_id}>") if role_id else ctx.t("suggestions.staff_cleared")))

    async def route_dm(self, ctx: Context, parts: list[str]) -> None:
        await ctx.require(Permissions.MANAGE_GUILD)
        current = self.suggestions.settings(ctx.guild_id).dm_author
        self.suggestions.update(ctx.guild_id, dm_author=0 if current else 1)
        await ctx.replace(await self.section_panel(ctx, ctx.t("suggestions.dm_off" if current else "suggestions.dm_on")))

    def summary(self, ctx: Context) -> str:
        settings = self.suggestions.settings(ctx.guild_id)
        if settings.channel_id is None:
            return ctx.t("suggestions.summary_off")
        return ctx.t("suggestions.summary", channel=f"<#{settings.channel_id}>", count=self.suggestions.count(ctx.guild_id, None, None))


def setup(host: Host) -> None:
    cog = SuggestionsCog(host)
    registry = host.registry
    registry.add(Command(("suggestion", "creer"), cog.slash_create, (Param("texte", "text", required=True, max_length=CONTENT_MAX),), cooldown=10.0))
    registry.add(
        Command(
            ("suggestion", "top"),
            cog.slash_top,
            (Param("statut", "word", choices=tuple(STATUS_FILTERS)), Param("page", "integer", min_value=1, max_value=1000), Param("miennes", "boolean")),
            cooldown=3.0,
        )
    )
    registry.route("sgs:status", cog.route_status, answer="modal")
    registry.route("sgs:save", cog.route_save)
    registry.route("sgt:page", cog.route_top_page)
    registry.route("sgc:channel", cog.route_channel)
    registry.route("sgc:role", cog.route_role)
    registry.route("sgc:dm", cog.route_dm)
    registry.public_route("sg:vote", cog.click_vote, answer="update", cooldown=3.0)
    registry.public_route("sg:staff", cog.click_staff, answer="reply", cooldown=3.0)
    host.sections.add(ConfigSection("suggestions", EMOJI, "community", cog.section_panel, cog.summary))
