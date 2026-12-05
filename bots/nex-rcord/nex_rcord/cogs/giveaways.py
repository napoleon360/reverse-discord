from __future__ import annotations

import dataclasses
from collections.abc import Callable
from typing import Final

from rcord_bot import ForbiddenError, NotFoundError, Permissions, RcordApiError
from rcord_bot.builders import EmbedBuilder
from rcord_bot.models import CommandChoice

from ..core.commands import Args, Command, Context, Param
from ..core.community import Refresher, ZoneBook, entry_weight, local_text, ticket_shares
from ..core.community_store import CommunityStore
from ..core.errors import InvalidArgument, MissingPermissions, NexError
from ..core.giveaway_store import BONUSES_MAX, DAYS_MAX, LEVEL_MAX, MESSAGES_MAX, PRIZE_MAX, VOICE_MAX, WINNERS_MAX, Draw, Giveaway, GiveawayStore
from ..core.guilds import MemberInfo
from ..core.host import Host
from ..core.mentions import AllowedMentions
from ..core.parsers import fmt_dur, parse_dur
from ..core.sections import ConfigSection
from ..core.xp_store import XpStore
from ..ui import Choice, Field, Panel, Translate, button, buttons, card, category_color, clip, close_button, lines, menu, modal, notice, paginate, pager, public_id, role_menu, text_field

NAME = "giveaways"
EMOJI: Final = "🎉"
PANEL_BITS: Final = Permissions.VIEW_CHANNEL | Permissions.SEND_MESSAGES
POSTABLE: Final = frozenset({"text"})
SWEEP_EVERY: Final = 5.0
COUNTER_GAP: Final = 10.0
EDITS_PER_SWEEP: Final = 5
LIST_PAGE: Final = 10
CHOICES_MAX: Final = 25
SHARES_SHOWN: Final = 10
WINNERS_SHOWN: Final = 50


class GiveawaysCog:
    def __init__(self, host: Host) -> None:
        self.host = host
        self.services = host.services
        self.giveaways = GiveawayStore(host.services.store)
        self.community = CommunityStore(host.services.store)
        self.xp = XpStore(host.services.store)
        self.access = host.services.access
        self.guilds = host.services.access.guilds
        self.outbox = host.services.outbox
        self.catalog = host.services.catalog
        self.clock = host.services.clock
        self.zones = ZoneBook()
        self.counter = Refresher(self.clock, COUNTER_GAP, EDITS_PER_SWEEP)
        self.log = host.services.log.getChild("giveaways")

    def now(self) -> int:
        return int(self.clock())

    def guild_t(self, guild_id: str, key: str, **values: object) -> str:
        return self.catalog.text(self.services.store.settings(guild_id).locale, key, **values)

    def when(self, guild_id: str, seconds: int) -> str:
        name = self.community.settings(guild_id).timezone
        zone, known = self.zones.effective(name)
        return f"{local_text(seconds, zone)} ({name if known else 'UTC'})"

    async def is_manager(self, guild_id: str, user_id: str) -> bool:
        if await self.access.has_any(guild_id, user_id, (Permissions.MANAGE_GUILD,)):
            return True
        role_id = self.community.settings(guild_id).giveaway_role_id
        if role_id is None:
            return False
        member = await self.guilds.member(guild_id, user_id)
        return member is not None and role_id in member.role_ids

    async def require_manager(self, ctx: Context) -> None:
        if not await self.is_manager(ctx.guild_id, ctx.author_id):
            raise MissingPermissions(Permissions.MANAGE_GUILD, for_bot=False)

    def _giveaway(self, ctx: Context, raw: object) -> Giveaway:
        identifier = raw if isinstance(raw, int) else (int(raw) if isinstance(raw, str) and raw.isdigit() else None)
        found = None if identifier is None else self.giveaways.of_guild(ctx.guild_id, identifier)
        if found is None:
            raise InvalidArgument("giveaways.unknown")
        return found

    async def _postable(self, ctx: Context, channel_id: str) -> None:
        channel = next((entry for entry in await self.guilds.channels(ctx.guild_id) if entry.channel_id == channel_id), None)
        if channel is None or channel.kind not in POSTABLE:
            raise InvalidArgument("giveaways.bad_channel")
        await ctx.require_bot(PANEL_BITS, channel_id)

    def conditions(self, t: Translate, giveaway: Giveaway, locale: str) -> list[str]:
        found: list[str] = []
        if giveaway.min_level:
            found.append(t("giveaways.cond_level", level=giveaway.min_level))
        if giveaway.min_voice_secs:
            found.append(t("giveaways.cond_voice", duration=fmt_dur(giveaway.min_voice_secs, locale)))
        if giveaway.min_messages:
            found.append(t("giveaways.cond_messages", count=giveaway.min_messages))
        if giveaway.min_days:
            found.append(t("giveaways.cond_days", days=giveaway.min_days))
        if giveaway.required_role_id:
            found.append(t("giveaways.cond_role", role=f"<@&{giveaway.required_role_id}>"))
        return found

    def bonuses(self, t: Translate, giveaway: Giveaway) -> str:
        return "\n".join(t("giveaways.bonus_line", role=f"<@&{role_id}>", weight=weight) for role_id, weight in giveaway.bonuses)

    def public_panel(self, giveaway: Giveaway) -> Panel:
        guild_id = giveaway.guild_id
        locale = self.services.store.settings(guild_id).locale

        def t(key: str, **values: object) -> str:
            return self.catalog.text(locale, key, **values)

        entries = self.giveaways.entry_count(giveaway.giveaway_id)
        fields = [
            Field(t("giveaways.field_winners"), str(giveaway.winners), True),
            Field(t("giveaways.field_entries"), str(entries), True),
            Field(t("giveaways.field_host"), f"<@{giveaway.host_id}>", True),
        ]
        conditions = self.conditions(t, giveaway, locale)
        if conditions:
            fields.append(Field(t("giveaways.field_conditions"), "\n".join(f"• {line}" for line in conditions)))
        if giveaway.bonuses:
            fields.append(Field(t("giveaways.field_bonuses"), self.bonuses(t, giveaway)))
        footer = t("giveaways.panel_footer", number=giveaway.giveaway_id)
        if giveaway.status == "ended":
            winners = self.giveaways.winners(giveaway.giveaway_id)
            listed = " ".join(f"<@{user_id}>" for user_id in winners[:WINNERS_SHOWN]) or t("giveaways.no_winner")
            fields.insert(0, Field(t("giveaways.field_won_by"), listed))
            description = t("giveaways.panel_ended", date=self.when(guild_id, giveaway.ended_at or self.now()))
            embed = card(f"{EMOJI} {giveaway.prize}", color=category_color("community"), description=description, fields=fields, footer=footer)
            return Panel([embed])
        description = lines(t("giveaways.panel_intro"), t("giveaways.panel_ends", date=self.when(guild_id, giveaway.ends_at), delay=fmt_dur(max(60, giveaway.ends_at - self.now()), locale)))
        embed = card(f"{EMOJI} {giveaway.prize}", color=category_color("community"), description=description, fields=fields, footer=footer)
        row = buttons(
            button("success", public_id("gw", "join", giveaway.giveaway_id), t("giveaways.join"), emoji=EMOJI),
            button("secondary", public_id("gw", "leave", giveaway.giveaway_id), t("giveaways.leave")),
        )
        return Panel([embed]).with_rows(row)

    async def builder(self, ctx: Context, giveaway: Giveaway, note: str | None = None) -> Panel:
        gid = giveaway.giveaway_id
        draft = giveaway.status == "draft"
        conditions = self.conditions(ctx.t, giveaway, ctx.locale)
        timing = ctx.t("giveaways.builder_duration", duration=fmt_dur(giveaway.duration_secs, ctx.locale)) if draft else ctx.t("giveaways.builder_ends", date=self.when(ctx.guild_id, giveaway.ends_at))
        fields = [
            Field(ctx.t("giveaways.field_prize"), giveaway.prize),
            Field(ctx.t("giveaways.field_winners"), str(giveaway.winners), True),
            Field(ctx.t("giveaways.field_timing"), timing, True),
            Field(ctx.t("giveaways.field_channel"), f"<#{giveaway.channel_id}>", True),
            Field(ctx.t("giveaways.field_conditions"), "\n".join(f"• {line}" for line in conditions) or ctx.t("giveaways.no_conditions")),
            Field(ctx.t("giveaways.field_bonuses"), self.bonuses(ctx.t, giveaway) or ctx.t("giveaways.no_bonuses")),
        ]
        if giveaway.bonuses:
            fields.append(Field(ctx.t("giveaways.field_preview"), self.weight_preview(ctx, giveaway)))
        title = ctx.t("giveaways.builder_draft", number=gid) if draft else ctx.t("giveaways.builder_live", number=gid)
        embeds: list[EmbedBuilder] = []
        if note:
            embeds.append(notice("success", ctx.t("config.saved"), note))
        embeds.append(card(f"{EMOJI} {title}", color=category_color("community"), description=ctx.t("giveaways.builder_intro"), fields=fields))
        bonus_roles = [role_id for role_id, _ in giveaway.bonuses]
        last = (
            buttons(
                button("success", ctx.pid("gwa", "publish", gid), ctx.t("giveaways.publish"), emoji="📣"),
                button("danger", ctx.pid("gwa", "discard", gid), ctx.t("giveaways.discard")),
            )
            if draft
            else buttons(
                button("danger", ctx.pid("gwa", "endnow", gid), ctx.t("giveaways.end_now")),
                close_button(ctx.t, ctx.pid("panel", "close")),
            )
        )
        return Panel(
            embeds,
            [
                role_menu(ctx.pid("gwa", "req", gid), ctx.t("giveaways.pick_required"), current=[giveaway.required_role_id] if giveaway.required_role_id else [], min_values=0),
                role_menu(ctx.pid("gwa", "bonus", gid), ctx.t("giveaways.pick_bonuses", maximum=BONUSES_MAX), current=bonus_roles, min_values=0, max_values=BONUSES_MAX),
            ],
        ).with_rows(
            buttons(
                button("primary", ctx.pid("gwa", "edit", gid), ctx.t("giveaways.edit_basics"), emoji="✏️"),
                button("primary", ctx.pid("gwa", "cond", gid), ctx.t("giveaways.edit_conditions"), emoji="🎯"),
                button("primary", ctx.pid("gwa", "weights", gid), ctx.t("giveaways.edit_weights"), emoji="⚖️", disabled=not giveaway.bonuses),
            ),
            last,
        )

    def weight_preview(self, ctx: Context, giveaway: Giveaway) -> str:
        total_roles = sorted(giveaway.bonuses, key=lambda pair: -pair[1])
        lines_out = [ctx.t("giveaways.preview_base")]
        lines_out.extend(ctx.t("giveaways.preview_line", role=f"<@&{role_id}>", weight=weight) for role_id, weight in total_roles)
        return "\n".join(lines_out)

    async def slash_create(self, ctx: Context, args: Args) -> None:
        await self.require_manager(ctx)
        channel_id = args.channel("salon") or ctx.channel_id
        await self._postable(ctx, channel_id)
        role_id = args.role("role")
        if role_id == ctx.guild_id:
            raise InvalidArgument("giveaways.everyone_role")
        duration = args.duration("duree")
        if duration is None:
            raise InvalidArgument("errors.bad_duration", value="")
        draft = self.giveaways.create_draft(
            ctx.guild_id,
            channel_id,
            ctx.author_id,
            args.text("prix") or "",
            args.integer("gagnants") or 1,
            duration,
            min_level=args.integer("niveau") or 0,
            min_voice_secs=self._voice_seconds(args.duration("vocal")),
            min_messages=args.integer("messages") or 0,
            min_days=args.integer("anciennete") or 0,
            required_role_id=role_id,
        )
        await ctx.show(await self.builder(ctx, draft))

    def _voice_seconds(self, seconds: int | None) -> int:
        if seconds is None:
            return 0
        if not 0 <= seconds <= VOICE_MAX:
            raise InvalidArgument("giveaways.bad_voice")
        return seconds

    async def _editable(self, ctx: Context, parts: list[str]) -> Giveaway:
        await self.require_manager(ctx)
        giveaway = self._giveaway(ctx, parts[0] if parts else None)
        if giveaway.status not in ("draft", "active"):
            raise InvalidArgument("giveaways.not_running")
        return giveaway

    async def _saved(self, ctx: Context, giveaway: Giveaway, note: str) -> None:
        if giveaway.status == "active":
            self.counter.mark(giveaway.giveaway_id)
        await ctx.replace(await self.builder(ctx, giveaway, note))

    async def slash_edit(self, ctx: Context, args: Args) -> None:
        await self.require_manager(ctx)
        giveaway = self._giveaway(ctx, args.integer("giveaway"))
        if giveaway.status != "active":
            raise InvalidArgument("giveaways.not_running")
        await ctx.show(await self.builder(ctx, giveaway))

    async def route_required(self, ctx: Context, parts: list[str]) -> None:
        giveaway = await self._editable(ctx, parts)
        picked = [] if ctx.interaction is None else list(ctx.interaction.values)
        role_id = picked[0] if picked else None
        if role_id == ctx.guild_id:
            raise InvalidArgument("giveaways.everyone_role")
        updated = self.giveaways.update(giveaway.giveaway_id, required_role_id=role_id)
        await self._saved(ctx, updated, ctx.t("giveaways.required_set", role=f"<@&{role_id}>") if role_id else ctx.t("giveaways.required_cleared"))

    async def route_bonus(self, ctx: Context, parts: list[str]) -> None:
        giveaway = await self._editable(ctx, parts)
        picked = [] if ctx.interaction is None else [value for value in ctx.interaction.values if value != ctx.guild_id]
        current = dict(giveaway.bonuses)
        updated = self.giveaways.set_bonuses(giveaway.giveaway_id, [(role_id, current.get(role_id, 2)) for role_id in picked])
        await self._saved(ctx, updated, ctx.t("giveaways.bonuses_set", count=len(updated.bonuses)))

    async def route_edit(self, ctx: Context, parts: list[str]) -> None:
        giveaway = await self._editable(ctx, parts)
        draft = giveaway.status == "draft"
        remaining = giveaway.duration_secs if draft else max(60, giveaway.ends_at - self.now())
        await ctx.modal(
            modal(
                ctx.pid("gwa", "editsave", giveaway.giveaway_id),
                ctx.t("giveaways.edit_basics"),
                text_field("prix", ctx.t("giveaways.field_prize"), max_length=PRIZE_MAX, value=giveaway.prize),
                text_field("gagnants", ctx.t("giveaways.field_winners_range", maximum=WINNERS_MAX), max_length=2, value=str(giveaway.winners)),
                text_field("duree", ctx.t("giveaways.field_duration" if draft else "giveaways.field_remaining"), max_length=12, value=fmt_compact(remaining), placeholder="2j 12h"),
            )
        )

    async def route_edit_save(self, ctx: Context, parts: list[str]) -> None:
        giveaway = await self._editable(ctx, parts)
        field = self._field(ctx)
        raw_winners = field("gagnants").strip()
        if not raw_winners.isdigit():
            raise InvalidArgument("errors.out_of_range", name=ctx.t("giveaways.field_winners"), low=1, high=WINNERS_MAX)
        seconds = parse_dur(field("duree").strip())
        if seconds is None:
            raise InvalidArgument("errors.bad_duration", value=field("duree").strip()[:20])
        values: dict[str, object] = {"prize": field("prix"), "winners": int(raw_winners), "duration_secs": seconds}
        if giveaway.status == "active":
            values["ends_at"] = self.now() + seconds
        updated = self.giveaways.update(giveaway.giveaway_id, **values)
        await self._saved(ctx, updated, ctx.t("giveaways.basics_saved"))

    def _field(self, ctx: Context) -> Callable[[str], str]:
        def read(name: str) -> str:
            return "" if ctx.interaction is None else (ctx.interaction.field(name) or "")

        return read

    async def route_conditions(self, ctx: Context, parts: list[str]) -> None:
        giveaway = await self._editable(ctx, parts)
        await ctx.modal(
            modal(
                ctx.pid("gwa", "condsave", giveaway.giveaway_id),
                ctx.t("giveaways.edit_conditions"),
                text_field("niveau", ctx.t("giveaways.form_level", maximum=LEVEL_MAX), max_length=4, required=False, value=str(giveaway.min_level) if giveaway.min_level else None, placeholder="0"),
                text_field("vocal", ctx.t("giveaways.form_voice"), max_length=12, required=False, value=fmt_compact(giveaway.min_voice_secs) if giveaway.min_voice_secs else None, placeholder="2h"),
                text_field("messages", ctx.t("giveaways.form_messages"), max_length=8, required=False, value=str(giveaway.min_messages) if giveaway.min_messages else None, placeholder="0"),
                text_field("anciennete", ctx.t("giveaways.form_days", maximum=DAYS_MAX), max_length=4, required=False, value=str(giveaway.min_days) if giveaway.min_days else None, placeholder="0"),
            )
        )

    def _bounded(self, raw: str, label: str, maximum: int) -> int:
        cleaned = raw.strip()
        if not cleaned:
            return 0
        if not cleaned.isdigit() or int(cleaned) > maximum:
            raise InvalidArgument("errors.out_of_range", name=label, low=0, high=maximum)
        return int(cleaned)

    async def route_conditions_save(self, ctx: Context, parts: list[str]) -> None:
        giveaway = await self._editable(ctx, parts)
        field = self._field(ctx)
        raw_voice = field("vocal").strip()
        voice = 0
        if raw_voice and raw_voice != "0":
            parsed = parse_dur(raw_voice)
            if parsed is None:
                raise InvalidArgument("errors.bad_duration", value=raw_voice[:20])
            voice = self._voice_seconds(parsed)
        updated = self.giveaways.update(
            giveaway.giveaway_id,
            min_level=self._bounded(field("niveau"), ctx.t("giveaways.form_level", maximum=LEVEL_MAX), LEVEL_MAX),
            min_voice_secs=voice,
            min_messages=self._bounded(field("messages"), ctx.t("giveaways.form_messages"), MESSAGES_MAX),
            min_days=self._bounded(field("anciennete"), ctx.t("giveaways.form_days", maximum=DAYS_MAX), DAYS_MAX),
        )
        await self._saved(ctx, updated, ctx.t("giveaways.conditions_saved"))

    async def route_weights(self, ctx: Context, parts: list[str]) -> None:
        giveaway = await self._editable(ctx, parts)
        if not giveaway.bonuses:
            raise InvalidArgument("giveaways.no_bonuses")
        names = {role["id"]: role["name"] for role in await self.guilds.roles(ctx.guild_id)}
        fields = [
            text_field(f"r{index}", ctx.t("giveaways.form_weight", role=clip(names.get(role_id, role_id), 30)), max_length=2, value=str(weight))
            for index, (role_id, weight) in enumerate(giveaway.bonuses)
        ]
        await ctx.modal(modal(ctx.pid("gwa", "wsave", giveaway.giveaway_id), ctx.t("giveaways.edit_weights"), *fields))

    async def route_weights_save(self, ctx: Context, parts: list[str]) -> None:
        giveaway = await self._editable(ctx, parts)
        field = self._field(ctx)
        weights: list[tuple[str, int]] = []
        for index, (role_id, _) in enumerate(giveaway.bonuses):
            raw = field(f"r{index}").strip()
            if not raw.isdigit():
                raise InvalidArgument("giveaways.bad_weight", minimum=2, maximum=10)
            weights.append((role_id, int(raw)))
        updated = self.giveaways.set_bonuses(giveaway.giveaway_id, weights)
        await self._saved(ctx, updated, ctx.t("giveaways.weights_saved"))

    async def route_publish(self, ctx: Context, parts: list[str]) -> None:
        giveaway = await self._editable(ctx, parts)
        if giveaway.status != "draft":
            raise InvalidArgument("giveaways.not_draft")
        await self._postable(ctx, giveaway.channel_id)
        preview = dataclasses.replace(giveaway, status="active", ends_at=self.now() + giveaway.duration_secs)
        panel = self.public_panel(preview)
        message = await self.outbox.send(giveaway.channel_id, "", embeds=panel.embeds, components=panel.rows, allowed=AllowedMentions.nobody())
        try:
            published = self.giveaways.publish(giveaway.giveaway_id, str(message["id"]))
        except NexError:
            await self._drop_message(giveaway.channel_id, str(message["id"]))
            raise
        self.counter.done(published.giveaway_id)
        embed = notice("success", ctx.t("giveaways.published_title"), ctx.t("giveaways.published", channel=f"<#{published.channel_id}>", date=self.when(ctx.guild_id, published.ends_at)))
        await ctx.replace(Panel([embed]))

    async def _drop_message(self, channel_id: str, message_id: str) -> None:
        try:
            await self.guilds.delete_message(channel_id, message_id, None)
        except RcordApiError as error:
            self.log.info("giveaway panel %s not withdrawn: %s", message_id, error)

    async def route_discard(self, ctx: Context, parts: list[str]) -> None:
        giveaway = await self._editable(ctx, parts)
        if not self.giveaways.discard_draft(giveaway.giveaway_id):
            raise InvalidArgument("giveaways.not_draft")
        await ctx.replace(Panel([notice("info", ctx.t("giveaways.discarded"))]))

    async def route_end_now(self, ctx: Context, parts: list[str]) -> None:
        giveaway = await self._editable(ctx, parts)
        await self._end(ctx, giveaway)

    async def slash_end(self, ctx: Context, args: Args) -> None:
        await self.require_manager(ctx)
        await self._end(ctx, self._giveaway(ctx, args.integer("giveaway")))

    async def _end(self, ctx: Context, giveaway: Giveaway) -> None:
        if giveaway.status != "active":
            raise InvalidArgument("giveaways.not_running")
        draw = await self.finish(giveaway, ctx.author_id)
        if draw is None:
            raise InvalidArgument("giveaways.not_running")
        text = ctx.t("giveaways.ended_now", count=len(draw.winners), entrants=draw.entrants)
        await ctx.show(Panel([notice("success", ctx.t("giveaways.ended_title"), text)]))

    async def eligible(self, giveaway: Giveaway, *, exclude_required: bool = True) -> dict[str, int]:
        members = {entry.user_id for entry in await self.guilds.roster(giveaway.guild_id) if not entry.bot}
        roles = await self.guilds.member_role_map(giveaway.guild_id)
        found: dict[str, int] = {}
        for user_id, _ in self.giveaways.entries(giveaway.giveaway_id):
            if user_id not in members:
                continue
            held = roles.get(user_id, ())
            if exclude_required and giveaway.required_role_id and giveaway.required_role_id not in held:
                continue
            found[user_id] = entry_weight(held, giveaway.bonuses)
        return found

    async def finish(self, giveaway: Giveaway, requested_by: str | None) -> Draw | None:
        eligible = await self.eligible(giveaway)
        draw = self.giveaways.draw(giveaway.giveaway_id, eligible, self.host.randomness, requested_by)
        if draw is None:
            return None
        self.counter.forget(giveaway.giveaway_id)
        await self.announce(giveaway.giveaway_id, draw.round)
        return draw

    async def announce(self, giveaway_id: int, round_number: int) -> None:
        giveaway = self.giveaways.giveaway(giveaway_id)
        if giveaway is None:
            return
        winners = self.giveaways.winners(giveaway_id, round_number)
        lost = giveaway.message_lost or giveaway.message_id is None
        if not lost and round_number == 0 and giveaway.message_id is not None:
            panel = self.public_panel(giveaway)
            try:
                await self.outbox.edit(giveaway.channel_id, giveaway.message_id, "", embeds=panel.embeds, components=[], allowed=AllowedMentions.nobody())
            except NotFoundError:
                self.giveaways.mark_lost(giveaway_id)
                lost = True
            except RcordApiError as error:
                self.log.info("giveaway %s panel not closed: %s", giveaway_id, error)
                return
        key = "giveaways.won" if round_number == 0 else "giveaways.rerolled"
        if winners:
            text = self.guild_t(giveaway.guild_id, key, winners=" ".join(f"<@{user_id}>" for user_id in winners), prize=giveaway.prize)
        else:
            text = self.guild_t(giveaway.guild_id, "giveaways.nobody_won", prize=giveaway.prize)
        embeds: list[EmbedBuilder] = []
        if lost:
            embeds = self.public_panel(giveaway).embeds
        try:
            message = await self.outbox.send(giveaway.channel_id, text, embeds=embeds, allowed=AllowedMentions.only_users(*winners))
        except (NotFoundError, ForbiddenError) as error:
            self.log.warning("giveaway %s results could not be posted: %s", giveaway_id, error)
            self.giveaways.mark_announced(giveaway_id, round_number)
            return
        except RcordApiError as error:
            self.log.info("giveaway %s results postponed: %s", giveaway_id, error)
            return
        if lost and round_number == 0:
            self.giveaways.move_message(giveaway_id, giveaway.channel_id, str(message["id"]))
        self.giveaways.mark_announced(giveaway_id, round_number)

    async def missing(self, giveaway: Giveaway, member: MemberInfo, t: Translate, locale: str) -> list[str]:
        found: list[str] = []
        profile = self.xp.profile(giveaway.guild_id, member.user_id)
        if giveaway.min_level and profile.level < giveaway.min_level:
            found.append(t("giveaways.need_level", have=profile.level, need=giveaway.min_level))
        if giveaway.min_voice_secs and profile.voice_seconds < giveaway.min_voice_secs:
            found.append(t("giveaways.need_voice", have=fmt_dur(max(0, profile.voice_seconds), locale), need=fmt_dur(giveaway.min_voice_secs, locale)))
        if giveaway.min_messages and profile.messages < giveaway.min_messages:
            found.append(t("giveaways.need_messages", have=profile.messages, need=giveaway.min_messages))
        if giveaway.min_days:
            joined = await self.guilds.joined_at(giveaway.guild_id, member.user_id)
            days = 0 if joined is None else max(0, self.now() - joined) // 86_400
            if joined is None or days < giveaway.min_days:
                found.append(t("giveaways.need_days", have=days, need=giveaway.min_days))
        if giveaway.required_role_id and giveaway.required_role_id not in member.role_ids:
            found.append(t("giveaways.need_role", role=f"<@&{giveaway.required_role_id}>"))
        return found

    async def click_join(self, ctx: Context, parts: list[str]) -> None:
        giveaway = self._giveaway(ctx, parts[0] if parts else None)
        if giveaway.status != "active" or giveaway.ends_at <= self.now():
            raise InvalidArgument("giveaways.closed")
        member = await self.guilds.member(ctx.guild_id, ctx.author_id)
        if member is None or member.bot:
            raise InvalidArgument("giveaways.bots_excluded")
        missing = await self.missing(giveaway, member, ctx.t, ctx.locale)
        if missing:
            raise InvalidArgument("giveaways.conditions_missing", missing="\n".join(f"• {line}" for line in missing))
        weight = entry_weight(member.role_ids, giveaway.bonuses)
        added = self.giveaways.enter(giveaway.giveaway_id, ctx.author_id, weight)
        if added:
            self.counter.mark(giveaway.giveaway_id)
        chances = ctx.t("giveaways.your_weight", weight=weight) if weight > 1 else None
        title = ctx.t("giveaways.joined") if added else ctx.t("giveaways.already_in")
        await ctx.answer("", embeds=[notice("success" if added else "info", title, lines(ctx.t("giveaways.joined_text", prize=giveaway.prize), chances))], ephemeral=True, allowed=AllowedMentions.nobody())

    async def click_leave(self, ctx: Context, parts: list[str]) -> None:
        giveaway = self._giveaway(ctx, parts[0] if parts else None)
        removed = self.giveaways.leave(giveaway.giveaway_id, ctx.author_id)
        if removed:
            self.counter.mark(giveaway.giveaway_id)
        await ctx.answer("", embeds=[notice("info", ctx.t("giveaways.left") if removed else ctx.t("giveaways.not_in"))], ephemeral=True, allowed=AllowedMentions.nobody())

    async def slash_reroll(self, ctx: Context, args: Args) -> None:
        await self.require_manager(ctx)
        giveaway = self._giveaway(ctx, args.integer("giveaway"))
        await self._reroll(ctx, giveaway, args.integer("gagnants") or 1)

    async def route_reroll(self, ctx: Context, parts: list[str]) -> None:
        await self.require_manager(ctx)
        giveaway = self._giveaway(ctx, parts[0] if parts else None)
        await self._reroll(ctx, giveaway, 1)

    async def _reroll(self, ctx: Context, giveaway: Giveaway, count: int) -> None:
        if giveaway.status != "ended":
            raise InvalidArgument("giveaways.not_ended")
        eligible = await self.eligible(giveaway)
        draw = self.giveaways.reroll(giveaway.giveaway_id, set(eligible), count, self.host.randomness, ctx.author_id)
        await self.announce(giveaway.giveaway_id, draw.round)
        listed = " ".join(f"<@{user_id}>" for user_id in draw.winners)
        await ctx.show(Panel([notice("success", ctx.t("giveaways.rerolled_title"), ctx.t("giveaways.rerolled_text", winners=listed, count=len(draw.winners)))]))

    async def slash_list(self, ctx: Context, args: Args) -> None:
        await ctx.show(self.listing(ctx, args.integer("page") or 1))

    async def route_page(self, ctx: Context, parts: list[str]) -> None:
        await ctx.replace(self.listing(ctx, int(parts[0]) if parts and parts[0].lstrip("-").isdigit() else 1))

    def listing(self, ctx: Context, wanted: int) -> Panel:
        page = paginate(self.giveaways.listed_count(ctx.guild_id), wanted, LIST_PAGE)
        entries = self.giveaways.listing(ctx.guild_id, page.offset, page.size)
        if not entries:
            return Panel([card(f"{EMOJI} {ctx.t('giveaways.list_title')}", color=category_color("community"), description=ctx.t("giveaways.list_empty"))])
        rows_out: list[str] = []
        for entry in entries:
            if entry.status == "active":
                rows_out.append(ctx.t("giveaways.list_active", number=entry.giveaway_id, prize=entry.prize, date=self.when(ctx.guild_id, entry.ends_at), entries=self.giveaways.entry_count(entry.giveaway_id), channel=f"<#{entry.channel_id}>"))
            else:
                rows_out.append(ctx.t("giveaways.list_ended", number=entry.giveaway_id, prize=entry.prize, winners=len(self.giveaways.winners(entry.giveaway_id))))
        embed = card(f"{EMOJI} {ctx.t('giveaways.list_title')}", color=category_color("community"), description="\n".join(rows_out))
        choices = [Choice(clip(f"#{entry.giveaway_id} · {entry.prize}", 100), str(entry.giveaway_id), emoji=EMOJI if entry.status == "active" else "🏁") for entry in entries]
        return Panel([embed]).with_rows(
            menu(ctx.pid("gwa", "detail"), ctx.t("giveaways.pick_detail"), choices),
            pager(ctx.t, page, target=lambda number: ctx.pid("gwa", "page", number), indicator=ctx.pid("gwa", "at", page.number)),
        )

    async def route_detail(self, ctx: Context, parts: list[str]) -> None:
        picked = [] if ctx.interaction is None else list(ctx.interaction.values)
        giveaway = self._giveaway(ctx, parts[0] if parts else (picked[0] if picked else None))
        await ctx.replace(await self.detail(ctx, giveaway))

    async def detail(self, ctx: Context, giveaway: Giveaway) -> Panel:
        conditions = self.conditions(ctx.t, giveaway, ctx.locale)
        fields = [
            Field(ctx.t("giveaways.field_winners"), str(giveaway.winners), True),
            Field(ctx.t("giveaways.field_entries"), str(self.giveaways.entry_count(giveaway.giveaway_id)), True),
            Field(ctx.t("giveaways.field_channel"), f"<#{giveaway.channel_id}>", True),
            Field(ctx.t("giveaways.field_conditions"), "\n".join(f"• {line}" for line in conditions) or ctx.t("giveaways.no_conditions")),
        ]
        if giveaway.bonuses:
            fields.append(Field(ctx.t("giveaways.field_bonuses"), self.bonuses(ctx.t, giveaway)))
        manager = await self.is_manager(ctx.guild_id, ctx.author_id)
        if manager:
            shares = ticket_shares(self.giveaways.entries(giveaway.giveaway_id))
            if shares:
                fields.append(Field(ctx.t("giveaways.field_chances"), "\n".join(ctx.t("giveaways.chance_line", user=f"<@{user}>", weight=weight, share=f"{share * 100:.1f}") for user, weight, share in shares[:SHARES_SHOWN])))
        if giveaway.status == "ended":
            winners = self.giveaways.winners(giveaway.giveaway_id)
            fields.insert(0, Field(ctx.t("giveaways.field_won_by"), " ".join(f"<@{user_id}>" for user_id in winners[:WINNERS_SHOWN]) or ctx.t("giveaways.no_winner")))
        embed = card(f"{EMOJI} #{giveaway.giveaway_id} · {giveaway.prize}", color=category_color("community"), fields=fields)
        actions = [button("secondary", ctx.pid("gwa", "page", 1), ctx.t("kit.back"))]
        if manager and giveaway.status == "ended":
            actions.insert(0, button("primary", ctx.pid("gwa", "reroll", giveaway.giveaway_id), ctx.t("giveaways.reroll_one"), emoji="🎲"))
        if manager and giveaway.status == "active":
            actions.insert(0, button("primary", ctx.pid("gwa", "manage", giveaway.giveaway_id), ctx.t("giveaways.manage"), emoji="⚙️"))
        return Panel([embed]).with_rows(buttons(*actions))

    async def route_manage(self, ctx: Context, parts: list[str]) -> None:
        giveaway = await self._editable(ctx, parts)
        await ctx.replace(await self.builder(ctx, giveaway))

    async def complete(self, ctx: Context, option: str, typed: str) -> list[CommandChoice]:
        command = ctx.command.path[-1] if ctx.command is not None else ""
        statuses = ("ended",) if command == "reroll" else ("active",)
        needle = typed.strip().lstrip("#")
        found = self.giveaways.search(ctx.guild_id, needle, statuses, CHOICES_MAX)
        return [{"name": clip(f"#{entry.giveaway_id} · {entry.prize}", 100), "value": entry.giveaway_id} for entry in found]

    async def sweep(self) -> None:
        for giveaway in self.giveaways.due(self.now()):
            try:
                await self.finish(giveaway, None)
            except RcordApiError as error:
                self.log.info("giveaway %s draw postponed: %s", giveaway.giveaway_id, error)
        for giveaway_id, round_number in self.giveaways.pending_draws():
            await self.announce(giveaway_id, round_number)
        for giveaway_id in self.counter.ready():
            await self.refresh(giveaway_id)

    async def refresh(self, giveaway_id: int) -> None:
        self.counter.done(giveaway_id)
        giveaway = self.giveaways.giveaway(giveaway_id)
        if giveaway is None or giveaway.status != "active" or giveaway.message_id is None or giveaway.message_lost:
            return
        panel = self.public_panel(giveaway)
        try:
            await self.outbox.edit(giveaway.channel_id, giveaway.message_id, "", embeds=panel.embeds, components=panel.rows, allowed=AllowedMentions.nobody())
        except NotFoundError:
            self.giveaways.mark_lost(giveaway_id)
        except RcordApiError as error:
            self.log.info("giveaway %s counter not refreshed: %s", giveaway_id, error)
            self.counter.mark(giveaway_id)

    async def section_panel(self, ctx: Context, note: str | None = None) -> Panel:
        settings = self.community.settings(ctx.guild_id)
        fields = [
            Field(ctx.t("giveaways.field_manager_role"), f"<@&{settings.giveaway_role_id}>" if settings.giveaway_role_id else ctx.t("giveaways.manager_default")),
            Field(ctx.t("giveaways.field_running"), str(self.giveaways.active_count(ctx.guild_id)), True),
        ]
        embeds: list[EmbedBuilder] = []
        if note:
            embeds.append(notice("success", ctx.t("config.saved"), note))
        embeds.append(card(f"{EMOJI} {ctx.t('config.sections.giveaways')}", color=category_color("community"), description=ctx.t("giveaways.section_text"), fields=fields))
        return Panel(
            embeds,
            [role_menu(ctx.pid("gwc", "role"), ctx.t("giveaways.pick_manager_role"), current=[settings.giveaway_role_id] if settings.giveaway_role_id else [], min_values=0)],
        ).with_rows(buttons(button("secondary", ctx.pid("cfg", "home"), ctx.t("kit.back"))))

    async def route_manager_role(self, ctx: Context, parts: list[str]) -> None:
        await ctx.require(Permissions.MANAGE_GUILD)
        picked = [] if ctx.interaction is None else list(ctx.interaction.values)
        role_id = picked[0] if picked else None
        if role_id == ctx.guild_id:
            raise InvalidArgument("giveaways.everyone_role")
        self.community.update(ctx.guild_id, giveaway_role_id=role_id)
        await ctx.replace(await self.section_panel(ctx, ctx.t("giveaways.manager_set", role=f"<@&{role_id}>") if role_id else ctx.t("giveaways.manager_cleared")))

    def summary(self, ctx: Context) -> str:
        return ctx.t("giveaways.summary", count=self.giveaways.active_count(ctx.guild_id))


def fmt_compact(seconds: int) -> str:
    days, rest = divmod(max(0, seconds), 86_400)
    hours, rest = divmod(rest, 3_600)
    minutes = rest // 60
    parts = [f"{value}{unit}" for value, unit in ((days, "j"), (hours, "h"), (minutes, "m")) if value]
    return " ".join(parts) or "0m"


def setup(host: Host) -> None:
    cog = GiveawaysCog(host)
    registry = host.registry
    giveaway_param = Param("giveaway", "integer", required=True, autocomplete=True, min_value=1)
    registry.add(
        Command(
            ("giveaway", "creer"),
            cog.slash_create,
            (
                Param("prix", "text", required=True, max_length=PRIZE_MAX),
                Param("duree", "duration", required=True),
                Param("gagnants", "integer", required=True, min_value=1, max_value=WINNERS_MAX),
                Param("salon", "channel"),
                Param("niveau", "integer", min_value=0, max_value=LEVEL_MAX),
                Param("vocal", "duration"),
                Param("messages", "integer", min_value=0, max_value=MESSAGES_MAX),
                Param("anciennete", "integer", min_value=0, max_value=DAYS_MAX),
                Param("role", "role"),
            ),
            cooldown=5.0,
        )
    )
    registry.add(Command(("giveaway", "modifier"), cog.slash_edit, (giveaway_param,), cooldown=3.0, completer=cog.complete))
    registry.add(Command(("giveaway", "end"), cog.slash_end, (giveaway_param,), cooldown=5.0, completer=cog.complete))
    registry.add(Command(("giveaway", "list"), cog.slash_list, (Param("page", "integer", min_value=1, max_value=1000),), cooldown=3.0))
    registry.add(Command(("giveaway", "reroll"), cog.slash_reroll, (giveaway_param, Param("gagnants", "integer", min_value=1, max_value=WINNERS_MAX)), cooldown=5.0, completer=cog.complete))
    registry.route("gwa:req", cog.route_required)
    registry.route("gwa:bonus", cog.route_bonus)
    registry.route("gwa:edit", cog.route_edit, answer="modal")
    registry.route("gwa:editsave", cog.route_edit_save)
    registry.route("gwa:cond", cog.route_conditions, answer="modal")
    registry.route("gwa:condsave", cog.route_conditions_save)
    registry.route("gwa:weights", cog.route_weights, answer="modal")
    registry.route("gwa:wsave", cog.route_weights_save)
    registry.route("gwa:publish", cog.route_publish)
    registry.route("gwa:discard", cog.route_discard)
    registry.route("gwa:endnow", cog.route_end_now, answer="reply")
    registry.route("gwa:page", cog.route_page)
    registry.route("gwa:detail", cog.route_detail)
    registry.route("gwa:manage", cog.route_manage)
    registry.route("gwa:reroll", cog.route_reroll, answer="reply")
    registry.route("gwc:role", cog.route_manager_role)
    registry.public_route("gw:join", cog.click_join, answer="reply", cooldown=3.0)
    registry.public_route("gw:leave", cog.click_leave, answer="reply", cooldown=3.0)
    host.events.every("giveaway sweep", SWEEP_EVERY, cog.sweep)
    host.sections.add(ConfigSection("giveaways", EMOJI, "community", cog.section_panel, cog.summary))
