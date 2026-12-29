from __future__ import annotations

from typing import Final

from rcord_bot import Intents, NotFoundError, Permissions, RcordApiError
from rcord_bot.builders import ActionRowBuilder, EmbedBuilder
from rcord_bot.files import AttachmentBuilder
from rcord_bot.models import Message

from ..core.commands import Args, Command, Context, Param
from ..core.errors import InvalidArgument, NexError
from ..core.events import snowflake_ms
from ..core.guilds import HistoryMessage
from ..core.host import Host
from ..core.i18n import format_date
from ..core.media import adult_channels
from ..core.mentions import AllowedMentions
from ..core.parsers import fmt_dur
from ..core.sections import ConfigSection
from ..core.ticket_store import ANSWER_MAX, CATEGORIES_MAX, CATEGORY_NAME_MAX, DESCRIPTION_MAX, QUESTION_MAX, QUESTIONS_MAX, REASON_MAX, REOPEN_SECONDS, Ticket, TicketCategory, TicketStore
from ..core.transcript import MESSAGES_MAX, TranscriptEmbed, TranscriptMessage, TranscriptMeta, render_transcript
from ..ui import Choice, Field, Panel, button, buttons, card, category_color, channel_menu, clip, close_button, confirm, lines, menu, modal, notice, public_id, role_menu, text_field

NAME = "tickets"
EMOJI: Final = "🎫"
TICKET_BITS: Final = Permissions.VIEW_CHANNEL | Permissions.SEND_MESSAGES | Permissions.ATTACH_FILES
BOT_BITS: Final = TICKET_BITS | Permissions.MANAGE_CHANNELS | Permissions.MANAGE_ROLES
LOG_BITS: Final = TICKET_BITS
STAFF_BITS: Final[tuple[int, ...]] = (Permissions.ADMINISTRATOR, Permissions.MANAGE_GUILD, Permissions.MANAGE_CHANNELS)
SWEEP_EVERY: Final = 30.0
RETRY_DELAY: Final = 300
PERIODS: Final[dict[str, int | None]] = {"7j": 7 * 86400, "30j": 30 * 86400, "tout": None}
BUTTONS_MAX: Final = 5
EMOJI_MAX: Final = 32


class TicketsCog:
    def __init__(self, host: Host) -> None:
        self.host = host
        self.services = host.services
        self.tickets = TicketStore(host.services.store)
        self.access = host.services.access
        self.guilds = host.services.access.guilds
        self.outbox = host.services.outbox
        self.catalog = host.services.catalog
        self.clock = host.services.clock
        self.log = host.services.log.getChild("tickets")

    def now(self) -> int:
        return int(self.clock())

    def guild_t(self, guild_id: str, key: str, **values: object) -> str:
        return self.catalog.text(self.services.store.settings(guild_id).locale, key, **values)

    def _picked(self, ctx: Context) -> list[str]:
        return [] if ctx.interaction is None else list(ctx.interaction.values)

    def _field(self, ctx: Context, name: str) -> str:
        return "" if ctx.interaction is None else (ctx.interaction.field(name) or "")

    def _category_id(self, parts: list[str]) -> int:
        if not parts or not parts[0].isdigit():
            raise InvalidArgument("tickets.unknown_category")
        return int(parts[0])

    def _category(self, ctx: Context, category_id: int) -> TicketCategory:
        found = self.tickets.category(ctx.guild_id, category_id)
        if found is None:
            raise InvalidArgument("tickets.unknown_category")
        return found

    def _ticket(self, ctx: Context, parts: list[str]) -> Ticket:
        found = self.tickets.ticket(int(parts[0])) if parts and parts[0].isdigit() else None
        if found is None or found.guild_id != ctx.guild_id:
            raise InvalidArgument("tickets.unknown_ticket")
        return found

    def log_channel(self, guild_id: str) -> str | None:
        return self.tickets.settings(guild_id).log_channel_id or self.services.store.settings(guild_id).log_channel_id

    async def is_staff(self, guild_id: str, user_id: str, category_id: int | None) -> bool:
        if await self.access.has_any(guild_id, user_id, STAFF_BITS):
            return True
        category = None if category_id is None else self.tickets.category(guild_id, category_id)
        if category is None or category.staff_role_id is None:
            return False
        member = await self.guilds.member(guild_id, user_id)
        return member is not None and category.staff_role_id in member.role_ids

    async def _require_admin(self, ctx: Context) -> None:
        await ctx.require(Permissions.MANAGE_GUILD)

    async def name_of(self, guild_id: str, user_id: str | None) -> str:
        if user_id is None:
            return self.guild_t(guild_id, "tickets.nobody")
        member = await self.guilds.member(guild_id, user_id)
        return member.name if member is not None else self.guild_t(guild_id, "tickets.unknown_member", user=user_id)

    async def reconcile(self, guild_id: str) -> None:
        tickets = self.tickets.open_tickets(guild_id)
        if not tickets:
            return
        present = {entry.channel_id for entry in await self.guilds.channels(guild_id)}
        for ticket in tickets:
            if ticket.channel_id is not None and ticket.channel_id not in present and self.tickets.forget(ticket.ticket_id):
                self.log.info("ticket %s of %s lost its channel and was retired", ticket.label, guild_id)

    async def admin_home(self, ctx: Context, note: str | None = None) -> Panel:
        await self.reconcile(ctx.guild_id)
        settings = self.tickets.settings(ctx.guild_id)
        categories = self.tickets.categories(ctx.guild_id)
        color = category_color("tickets")
        rows: list[str] = []
        for entry in categories:
            state = "" if entry.enabled else f" · {ctx.t('tickets.disabled')}"
            staff = f"<@&{entry.staff_role_id}>" if entry.staff_role_id else ctx.t("tickets.no_staff_role")
            rows.append(f"{entry.emoji or EMOJI} **{entry.name}**{state} · {staff} · {ctx.t('tickets.questions_count', count=len(entry.questions))}")
        logs = settings.log_channel_id
        fallback = self.services.store.settings(ctx.guild_id).log_channel_id
        logs_text = f"<#{logs}>" if logs else (ctx.t("tickets.logs_fallback", channel=f"<#{fallback}>") if fallback else ctx.t("tickets.logs_none"))
        panel_text = f"<#{settings.panel_channel_id}>" if settings.panel_channel_id and settings.panel_message_id else ctx.t("tickets.panel_none")
        warnings: list[str] = []
        lacking = await self.access.bot_missing(ctx.guild_id, BOT_BITS)
        if lacking:
            warnings.append(ctx.t("tickets.warn_permissions"))
        if self.log_channel(ctx.guild_id) is None:
            warnings.append(ctx.t("tickets.warn_logs"))
        if not self.host.intents() & Intents.MESSAGE_CONTENT:
            warnings.append(ctx.t("tickets.warn_content"))
        pending = self.tickets.pending_transcripts(ctx.guild_id)
        if pending:
            warnings.append(ctx.t("tickets.warn_pending", count=pending))
        fields = [
            Field(ctx.t("tickets.field_categories"), "\n".join(rows) or ctx.t("tickets.no_categories")),
            Field(ctx.t("tickets.field_logs"), logs_text, True),
            Field(ctx.t("tickets.field_panel"), panel_text, True),
            Field(ctx.t("tickets.field_open"), str(self.tickets.open_count(ctx.guild_id)), True),
        ]
        if warnings:
            fields.append(Field(ctx.t("tickets.field_warnings"), "\n".join(f"⚠️ {line}" for line in warnings)))
        embeds: list[EmbedBuilder] = []
        if note:
            embeds.append(notice("success", ctx.t("config.saved"), note))
        embeds.append(card(f"{EMOJI} {ctx.t('tickets.admin_title')}", color=color, description=ctx.t("tickets.admin_intro"), fields=fields))
        panel = Panel(embeds)
        if categories:
            choices = [Choice(entry.name, str(entry.category_id), description=entry.description, emoji=entry.emoji or EMOJI) for entry in categories]
            panel = panel.with_rows(menu(ctx.pid("tka", "open"), ctx.t("tickets.pick_category"), choices))
        panel = panel.with_rows(
            channel_menu(ctx.pid("tka", "logs"), ctx.t("tickets.pick_logs"), current=[logs] if logs else [], min_values=0),
            channel_menu(ctx.pid("tka", "publish"), ctx.t("tickets.pick_publish"), current=[settings.panel_channel_id] if settings.panel_channel_id else []),
            buttons(
                button("success", ctx.pid("tka", "add"), ctx.t("tickets.add_category"), emoji="➕", disabled=len(categories) >= CATEGORIES_MAX),
                close_button(ctx.t, ctx.pid("panel", "close")),
            ),
        )
        return panel

    async def category_page(self, ctx: Context, category: TicketCategory, note: str | None = None) -> Panel:
        color = category_color("tickets")
        questions = "\n".join(f"`{index}.` {label}" for index, label in enumerate(category.questions, start=1)) or ctx.t("tickets.no_questions")
        fields = [
            Field(ctx.t("tickets.field_staff"), f"<@&{category.staff_role_id}>" if category.staff_role_id else ctx.t("tickets.no_staff_role"), True),
            Field(ctx.t("tickets.field_parent"), f"<#{category.parent_id}>" if category.parent_id else ctx.t("tickets.no_parent"), True),
            Field(ctx.t("tickets.field_state"), ctx.t("tickets.enabled") if category.enabled else ctx.t("tickets.disabled"), True),
            Field(ctx.t("tickets.field_questions"), questions),
        ]
        embeds: list[EmbedBuilder] = []
        if note:
            embeds.append(notice("success", ctx.t("config.saved"), note))
        embeds.append(card(f"{category.emoji or EMOJI} {category.name}", color=color, description=category.description or ctx.t("tickets.no_description"), fields=fields))
        cid = category.category_id
        return Panel(
            embeds,
            [
                role_menu(ctx.pid("tka", "staff", cid), ctx.t("tickets.pick_staff"), current=[category.staff_role_id] if category.staff_role_id else [], min_values=0),
                channel_menu(ctx.pid("tka", "parent", cid), ctx.t("tickets.pick_parent"), kinds=("category",), current=[category.parent_id] if category.parent_id else [], min_values=0),
            ],
        ).with_rows(
            buttons(
                button("primary", ctx.pid("tka", "edit", cid), ctx.t("tickets.edit_category"), emoji="✏️"),
                button("primary", ctx.pid("tka", "questions", cid), ctx.t("tickets.edit_questions"), emoji="📝"),
                button("secondary", ctx.pid("tka", "toggle", cid), ctx.t("tickets.disable") if category.enabled else ctx.t("tickets.enable")),
                button("danger", ctx.pid("tka", "delete", cid), ctx.t("tickets.delete_category"), emoji="🗑️"),
                button("secondary", ctx.pid("tka", "home"), ctx.t("kit.back")),
            )
        )

    async def section_panel(self, ctx: Context, note: str | None = None) -> Panel:
        return await self.admin_home(ctx, note)

    def summary(self, ctx: Context) -> str:
        categories = self.tickets.categories(ctx.guild_id, enabled_only=True)
        if not categories:
            return ctx.t("tickets.summary_off")
        return ctx.t("tickets.summary", categories=len(categories), open=self.tickets.open_count(ctx.guild_id))

    async def slash_setup(self, ctx: Context, args: Args) -> None:
        await ctx.show(await self.admin_home(ctx))

    async def route_home(self, ctx: Context, parts: list[str]) -> None:
        await self._require_admin(ctx)
        await ctx.replace(await self.admin_home(ctx))

    async def route_open(self, ctx: Context, parts: list[str]) -> None:
        await self._require_admin(ctx)
        picked = self._picked(ctx)
        await ctx.replace(await self.category_page(ctx, self._category(ctx, self._category_id(picked))))

    async def route_category(self, ctx: Context, parts: list[str]) -> None:
        await self._require_admin(ctx)
        await ctx.replace(await self.category_page(ctx, self._category(ctx, self._category_id(parts))))

    async def route_logs(self, ctx: Context, parts: list[str]) -> None:
        await self._require_admin(ctx)
        picked = self._picked(ctx)
        channel = picked[0] if picked else None
        if channel is not None:
            await ctx.require_bot(LOG_BITS, channel)
        self.tickets.update(ctx.guild_id, log_channel_id=channel)
        await ctx.replace(await self.admin_home(ctx, ctx.t("tickets.logs_set", channel=f"<#{channel}>") if channel else ctx.t("tickets.logs_cleared")))

    async def route_add(self, ctx: Context, parts: list[str]) -> None:
        await self._require_admin(ctx)
        await ctx.modal(
            modal(
                ctx.pid("tka", "addsave"),
                ctx.t("tickets.add_category"),
                text_field("nom", ctx.t("tickets.category_name"), max_length=CATEGORY_NAME_MAX, placeholder=ctx.t("tickets.category_name_hint")),
                text_field("emoji", ctx.t("tickets.category_emoji"), max_length=EMOJI_MAX, required=False, placeholder="🛠️"),
                text_field("description", ctx.t("tickets.category_description"), max_length=DESCRIPTION_MAX, required=False, placeholder=ctx.t("tickets.category_description_hint")),
            )
        )

    async def route_add_save(self, ctx: Context, parts: list[str]) -> None:
        await self._require_admin(ctx)
        created = self.tickets.add_category(ctx.guild_id, self._field(ctx, "nom"), self._field(ctx, "emoji").strip() or None, self._field(ctx, "description").strip() or None)
        await self.refresh_panel(ctx.guild_id)
        await ctx.replace(await self.category_page(ctx, created, ctx.t("tickets.category_added", name=created.name)))

    async def route_edit(self, ctx: Context, parts: list[str]) -> None:
        await self._require_admin(ctx)
        category = self._category(ctx, self._category_id(parts))
        await ctx.modal(
            modal(
                ctx.pid("tka", "editsave", category.category_id),
                ctx.t("tickets.edit_category"),
                text_field("nom", ctx.t("tickets.category_name"), max_length=CATEGORY_NAME_MAX, value=category.name),
                text_field("emoji", ctx.t("tickets.category_emoji"), max_length=EMOJI_MAX, required=False, value=category.emoji, placeholder="🛠️"),
                text_field("description", ctx.t("tickets.category_description"), max_length=DESCRIPTION_MAX, required=False, value=category.description, placeholder=ctx.t("tickets.category_description_hint")),
            )
        )

    async def route_edit_save(self, ctx: Context, parts: list[str]) -> None:
        await self._require_admin(ctx)
        category = self._category(ctx, self._category_id(parts))
        updated = self.tickets.edit_category(
            ctx.guild_id,
            category.category_id,
            name=self._field(ctx, "nom"),
            emoji=self._field(ctx, "emoji").strip() or None,
            description=self._field(ctx, "description").strip() or None,
        )
        await self.refresh_panel(ctx.guild_id)
        await ctx.replace(await self.category_page(ctx, updated, ctx.t("tickets.category_saved")))

    async def route_questions(self, ctx: Context, parts: list[str]) -> None:
        await self._require_admin(ctx)
        category = self._category(ctx, self._category_id(parts))
        fields = [
            text_field(f"q{index}", ctx.t("tickets.question_label", number=index + 1), max_length=QUESTION_MAX, required=False, value=category.questions[index] if index < len(category.questions) else None, placeholder=ctx.t("tickets.question_hint"))
            for index in range(QUESTIONS_MAX)
        ]
        await ctx.modal(modal(ctx.pid("tka", "qsave", category.category_id), ctx.t("tickets.edit_questions"), *fields))

    async def route_questions_save(self, ctx: Context, parts: list[str]) -> None:
        await self._require_admin(ctx)
        category = self._category(ctx, self._category_id(parts))
        labels = [self._field(ctx, f"q{index}") for index in range(QUESTIONS_MAX)]
        updated = self.tickets.set_questions(ctx.guild_id, category.category_id, labels)
        await ctx.replace(await self.category_page(ctx, updated, ctx.t("tickets.questions_saved", count=len(updated.questions))))

    async def route_staff(self, ctx: Context, parts: list[str]) -> None:
        await self._require_admin(ctx)
        category = self._category(ctx, self._category_id(parts))
        picked = self._picked(ctx)
        role = picked[0] if picked else None
        updated = self.tickets.edit_category(ctx.guild_id, category.category_id, staff_role_id=role)
        await ctx.replace(await self.category_page(ctx, updated, ctx.t("tickets.staff_set", role=f"<@&{role}>") if role else ctx.t("tickets.staff_cleared")))

    async def route_parent(self, ctx: Context, parts: list[str]) -> None:
        await self._require_admin(ctx)
        category = self._category(ctx, self._category_id(parts))
        picked = self._picked(ctx)
        parent = picked[0] if picked else None
        if parent is not None:
            await ctx.require_bot(Permissions.VIEW_CHANNEL | Permissions.MANAGE_CHANNELS, parent)
        updated = self.tickets.edit_category(ctx.guild_id, category.category_id, parent_id=parent)
        await ctx.replace(await self.category_page(ctx, updated, ctx.t("tickets.parent_set", channel=f"<#{parent}>") if parent else ctx.t("tickets.parent_cleared")))

    async def route_toggle(self, ctx: Context, parts: list[str]) -> None:
        await self._require_admin(ctx)
        category = self._category(ctx, self._category_id(parts))
        updated = self.tickets.edit_category(ctx.guild_id, category.category_id, enabled=not category.enabled)
        await self.refresh_panel(ctx.guild_id)
        await ctx.replace(await self.category_page(ctx, updated, ctx.t("tickets.enabled_now") if updated.enabled else ctx.t("tickets.disabled_now")))

    async def route_delete(self, ctx: Context, parts: list[str]) -> None:
        await self._require_admin(ctx)
        category = self._category(ctx, self._category_id(parts))
        await ctx.replace(
            confirm(
                ctx.t,
                ctx.t("tickets.delete_title", name=category.name),
                ctx.t("tickets.delete_consequence"),
                confirm_id=ctx.pid("tka", "deleteok", category.category_id),
                cancel_id=ctx.pid("tka", "category", category.category_id),
                confirm_label=ctx.t("tickets.delete_category"),
            )
        )

    async def route_delete_ok(self, ctx: Context, parts: list[str]) -> None:
        await self._require_admin(ctx)
        category = self._category(ctx, self._category_id(parts))
        self.tickets.delete_category(ctx.guild_id, category.category_id)
        await self.refresh_panel(ctx.guild_id)
        await ctx.replace(await self.admin_home(ctx, ctx.t("tickets.category_deleted", name=category.name)))

    def public_panel(self, guild_id: str) -> Panel:
        categories = self.tickets.categories(guild_id, enabled_only=True)
        lines_out = [f"{entry.emoji or EMOJI} **{entry.name}**" + (f" — {entry.description}" if entry.description else "") for entry in categories]
        description = lines(self.guild_t(guild_id, "tickets.panel_intro"), "", *lines_out) if categories else self.guild_t(guild_id, "tickets.panel_closed")
        embed = card(f"{EMOJI} {self.guild_t(guild_id, 'tickets.panel_title')}", color=category_color("tickets"), description=description, footer=self.guild_t(guild_id, "tickets.panel_footer"))
        rows: list[ActionRowBuilder] = []
        if categories and len(categories) <= BUTTONS_MAX:
            row = buttons(*[button("primary", public_id("tk", "open", entry.category_id), entry.name, emoji=entry.emoji or EMOJI) for entry in categories])
            if row is not None:
                rows.append(row)
        elif categories:
            choices = [Choice(entry.name, str(entry.category_id), description=entry.description, emoji=entry.emoji or EMOJI) for entry in categories]
            rows.append(menu(public_id("tk", "pick"), self.guild_t(guild_id, "tickets.pick_open"), choices))
        return Panel([embed], rows)

    async def route_publish(self, ctx: Context, parts: list[str]) -> None:
        await self._require_admin(ctx)
        picked = self._picked(ctx)
        if not picked:
            raise InvalidArgument("tickets.pick_publish")
        channel = picked[0]
        if not self.tickets.categories(ctx.guild_id, enabled_only=True):
            raise InvalidArgument("tickets.no_categories")
        await ctx.require_bot(Permissions.VIEW_CHANNEL | Permissions.SEND_MESSAGES, channel)
        previous = self.tickets.settings(ctx.guild_id)
        panel = self.public_panel(ctx.guild_id)
        message = await self.outbox.send(channel, "", embeds=panel.embeds, components=panel.rows, allowed=AllowedMentions.nobody())
        self.tickets.update(ctx.guild_id, panel_channel_id=channel, panel_message_id=str(message["id"]))
        if previous.panel_channel_id and previous.panel_message_id and previous.panel_message_id != str(message["id"]):
            await self._retire_panel(ctx.guild_id, previous.panel_channel_id, previous.panel_message_id)
        await ctx.replace(await self.admin_home(ctx, ctx.t("tickets.panel_posted", channel=f"<#{channel}>")))

    async def _retire_panel(self, guild_id: str, channel_id: str, message_id: str) -> None:
        embed = card(f"{EMOJI} {self.guild_t(guild_id, 'tickets.panel_title')}", color=category_color("tickets"), description=self.guild_t(guild_id, "tickets.panel_moved"))
        try:
            await self.outbox.edit(channel_id, message_id, "", embeds=[embed], components=[], allowed=AllowedMentions.nobody())
        except RcordApiError as error:
            self.log.info("old ticket panel of %s not retired: %s", guild_id, error)

    async def refresh_panel(self, guild_id: str) -> None:
        settings = self.tickets.settings(guild_id)
        if settings.panel_channel_id is None or settings.panel_message_id is None:
            return
        panel = self.public_panel(guild_id)
        try:
            await self.outbox.edit(settings.panel_channel_id, settings.panel_message_id, "", embeds=panel.embeds, components=panel.rows, allowed=AllowedMentions.nobody())
        except NotFoundError:
            self.tickets.update(guild_id, panel_channel_id=None, panel_message_id=None)
        except RcordApiError as error:
            self.log.info("ticket panel of %s not refreshed: %s", guild_id, error)

    async def start_opening(self, ctx: Context, category_id: int) -> None:
        category = self.tickets.category(ctx.guild_id, category_id)
        if category is None or not category.enabled:
            raise InvalidArgument("tickets.category_closed")
        await self.reconcile(ctx.guild_id)
        existing = self.tickets.open_for(ctx.guild_id, category.category_id, ctx.author_id)
        if existing is not None:
            raise InvalidArgument("tickets.already_open", channel=f"<#{existing.channel_id}>" if existing.channel_id else existing.label)
        if category.questions:
            fields = [text_field(f"r{index}", label, max_length=ANSWER_MAX, paragraph=True) for index, label in enumerate(category.questions)]
            await ctx.modal(modal(public_id("tk", "form", category.category_id), ctx.t("tickets.form_title", name=category.name), *fields))
            return
        await ctx.defer(ephemeral=True)
        await self.open_ticket(ctx, category, [])

    async def click_open(self, ctx: Context, parts: list[str]) -> None:
        await self.start_opening(ctx, self._category_id(parts))

    async def click_pick(self, ctx: Context, parts: list[str]) -> None:
        await self.start_opening(ctx, self._category_id(self._picked(ctx)))

    async def submit_form(self, ctx: Context, parts: list[str]) -> None:
        category = self.tickets.category(ctx.guild_id, self._category_id(parts))
        if category is None or not category.enabled:
            raise InvalidArgument("tickets.category_closed")
        answers = [(label, self._field(ctx, f"r{index}").strip()) for index, label in enumerate(category.questions)]
        await self.open_ticket(ctx, category, answers)

    async def open_ticket(self, ctx: Context, category: TicketCategory, answers: list[tuple[str, str]]) -> None:
        await ctx.require_bot(BOT_BITS)
        parent = category.parent_id
        if parent is not None and parent not in {entry.channel_id for entry in await self.guilds.channels(ctx.guild_id) if entry.kind == "category"}:
            parent = None
        ticket = self.tickets.reserve(category, ctx.author_id)
        reason = ctx.t("tickets.audit_open", label=ticket.label, user=ctx.author_id)
        channel_id: str | None = None
        try:
            created = await self.guilds.create_channel(ctx.guild_id, ticket.channel_name, parent, reason)
            channel_id = created.channel_id
            self.tickets.attach(ticket.ticket_id, channel_id)
            await self.guilds.set_overwrite(channel_id, self.guilds.bot_id, "member", TICKET_BITS, 0, reason)
            if category.staff_role_id:
                await self.guilds.set_overwrite(channel_id, category.staff_role_id, "role", TICKET_BITS, 0, reason)
            await self.guilds.set_overwrite(channel_id, ctx.author_id, "member", TICKET_BITS, 0, reason)
            await self.guilds.set_overwrite(channel_id, ctx.guild_id, "role", 0, Permissions.VIEW_CHANNEL, reason)
            opened = self.tickets.activate(ticket.ticket_id, answers)
            await self.post_welcome(ctx.guild_id, opened, category)
        except (RcordApiError, NexError) as error:
            self.log.warning("opening ticket %s in %s failed: %s", ticket.label, ctx.guild_id, error)
            await self._compensate(ticket, channel_id, ctx.t("tickets.audit_cancel", label=ticket.label))
            if isinstance(error, NexError):
                raise
            raise InvalidArgument("tickets.open_failed") from error
        await ctx.answer("", embeds=[notice("success", ctx.t("tickets.opened", channel=f"<#{channel_id}>", label=ticket.label))], ephemeral=True, allowed=AllowedMentions.nobody())

    async def _compensate(self, ticket: Ticket, channel_id: str | None, reason: str) -> None:
        if channel_id is not None:
            try:
                await self.guilds.delete_channel(channel_id, reason)
            except RcordApiError as error:
                self.log.warning("ticket channel %s left behind: %s", channel_id, error)
        self.tickets.discard(ticket.ticket_id)

    def welcome_panel(self, guild_id: str, ticket: Ticket, category: TicketCategory | None) -> Panel:
        def t(key: str, **values: object) -> str:
            return self.guild_t(guild_id, key, **values)

        fields = [Field(clip(label, 256), clip(answer or t("tickets.no_answer"), 1024)) for label, answer in ticket.answers]
        claimed = t("tickets.claimed_by", user=f"<@{ticket.claimed_by}>") if ticket.claimed_by else t("tickets.unclaimed")
        embed = card(
            f"{category.emoji if category is not None and category.emoji else EMOJI} {t('tickets.welcome_title', label=ticket.label, name=ticket.category_name)}",
            color=category_color("tickets"),
            description=lines(t("tickets.welcome_intro", user=f"<@{ticket.opener_id}>"), claimed),
            fields=fields,
            footer=t("tickets.welcome_footer"),
        )
        claim = (
            button("secondary", public_id("tk", "unclaim", ticket.ticket_id), t("tickets.unclaim"), emoji="↩️")
            if ticket.claimed_by
            else button("success", public_id("tk", "claim", ticket.ticket_id), t("tickets.claim"), emoji="🙋")
        )
        row = buttons(claim, button("danger", public_id("tk", "close", ticket.ticket_id), t("tickets.close"), emoji="🔒"))
        return Panel([embed], [row] if row is not None else [])

    async def post_welcome(self, guild_id: str, ticket: Ticket, category: TicketCategory) -> None:
        if ticket.channel_id is None:
            return
        panel = self.welcome_panel(guild_id, ticket, category)
        roles = (category.staff_role_id,) if category.staff_role_id else ()
        mention = " ".join([f"<@{ticket.opener_id}>", *(f"<@&{role}>" for role in roles)])
        allowed = AllowedMentions.only_users(ticket.opener_id).with_roles(*roles)
        await self.outbox.send(ticket.channel_id, mention, embeds=panel.embeds, components=panel.rows, allowed=allowed)

    async def click_claim(self, ctx: Context, parts: list[str]) -> None:
        ticket = self._ticket(ctx, parts)
        if not await self.is_staff(ctx.guild_id, ctx.author_id, ticket.category_id):
            raise InvalidArgument("tickets.staff_only")
        claimed = self.tickets.claim(ticket.ticket_id, ctx.author_id)
        if claimed is None:
            current = self.tickets.ticket(ticket.ticket_id)
            if current is not None and current.claimed_by:
                raise InvalidArgument("tickets.already_claimed", user=f"<@{current.claimed_by}>")
            raise InvalidArgument("tickets.not_open")
        category = None if claimed.category_id is None else self.tickets.category(ctx.guild_id, claimed.category_id)
        await ctx.replace(self.welcome_panel(ctx.guild_id, claimed, category))
        if claimed.channel_id:
            await self.outbox.send(claimed.channel_id, "", embeds=[notice("info", self.guild_t(ctx.guild_id, "tickets.claim_notice", user=f"<@{ctx.author_id}>"))], allowed=AllowedMentions.nobody())

    async def click_unclaim(self, ctx: Context, parts: list[str]) -> None:
        ticket = self._ticket(ctx, parts)
        forced = await self.access.has_any(ctx.guild_id, ctx.author_id, STAFF_BITS)
        if ticket.claimed_by != ctx.author_id and not forced:
            raise InvalidArgument("tickets.not_your_claim")
        released = self.tickets.unclaim(ticket.ticket_id, None if forced else ctx.author_id)
        if released is None:
            raise InvalidArgument("tickets.not_open")
        category = None if released.category_id is None else self.tickets.category(ctx.guild_id, released.category_id)
        await ctx.replace(self.welcome_panel(ctx.guild_id, released, category))

    async def click_close(self, ctx: Context, parts: list[str]) -> None:
        ticket = self._ticket(ctx, parts)
        await self._may_close(ctx, ticket)
        if ticket.status != "open":
            raise InvalidArgument("tickets.already_closed")
        await ctx.modal(
            modal(
                public_id("tk", "closeform", ticket.ticket_id),
                ctx.t("tickets.close_title", label=ticket.label),
                text_field("raison", ctx.t("tickets.close_reason"), max_length=REASON_MAX, required=False, paragraph=True, placeholder=ctx.t("tickets.close_reason_hint")),
            )
        )

    async def _may_close(self, ctx: Context, ticket: Ticket) -> None:
        if ctx.author_id != ticket.opener_id and not await self.is_staff(ctx.guild_id, ctx.author_id, ticket.category_id):
            raise InvalidArgument("tickets.close_refused")

    async def submit_close(self, ctx: Context, parts: list[str]) -> None:
        ticket = self._ticket(ctx, parts)
        await self._may_close(ctx, ticket)
        reason = " ".join(self._field(ctx, "raison").split()) or None
        closed = self.tickets.close(ticket.ticket_id, ctx.author_id, reason)
        if closed is None:
            raise InvalidArgument("tickets.already_closed")
        await self.after_close(ctx.guild_id, closed)
        await ctx.answer("", embeds=[notice("success", ctx.t("tickets.closed_ok", label=closed.label))], ephemeral=True)

    def closed_panel(self, guild_id: str, ticket: Ticket) -> Panel:
        def t(key: str, **values: object) -> str:
            return self.guild_t(guild_id, key, **values)

        delete_at = ticket.delete_at or self.now()
        embed = card(
            f"🔒 {t('tickets.closed_title', label=ticket.label)}",
            color=category_color("tickets"),
            description=lines(
                t("tickets.closed_by", user=f"<@{ticket.closed_by}>"),
                t("tickets.closed_reason", reason=ticket.close_reason) if ticket.close_reason else None,
                t("tickets.closed_delete", when=f"<t:{delete_at}:R>", minutes=REOPEN_SECONDS // 60),
            ),
        )
        row = buttons(button("success", public_id("tk", "reopen", ticket.ticket_id), t("tickets.reopen"), emoji="🔓"))
        return Panel([embed], [row] if row is not None else [])

    async def after_close(self, guild_id: str, ticket: Ticket) -> None:
        channel_id = ticket.channel_id
        reason = self.guild_t(guild_id, "tickets.audit_close", label=ticket.label)
        if channel_id is not None:
            try:
                await self.guilds.set_overwrite(channel_id, ticket.opener_id, "member", Permissions.VIEW_CHANNEL, Permissions.SEND_MESSAGES | Permissions.ATTACH_FILES, reason)
            except RcordApiError as error:
                self.log.warning("locking ticket %s failed: %s", ticket.label, error)
            panel = self.closed_panel(guild_id, ticket)
            try:
                posted = await self.outbox.send(channel_id, "", embeds=panel.embeds, components=panel.rows, allowed=AllowedMentions.nobody())
                self.tickets.set_notice(ticket.ticket_id, str(posted["id"]))
            except RcordApiError as error:
                self.log.warning("closing notice of ticket %s not posted: %s", ticket.label, error)
        try:
            history: tuple[list[TranscriptMessage], bool] | None = await self.transcript_messages(guild_id, ticket)
        except RcordApiError as error:
            self.log.warning("reading ticket %s failed: %s", ticket.label, error)
            history = None
        await self.deliver(ticket, history)
        await self.send_summary(guild_id, ticket, 0 if history is None else len(history[0]))

    async def transcript_messages(self, guild_id: str, ticket: Ticket) -> tuple[list[TranscriptMessage], bool]:
        if ticket.channel_id is None:
            return [], False
        history: list[HistoryMessage] = await self.guilds.history(ticket.channel_id, MESSAGES_MAX + 1)
        truncated = len(history) > MESSAGES_MAX
        names: dict[str, str] = {}
        found: list[TranscriptMessage] = []
        for entry in history[-MESSAGES_MAX:]:
            if entry.author_id not in names:
                names[entry.author_id] = await self.name_of(guild_id, entry.author_id)
            stamp = snowflake_ms(entry.message_id)
            found.append(
                TranscriptMessage(
                    entry.message_id,
                    entry.author_id,
                    names[entry.author_id],
                    entry.bot,
                    ticket.created_at if stamp is None else stamp // 1000,
                    entry.content,
                    tuple(TranscriptEmbed(embed.title, embed.description, embed.fields) for embed in entry.embeds),
                    entry.attachments,
                    entry.edited,
                    entry.spoiler,
                    entry.veiled_files,
                )
            )
        return found, truncated

    def response_text(self, locale: str, ticket: Ticket) -> str | None:
        if ticket.first_response_at is None:
            return None
        return fmt_dur(max(1, ticket.first_response_at - ticket.created_at), locale)

    async def deliver(self, ticket: Ticket, history: tuple[list[TranscriptMessage], bool] | None = None) -> None:
        guild_id = ticket.guild_id
        locale = self.services.store.settings(guild_id).locale

        def t(key: str, **values: object) -> str:
            return self.catalog.text(locale, key, **values)

        channel = self.log_channel(guild_id)
        if channel is None:
            return
        try:
            adult = await adult_channels(self.guilds, guild_id)
        except RcordApiError as error:
            self.log.warning("the channels around ticket %s could not be read: %s", ticket.label, error)
            return
        withheld = ticket.channel_id in adult and channel not in adult
        if history is None:
            try:
                history = await self.transcript_messages(guild_id, ticket)
            except NotFoundError:
                self.log.warning("ticket %s lost its channel before its transcript was sent", ticket.label)
                self.tickets.forget(ticket.ticket_id)
                return
            except RcordApiError as error:
                self.log.warning("reading ticket %s failed: %s", ticket.label, error)
                return
        messages, truncated = history
        closed_at = ticket.closed_at or self.now()
        opener = await self.name_of(guild_id, ticket.opener_id)
        closer = await self.name_of(guild_id, ticket.closed_by)
        claimer = await self.name_of(guild_id, ticket.claimed_by) if ticket.claimed_by else None
        responder = await self.name_of(guild_id, ticket.first_responder_id) if ticket.first_responder_id else None
        delay = self.response_text(locale, ticket)
        first = None if delay is None else f"{delay} · {responder}"
        meta = TranscriptMeta(
            guild_name=await self.guilds.guild_name(guild_id),
            label=ticket.label,
            category=ticket.category_name,
            opener=opener,
            created_at=ticket.created_at,
            closed_at=closed_at,
            closed_by=closer,
            reason=ticket.close_reason,
            claimed_by=claimer,
            first_response=first,
            locale=locale,
            truncated=truncated,
            extra=tuple((label, answer) for label, answer in ticket.answers),
        )
        fields = [
            Field(t("tickets.field_category"), ticket.category_name, True),
            Field(t("tickets.field_opener"), f"<@{ticket.opener_id}>", True),
            Field(t("tickets.field_closed_by"), f"<@{ticket.closed_by}>" if ticket.closed_by else t("tickets.nobody"), True),
            Field(t("tickets.field_claimed"), f"<@{ticket.claimed_by}>" if ticket.claimed_by else t("tickets.nobody"), True),
            Field(t("tickets.field_first_response"), first or t("tickets.no_response"), True),
            Field(t("tickets.field_duration"), fmt_dur(max(1, closed_at - ticket.created_at), locale), True),
            Field(t("tickets.field_reason"), ticket.close_reason or t("tickets.no_reason")),
        ]
        embed = card(f"{EMOJI} {t('tickets.log_title', label=ticket.label)}", color=category_color("tickets"), description=lines(t("tickets.log_intro", count=len(messages)), t("tickets.transcript_withheld") if withheld else None), fields=fields)
        files = [] if withheld else [AttachmentBuilder(render_transcript(meta, messages, t), name=f"transcript-{ticket.channel_name}.html", description=t("tickets.transcript_alt", label=ticket.label))]
        try:
            await self.outbox.send(channel, "", embeds=[embed], files=files, allowed=AllowedMentions.nobody())
        except RcordApiError as error:
            self.log.warning("transcript of ticket %s not delivered: %s", ticket.label, error)
            return
        self.tickets.mark_transcript(ticket.ticket_id)

    async def send_summary(self, guild_id: str, ticket: Ticket, count: int) -> None:
        locale = self.services.store.user_locale(ticket.opener_id) or self.services.store.settings(guild_id).locale
        text = self.catalog.text(
            locale,
            "tickets.dm_summary",
            label=ticket.label,
            name=ticket.category_name,
            guild=await self.guilds.guild_name(guild_id),
            closer=await self.name_of(guild_id, ticket.closed_by),
            reason=ticket.close_reason or self.catalog.text(locale, "tickets.no_reason"),
            opened=format_date(ticket.created_at, locale),
            closed=format_date(ticket.closed_at or self.now(), locale),
            count=count,
        )
        await self.outbox.dm(ticket.opener_id, text)

    async def click_reopen(self, ctx: Context, parts: list[str]) -> None:
        ticket = self._ticket(ctx, parts)
        if not await self.is_staff(ctx.guild_id, ctx.author_id, ticket.category_id):
            raise InvalidArgument("tickets.staff_only")
        reopened = self.tickets.reopen(ticket.ticket_id)
        if reopened is None:
            raise InvalidArgument("tickets.reopen_expired")
        if reopened.channel_id is not None:
            try:
                await self.guilds.set_overwrite(reopened.channel_id, reopened.opener_id, "member", TICKET_BITS, 0, ctx.t("tickets.audit_reopen", label=reopened.label))
            except RcordApiError as error:
                self.log.warning("unlocking ticket %s failed: %s", reopened.label, error)
        embed = card(f"🔓 {self.guild_t(ctx.guild_id, 'tickets.reopened_title', label=reopened.label)}", color=category_color("tickets"), description=self.guild_t(ctx.guild_id, "tickets.reopened_by", user=f"<@{ctx.author_id}>"))
        await ctx.replace(Panel([embed], []))

    async def observe(self, message: Message) -> None:
        guild_id = message.get("guild_id")
        channel_id = message.get("channel_id")
        author_id = message.get("author_id")
        if not guild_id or not channel_id or not author_id:
            return
        ticket = self.tickets.awaiting_response(channel_id)
        if ticket is None or ticket.opener_id == author_id:
            return
        if await self.is_staff(guild_id, author_id, ticket.category_id):
            self.tickets.first_response(channel_id, author_id)

    async def sweep(self) -> None:
        now = self.now()
        for stale in self.tickets.stale_openings(now):
            await self._compensate(stale, stale.channel_id, self.guild_t(stale.guild_id, "tickets.audit_cancel", label=stale.label))
        for ticket in self.tickets.due(now):
            if not ticket.transcript_sent:
                await self.deliver(ticket)
                refreshed = self.tickets.ticket(ticket.ticket_id)
                if refreshed is None or refreshed.status != "closed":
                    continue
                if not refreshed.transcript_sent:
                    self.tickets.postpone(ticket.ticket_id, RETRY_DELAY)
                    continue
            if not self.tickets.claim_deletion(ticket.ticket_id):
                continue
            if ticket.channel_id is None:
                continue
            try:
                await self.guilds.delete_channel(ticket.channel_id, self.guild_t(ticket.guild_id, "tickets.audit_delete", label=ticket.label))
            except NotFoundError:
                continue
            except RcordApiError as error:
                self.log.warning("deleting ticket channel %s failed: %s", ticket.channel_id, error)
                self.tickets.restore_deleting(ticket.ticket_id, RETRY_DELAY)

    def duration(self, ctx: Context, seconds: int | None) -> str:
        return ctx.t("tickets.no_response") if seconds is None else fmt_dur(max(1, seconds), ctx.locale)

    async def slash_stats(self, ctx: Context, args: Args) -> None:
        period = args.text("periode") or "30j"
        span = PERIODS.get(period, PERIODS["30j"])
        since = 0 if span is None else self.now() - span
        stats = self.tickets.stats(ctx.guild_id, since)
        overall = lines(
            ctx.t("tickets.stats_opened", count=stats.opened),
            ctx.t("tickets.stats_open", count=stats.still_open),
            ctx.t("tickets.stats_closed", count=stats.closed),
            ctx.t("tickets.stats_response", value=self.duration(ctx, stats.average_response)),
            ctx.t("tickets.stats_resolution", value=self.duration(ctx, stats.average_resolution)),
        )
        staff = "\n".join(
            ctx.t("tickets.stats_staff_line", user=f"<@{line.user_id}>", answered=line.answered, claimed=line.claimed, closed=line.closed, response=self.duration(ctx, line.average_response))
            for line in stats.staff[:10]
        )
        categories = "\n".join(
            ctx.t("tickets.stats_category_line", name=line.name, opened=line.opened, open=line.still_open, response=self.duration(ctx, line.average_response)) for line in stats.categories[:10]
        )
        fields = [
            Field(ctx.t("tickets.stats_overall"), overall),
            Field(ctx.t("tickets.stats_staff"), staff or ctx.t("tickets.stats_none")),
            Field(ctx.t("tickets.stats_categories"), categories or ctx.t("tickets.stats_none")),
        ]
        embed = card(f"📊 {ctx.t('tickets.stats_title')}", color=category_color("tickets"), description=ctx.t(f"tickets.periods.{period if period in PERIODS else '30j'}"), fields=fields)
        await ctx.show(Panel([embed]))


def setup(host: Host) -> None:
    cog = TicketsCog(host)
    registry = host.registry
    registry.add(Command(("ticket", "setup"), cog.slash_setup, permissions=(Permissions.MANAGE_GUILD,), cooldown=3.0))
    registry.add(Command(("ticket", "stats"), cog.slash_stats, (Param("periode", "word", choices=tuple(PERIODS)),), permissions=STAFF_BITS, cooldown=5.0))
    registry.route("tka:home", cog.route_home)
    registry.route("tka:open", cog.route_open)
    registry.route("tka:category", cog.route_category)
    registry.route("tka:logs", cog.route_logs)
    registry.route("tka:publish", cog.route_publish)
    registry.route("tka:add", cog.route_add, answer="modal")
    registry.route("tka:addsave", cog.route_add_save)
    registry.route("tka:edit", cog.route_edit, answer="modal")
    registry.route("tka:editsave", cog.route_edit_save)
    registry.route("tka:questions", cog.route_questions, answer="modal")
    registry.route("tka:qsave", cog.route_questions_save)
    registry.route("tka:staff", cog.route_staff)
    registry.route("tka:parent", cog.route_parent)
    registry.route("tka:toggle", cog.route_toggle)
    registry.route("tka:delete", cog.route_delete)
    registry.route("tka:deleteok", cog.route_delete_ok)
    registry.public_route("tk:open", cog.click_open, answer="modal", cooldown=3.0)
    registry.public_route("tk:pick", cog.click_pick, answer="modal", cooldown=3.0)
    registry.public_route("tk:form", cog.submit_form, answer="reply", cooldown=3.0)
    registry.public_route("tk:claim", cog.click_claim, answer="update", cooldown=3.0)
    registry.public_route("tk:unclaim", cog.click_unclaim, answer="update", cooldown=3.0)
    registry.public_route("tk:close", cog.click_close, answer="modal", cooldown=3.0)
    registry.public_route("tk:closeform", cog.submit_close, answer="reply", cooldown=3.0)
    registry.public_route("tk:reopen", cog.click_reopen, answer="update", cooldown=3.0)
    host.pipeline.add_observer("tickets", cog.observe)
    host.events.every("ticket sweep", SWEEP_EVERY, cog.sweep)
    host.sections.add(ConfigSection("tickets", EMOJI, "tickets", cog.section_panel, cog.summary))
