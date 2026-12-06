from __future__ import annotations

import asyncio
from typing import Final

from rcord_bot import ForbiddenError, NotFoundError, Permissions, RcordApiError
from rcord_bot.builders import EmbedBuilder

from ..core.commands import Context
from ..core.community import CHANNEL_NAME_MAX, TEMPLATE_MAX, channel_name, merge_overwrite
from ..core.errors import InvalidArgument, NexError
from ..core.events import VoiceChange
from ..core.guilds import ChannelInfo, OverwriteKind
from ..core.host import Host
from ..core.mentions import AllowedMentions
from ..core.permissions import hierarchy_problem
from ..core.sections import ConfigSection
from ..core.tempvoice_gaps import SERVER_BITS, gap_text, tempvoice_gaps
from ..core.tempvoice_store import HUBS_MAX, LIMIT_MAX, TempChannel, TempVoiceStore
from ..ui import Field, Panel, button, buttons, card, category_color, channel_menu, modal, notice, public_id, text_field, user_menu

NAME = "tempvoice"
EMOJI: Final = "🔊"
VIEW: Final = Permissions.VIEW_CHANNEL
CONNECT: Final = Permissions.CONNECT
SPEAK: Final = Permissions.SPEAK
SEND: Final = Permissions.SEND_MESSAGES
GUILD_BITS: Final = SERVER_BITS
BOT_BITS: Final = VIEW | CONNECT | SPEAK | SEND | Permissions.MOVE_MEMBERS
OWNER_BITS: Final = VIEW | CONNECT | SPEAK | SEND
OWNER_ONLY: Final = SPEAK
TEXT_BITS: Final = VIEW | SEND
GRACE: Final = 15
SWEEP_EVERY: Final = 30.0
STALE_CREATING: Final = 120
REFUSAL_EVERY: Final = 3600


class TempVoiceCog:
    def __init__(self, host: Host) -> None:
        self.host = host
        self.services = host.services
        self.tv = TempVoiceStore(host.services.store)
        self.access = host.services.access
        self.guilds = host.services.access.guilds
        self.outbox = host.services.outbox
        self.catalog = host.services.catalog
        self.clock = host.services.clock
        self.locks: dict[str, asyncio.Lock] = {}
        self.empty_since: dict[int, float] = {}
        self.refused: dict[tuple[str, str], float] = {}
        self.blocked: dict[str, float] = {}
        self.blocked_members: dict[tuple[str, str], float] = {}
        self.log = host.services.log.getChild("tempvoice")

    def guild_t(self, guild_id: str, key: str, **values: object) -> str:
        return self.catalog.text(self.services.store.settings(guild_id).locale, key, **values)

    def lock(self, guild_id: str) -> asyncio.Lock:
        found = self.locks.get(guild_id)
        if found is None:
            found = self.locks[guild_id] = asyncio.Lock()
        return found

    async def occupants(self, guild_id: str) -> dict[str, list[str]]:
        found: dict[str, list[str]] = {}
        for entry in await self.guilds.voice_members(guild_id):
            if not entry.bot:
                found.setdefault(entry.channel_id, []).append(entry.user_id)
        return found

    async def voice_changed(self, event: VoiceChange) -> None:
        if not self.tv.hubs(event.guild_id) and not self.tv.count(event.guild_id):
            return
        async with self.lock(event.guild_id):
            if event.channel_id is not None and not event.bot and self.tv.is_hub(event.guild_id, event.channel_id):
                await self.spawn(event.guild_id, event.user_id, event.channel_id)
            await self.reconcile(event.guild_id, live=True)

    async def spawn(self, guild_id: str, user_id: str, hub_id: str) -> None:
        reason = self.guild_t(guild_id, "tempvoice.audit_create")
        existing = self.tv.by_owner(guild_id, user_id)
        if existing is not None:
            if existing.status == "active" and existing.channel_id is not None:
                try:
                    await self.guilds.move_member(guild_id, user_id, existing.channel_id, reason)
                except RcordApiError as error:
                    self.log.info("owner %s not brought back to %s: %s", user_id, existing.channel_id, error)
            return
        if await self.access.bot_missing(guild_id, GUILD_BITS):
            await self.report_blocked(guild_id, user_id, None)
            return
        roles = await self.guilds.roles(guild_id)
        bot = await self.access.standing(guild_id, self.guilds.bot_id)
        target = await self.access.standing(guild_id, user_id)
        problem = hierarchy_problem(bot, target, bot, roles, guild_id)
        if problem is not None:
            self.log.info("member %s of %s cannot be moved by Nex: %s", user_id, guild_id, problem)
            await self.explain_refusal(guild_id, user_id)
            return
        member = await self.guilds.member(guild_id, user_id)
        if member is None or member.bot:
            return
        settings = self.tv.settings(guild_id)
        channels = await self.guilds.channels(guild_id)
        hub = next((entry for entry in channels if entry.channel_id == hub_id), None)
        parent = settings.category_id if settings.category_id and any(entry.channel_id == settings.category_id and entry.kind == "category" for entry in channels) else (hub.parent_id if hub else None)
        temp = self.tv.reserve(guild_id, hub_id, user_id, settings.user_limit)
        if temp is None:
            return
        name = channel_name(settings.name_template, member.name, await self.shared_activities(guild_id, user_id, settings.name_template))
        voice: ChannelInfo | None = None
        text: ChannelInfo | None = None
        try:
            voice = await self.guilds.create_voice_channel(guild_id, name, parent, settings.user_limit, reason)
            self.tv.set_channel(temp.temp_id, voice.channel_id)
            await self.guilds.set_overwrite(voice.channel_id, self.guilds.bot_id, "member", BOT_BITS, 0, reason)
            await self.guilds.set_overwrite(voice.channel_id, user_id, "member", OWNER_BITS, 0, reason)
            await self.guilds.move_member(guild_id, user_id, voice.channel_id, reason)
            if settings.private_text:
                text = await self.guilds.create_channel(guild_id, name, parent, reason)
                self.tv.set_text(temp.temp_id, text.channel_id)
                await self.guilds.set_overwrite(text.channel_id, self.guilds.bot_id, "member", TEXT_BITS, 0, reason)
                await self.guilds.set_overwrite(text.channel_id, user_id, "member", TEXT_BITS, 0, reason)
                await self.guilds.set_overwrite(text.channel_id, guild_id, "role", 0, VIEW, reason)
            active = self.tv.activate(temp.temp_id)
        except (RcordApiError, NexError) as error:
            self.log.warning("temporary voice for %s in %s failed: %s", user_id, guild_id, error)
            await self.compensate(temp.temp_id, voice.channel_id if voice else None, text.channel_id if text else None, reason)
            if isinstance(error, ForbiddenError):
                await self.report_blocked(guild_id, user_id, error)
            return
        await self.post_panel(active)

    async def report_blocked(self, guild_id: str, user_id: str, error: ForbiddenError | None) -> None:
        gaps = await tempvoice_gaps(self.access, self.tv, guild_id) or []
        wanted = "; ".join(f"{'server' if gap.channel_id is None else 'channel ' + gap.channel_id}: {', '.join(gap.names)}" for gap in gaps)
        refusal = "" if error is None else f" (the server answered 403: {error})"
        self.log.warning("temporary voice of %s blocked for member %s: Nex lacks %s%s; see /config diagnostic", guild_id, user_id, wanted or "no permission it can name, check the overwrites of the hub and of its category", refusal)
        now = self.clock()
        last = self.blocked.get(guild_id)
        if last is None or now - last >= REFUSAL_EVERY:
            self.blocked[guild_id] = now

            def t(key: str, **values: object) -> str:
                return self.guild_t(guild_id, key, **values)

            detail = "\n".join(f"• {gap_text(t, gap)}" for gap in gaps) or f"• {t('tempvoice.gap_unknown')}"
            await self.services.sanctions.log_embed(guild_id, notice("warning", t("tempvoice.blocked_title"), t("tempvoice.blocked_text", member=f"<@{user_id}>", detail=detail)))
        told = self.blocked_members.get((guild_id, user_id))
        if told is None or now - told >= REFUSAL_EVERY:
            self.blocked_members[(guild_id, user_id)] = now
            guild = await self.guilds.guild_name(guild_id)
            await self.outbox.dm(user_id, self.catalog.text(self.services.locale_for(guild_id, user_id), "tempvoice.dm_blocked", guild=guild))

    async def explain_refusal(self, guild_id: str, user_id: str) -> None:
        now = self.clock()
        last = self.refused.get((guild_id, user_id))
        if last is not None and now - last < REFUSAL_EVERY:
            return
        self.refused[(guild_id, user_id)] = now
        guild = await self.guilds.guild_name(guild_id)
        await self.outbox.dm(user_id, self.catalog.text(self.services.locale_for(guild_id, user_id), "tempvoice.dm_cannot_move", guild=guild))

    async def compensate(self, temp_id: int, voice_id: str | None, text_id: str | None, reason: str) -> None:
        for channel_id in (text_id, voice_id):
            if channel_id is None:
                continue
            try:
                await self.guilds.delete_channel(channel_id, reason)
            except NotFoundError:
                continue
            except RcordApiError as error:
                self.log.warning("temporary channel %s left behind: %s", channel_id, error)
        self.tv.forget(temp_id)
        self.empty_since.pop(temp_id, None)

    def control_panel(self, temp: TempChannel) -> Panel:
        locale = self.services.store.settings(temp.guild_id).locale

        def t(key: str, **values: object) -> str:
            return self.catalog.text(locale, key, **values)

        limit = temp.user_limit
        fields = [
            Field(t("tempvoice.field_owner"), f"<@{temp.owner_id}>", True),
            Field(t("tempvoice.field_access"), t("tempvoice.locked") if temp.locked else t("tempvoice.unlocked"), True),
            Field(t("tempvoice.field_visibility"), t("tempvoice.hidden") if temp.hidden else t("tempvoice.visible"), True),
            Field(t("tempvoice.field_voices"), t("tempvoice.muted") if temp.muted else t("tempvoice.unmuted"), True),
            Field(t("tempvoice.field_limit"), t("tempvoice.limit_none") if limit == 0 else str(limit), True),
        ]
        embed = card(f"{EMOJI} {t('tempvoice.panel_title')}", color=category_color("community"), description=t("tempvoice.panel_intro", channel=f"<#{temp.channel_id}>"), fields=fields, footer=t("tempvoice.panel_footer"))
        tid = temp.temp_id
        return Panel([embed]).with_rows(
            buttons(
                button("secondary", public_id("tv", "lock", tid), t("tempvoice.unlock") if temp.locked else t("tempvoice.lock"), emoji="🔓" if temp.locked else "🔒"),
                button("secondary", public_id("tv", "hide", tid), t("tempvoice.show") if temp.hidden else t("tempvoice.hide"), emoji="👁️" if temp.hidden else "🙈"),
                button("secondary", public_id("tv", "mute", tid), t("tempvoice.unmute_all") if temp.muted else t("tempvoice.mute_all"), emoji="🎙️" if temp.muted else "🔇"),
            ),
            buttons(
                button("primary", public_id("tv", "limit", tid), t("tempvoice.set_limit"), emoji="👥"),
                button("primary", public_id("tv", "rename", tid), t("tempvoice.rename"), emoji="✏️"),
                button("primary", public_id("tv", "give", tid), t("tempvoice.transfer"), emoji="👑"),
            ),
        )

    async def post_panel(self, temp: TempChannel) -> None:
        channel_id = temp.text_channel_id or temp.channel_id
        if channel_id is None:
            return
        panel = self.control_panel(temp)
        try:
            message = await self.outbox.send(channel_id, f"<@{temp.owner_id}>", embeds=panel.embeds, components=panel.rows, allowed=AllowedMentions.only_users(temp.owner_id))
        except RcordApiError as error:
            self.log.info("control panel of %s not posted: %s", channel_id, error)
            return
        self.tv.set_panel(temp.temp_id, channel_id, str(message["id"]))

    async def refresh_panel(self, temp: TempChannel) -> None:
        if temp.panel_channel_id is None or temp.panel_message_id is None:
            return
        panel = self.control_panel(temp)
        try:
            await self.outbox.edit(temp.panel_channel_id, temp.panel_message_id, f"<@{temp.owner_id}>", embeds=panel.embeds, components=panel.rows, allowed=AllowedMentions.only_users(temp.owner_id))
        except RcordApiError as error:
            self.log.info("control panel of %s not refreshed: %s", temp.temp_id, error)

    async def reconcile(self, guild_id: str, *, live: bool) -> None:
        temps = [temp for temp in self.tv.of_guild(guild_id) if temp.status == "active"]
        if not temps:
            return
        present = {entry.channel_id for entry in await self.guilds.channels(guild_id)}
        occupants = await self.occupants(guild_id)
        now = self.clock()
        for temp in temps:
            if temp.channel_id is None or temp.channel_id not in present:
                await self.retire(temp)
                continue
            people = occupants.get(temp.channel_id, [])
            if people:
                self.empty_since.pop(temp.temp_id, None)
                if temp.text_channel_id is not None and temp.text_channel_id in present:
                    await self.sync_text(temp, people)
                continue
            if now - temp.created_at < GRACE:
                continue
            if live:
                await self.retire(temp)
                continue
            first = self.empty_since.setdefault(temp.temp_id, now)
            if now - first >= GRACE:
                await self.retire(temp)

    async def retire(self, temp: TempChannel) -> None:
        reason = self.guild_t(temp.guild_id, "tempvoice.audit_delete")
        for channel_id in (temp.text_channel_id, temp.channel_id):
            if channel_id is None:
                continue
            try:
                await self.guilds.delete_channel(channel_id, reason)
            except NotFoundError:
                continue
            except RcordApiError as error:
                self.log.warning("temporary channel %s not deleted yet: %s", channel_id, error)
                return
        self.tv.forget(temp.temp_id)
        self.empty_since.pop(temp.temp_id, None)

    async def sync_text(self, temp: TempChannel, people: list[str]) -> None:
        text_id = temp.text_channel_id
        if text_id is None:
            return
        reason = self.guild_t(temp.guild_id, "tempvoice.audit_sync")
        overwrites = await self.guilds.overwrites(text_id)
        held = {entry.target_id for entry in overwrites if entry.kind == "member"}
        keep = {*people, self.guilds.bot_id, temp.owner_id}
        try:
            for user_id in people:
                if user_id not in held:
                    await self.guilds.set_overwrite(text_id, user_id, "member", TEXT_BITS, 0, reason)
            for entry in overwrites:
                if entry.kind == "member" and entry.target_id not in keep:
                    await self.guilds.remove_overwrite(text_id, entry.target_id, "member", reason)
        except RcordApiError as error:
            self.log.info("private text of %s not synchronised: %s", temp.temp_id, error)

    async def sweep(self) -> None:
        stale_before = int(self.clock()) - STALE_CREATING
        for stale in self.tv.stale_creating(stale_before):
            await self.compensate(stale.temp_id, stale.channel_id, stale.text_channel_id, self.guild_t(stale.guild_id, "tempvoice.audit_delete"))
        for guild_id in self.tv.guilds():
            async with self.lock(guild_id):
                try:
                    await self.reconcile(guild_id, live=False)
                except RcordApiError as error:
                    self.log.info("temporary voice of %s not reconciled: %s", guild_id, error)

    async def merge(self, channel_id: str, target_id: str, kind: OverwriteKind, reason: str, *, grant: int = 0, refuse: int = 0, lift: int = 0, drop: int = 0) -> None:
        current = next((entry for entry in await self.guilds.overwrites(channel_id) if entry.target_id == target_id and entry.kind == kind), None)
        before = (current.allow, current.deny) if current is not None else (0, 0)
        allow, deny = merge_overwrite(before[0], before[1], grant=grant, refuse=refuse, lift=lift, drop=drop)
        if (allow, deny) == before:
            return
        if allow == 0 and deny == 0:
            await self.guilds.remove_overwrite(channel_id, target_id, kind, reason)
            return
        await self.guilds.set_overwrite(channel_id, target_id, kind, allow, deny, reason)

    async def _controlled(self, ctx: Context, parts: list[str]) -> TempChannel:
        temp = self.tv.temp(int(parts[0])) if parts and parts[0].isdigit() else None
        if temp is None or temp.guild_id != ctx.guild_id or temp.status != "active" or temp.channel_id is None:
            raise InvalidArgument("tempvoice.gone")
        if temp.owner_id != ctx.author_id and not await self.access.has_any(ctx.guild_id, ctx.author_id, (Permissions.MANAGE_CHANNELS,)):
            raise InvalidArgument("tempvoice.owner_only", owner=f"<@{temp.owner_id}>")
        return temp

    async def _protect_present(self, temp: TempChannel, bits: int, reason: str) -> None:
        if temp.channel_id is None:
            return
        people = (await self.occupants(temp.guild_id)).get(temp.channel_id, [])
        for user_id in people:
            if user_id != temp.owner_id:
                await self.merge(temp.channel_id, user_id, "member", reason, grant=bits)

    async def _toggle(self, ctx: Context, parts: list[str], flag: str, bits: int, protect: bool) -> None:
        temp = await self._controlled(ctx, parts)
        channel_id = temp.channel_id
        assert channel_id is not None
        current = {"locked": temp.locked, "hidden": temp.hidden, "muted": temp.muted}[flag]
        reason = ctx.t(f"tempvoice.audit_{flag}")
        if current:
            await self.merge(channel_id, ctx.guild_id, "role", reason, lift=bits)
        else:
            if protect:
                await self._protect_present(temp, bits, reason)
            await self.merge(channel_id, ctx.guild_id, "role", reason, refuse=bits)
        updated = self.tv.set_flag(temp.temp_id, flag, not current)
        await ctx.replace(self.control_panel(updated))

    async def click_lock(self, ctx: Context, parts: list[str]) -> None:
        await self._toggle(ctx, parts, "locked", CONNECT, True)

    async def click_hide(self, ctx: Context, parts: list[str]) -> None:
        await self._toggle(ctx, parts, "hidden", VIEW, True)

    async def click_mute(self, ctx: Context, parts: list[str]) -> None:
        await self._toggle(ctx, parts, "muted", SPEAK, False)

    async def click_limit(self, ctx: Context, parts: list[str]) -> None:
        temp = await self._controlled(ctx, parts)
        await ctx.modal(
            modal(
                public_id("tv", "limitsave", temp.temp_id),
                ctx.t("tempvoice.set_limit"),
                text_field("limite", ctx.t("tempvoice.form_limit", maximum=LIMIT_MAX), max_length=2, value=str(temp.user_limit), placeholder="0"),
            )
        )

    async def submit_limit(self, ctx: Context, parts: list[str]) -> None:
        temp = await self._controlled(ctx, parts)
        raw = ("" if ctx.interaction is None else (ctx.interaction.field("limite") or "")).strip()
        if not raw.isdigit() or not 0 <= int(raw) <= LIMIT_MAX:
            raise InvalidArgument("errors.out_of_range", name=ctx.t("tempvoice.field_limit"), low=0, high=LIMIT_MAX)
        assert temp.channel_id is not None
        await self.guilds.edit_channel(temp.channel_id, user_limit=int(raw), reason=ctx.t("tempvoice.audit_limit"))
        await ctx.replace(self.control_panel(self.tv.set_limit(temp.temp_id, int(raw))))

    async def click_rename(self, ctx: Context, parts: list[str]) -> None:
        temp = await self._controlled(ctx, parts)
        current = next((entry.name for entry in await self.guilds.channels(ctx.guild_id) if entry.channel_id == temp.channel_id), "")
        await ctx.modal(
            modal(
                public_id("tv", "renamesave", temp.temp_id),
                ctx.t("tempvoice.rename"),
                text_field("nom", ctx.t("tempvoice.form_name", maximum=CHANNEL_NAME_MAX), max_length=TEMPLATE_MAX, value=current, placeholder=ctx.t("tempvoice.form_name_hint")),
            )
        )

    async def shared_activities(self, guild_id: str, user_id: str, template: str) -> tuple[tuple[str, str], ...]:
        if "{game}" not in template or not self.host.registry.official:
            return ()
        return await self.guilds.activities(guild_id, user_id)

    async def submit_rename(self, ctx: Context, parts: list[str]) -> None:
        temp = await self._controlled(ctx, parts)
        raw = "" if ctx.interaction is None else (ctx.interaction.field("nom") or "")
        if not raw.strip():
            raise InvalidArgument("tempvoice.bad_name", maximum=CHANNEL_NAME_MAX)
        owner = await self.guilds.member(ctx.guild_id, temp.owner_id)
        name = channel_name(raw, owner.name if owner else temp.owner_id, await self.shared_activities(ctx.guild_id, temp.owner_id, raw))
        reason = ctx.t("tempvoice.audit_rename")
        assert temp.channel_id is not None
        await self.guilds.edit_channel(temp.channel_id, name=name, reason=reason)
        if temp.text_channel_id is not None:
            try:
                await self.guilds.edit_channel(temp.text_channel_id, name=name, reason=reason)
            except RcordApiError as error:
                self.log.info("private text of %s not renamed: %s", temp.temp_id, error)
        await ctx.replace(self.control_panel(temp))

    async def click_give(self, ctx: Context, parts: list[str]) -> None:
        temp = await self._controlled(ctx, parts)
        embed = card(f"👑 {ctx.t('tempvoice.transfer')}", color=category_color("community"), description=ctx.t("tempvoice.transfer_text"))
        await ctx.show(Panel([embed], [user_menu(ctx.pid("tvo", "give", temp.temp_id), ctx.t("tempvoice.pick_owner"))]))

    async def route_give(self, ctx: Context, parts: list[str]) -> None:
        temp = await self._controlled(ctx, parts)
        picked = [] if ctx.interaction is None else list(ctx.interaction.values)
        target = picked[0] if picked else ""
        assert temp.channel_id is not None
        people = (await self.occupants(ctx.guild_id)).get(temp.channel_id, [])
        member = await self.guilds.member(ctx.guild_id, target) if target else None
        if member is None or member.bot or target == temp.owner_id or target not in people:
            raise InvalidArgument("tempvoice.target_absent", member=f"<@{target}>" if target else "?")
        reason = ctx.t("tempvoice.audit_transfer")
        moved = self.tv.transfer(temp.temp_id, target)
        await self.merge(temp.channel_id, target, "member", reason, grant=OWNER_BITS)
        await self.merge(temp.channel_id, temp.owner_id, "member", reason, drop=OWNER_ONLY if temp.muted else 0)
        if temp.text_channel_id is not None:
            await self.merge(temp.text_channel_id, target, "member", reason, grant=TEXT_BITS)
        await self.refresh_panel(moved)
        await ctx.replace(Panel([notice("success", ctx.t("tempvoice.transferred", member=f"<@{target}>"))]))

    async def section_panel(self, ctx: Context, note: str | None = None) -> Panel:
        settings = self.tv.settings(ctx.guild_id)
        hubs = self.tv.hubs(ctx.guild_id)
        lacking = await self.access.bot_missing(ctx.guild_id, GUILD_BITS)
        fields = [
            Field(ctx.t("tempvoice.field_hubs"), " ".join(f"<#{hub}>" for hub in hubs) or ctx.t("tempvoice.hubs_none")),
            Field(ctx.t("tempvoice.field_template"), settings.name_template, True),
            Field(ctx.t("tempvoice.field_limit"), ctx.t("tempvoice.limit_none") if settings.user_limit == 0 else str(settings.user_limit), True),
            Field(ctx.t("tempvoice.field_text"), ctx.t("config.enabled" if settings.private_text else "config.disabled"), True),
            Field(ctx.t("tempvoice.field_category"), f"<#{settings.category_id}>" if settings.category_id else ctx.t("tempvoice.category_hub"), True),
            Field(ctx.t("tempvoice.field_active"), str(self.tv.count(ctx.guild_id)), True),
        ]
        gaps = await tempvoice_gaps(self.access, self.tv, ctx.guild_id)
        if gaps:
            fields.append(Field(ctx.t("tempvoice.field_warning"), "\n".join(f"• {gap_text(ctx.t, gap)}" for gap in gaps)))
        elif lacking:
            fields.append(Field(ctx.t("tempvoice.field_warning"), ctx.t("tempvoice.warn_permissions")))
        embeds: list[EmbedBuilder] = []
        if note:
            embeds.append(notice("success", ctx.t("config.saved"), note))
        embeds.append(card(f"{EMOJI} {ctx.t('config.sections.vocaux')}", color=category_color("community"), description=ctx.t("tempvoice.section_text", maximum=HUBS_MAX), fields=fields))
        return Panel(
            embeds,
            [
                channel_menu(ctx.pid("tvc", "hubs"), ctx.t("tempvoice.pick_hubs", maximum=HUBS_MAX), kinds=("voice",), current=hubs, min_values=0, max_values=HUBS_MAX),
                channel_menu(ctx.pid("tvc", "category"), ctx.t("tempvoice.pick_category"), kinds=("category",), current=[settings.category_id] if settings.category_id else [], min_values=0),
            ],
        ).with_rows(
            buttons(
                button("primary", ctx.pid("tvc", "template"), ctx.t("tempvoice.edit_template"), emoji="✏️"),
                button("primary", ctx.pid("tvc", "limit"), ctx.t("tempvoice.edit_limit"), emoji="👥"),
                button("secondary", ctx.pid("tvc", "text"), ctx.t("tempvoice.text_turn_off" if settings.private_text else "tempvoice.text_turn_on")),
                button("secondary", ctx.pid("cfg", "home"), ctx.t("kit.back")),
            )
        )

    async def _admin(self, ctx: Context) -> None:
        await ctx.require(Permissions.MANAGE_GUILD)

    async def route_hubs(self, ctx: Context, parts: list[str]) -> None:
        await self._admin(ctx)
        picked = [] if ctx.interaction is None else list(ctx.interaction.values)
        if picked:
            await ctx.require_bot(GUILD_BITS)
            channels = {entry.channel_id: entry for entry in await self.guilds.channels(ctx.guild_id)}
            for channel_id in picked:
                channel = channels.get(channel_id)
                if channel is None or channel.kind != "voice":
                    raise InvalidArgument("tempvoice.hub_not_voice", channel=f"<#{channel_id}>")
                if channel.generator:
                    raise InvalidArgument("tempvoice.hub_native", channel=f"<#{channel_id}>")
                if self.tv.by_channel(channel_id) is not None:
                    raise InvalidArgument("tempvoice.hub_temporary", channel=f"<#{channel_id}>")
        hubs = self.tv.set_hubs(ctx.guild_id, picked)
        await ctx.replace(await self.section_panel(ctx, ctx.t("tempvoice.hubs_set", count=len(hubs))))

    async def route_category(self, ctx: Context, parts: list[str]) -> None:
        await self._admin(ctx)
        picked = [] if ctx.interaction is None else list(ctx.interaction.values)
        category = picked[0] if picked else None
        if category is not None:
            channel = next((entry for entry in await self.guilds.channels(ctx.guild_id) if entry.channel_id == category), None)
            if channel is None or channel.kind != "category":
                raise InvalidArgument("tempvoice.not_category")
        self.tv.update(ctx.guild_id, category_id=category)
        await ctx.replace(await self.section_panel(ctx, ctx.t("tempvoice.category_set", channel=f"<#{category}>") if category else ctx.t("tempvoice.category_cleared")))

    async def route_template(self, ctx: Context, parts: list[str]) -> None:
        await self._admin(ctx)
        current = self.tv.settings(ctx.guild_id).name_template
        await ctx.modal(modal(ctx.pid("tvc", "templatesave"), ctx.t("tempvoice.edit_template"), text_field("modele", ctx.t("tempvoice.form_template"), max_length=TEMPLATE_MAX, value=current, placeholder="Salon de {user}")))

    async def route_template_save(self, ctx: Context, parts: list[str]) -> None:
        await self._admin(ctx)
        raw = "" if ctx.interaction is None else (ctx.interaction.field("modele") or "")
        updated = self.tv.update(ctx.guild_id, name_template=raw)
        sample = channel_name(updated.name_template, ctx.t("tempvoice.sample_member"))
        note = ctx.t("tempvoice.template_set", sample=sample)
        if "{game}" in updated.name_template:
            note = "\n".join((note, ctx.t("tempvoice.game_note" if self.host.registry.official else "tempvoice.game_note_unofficial")))
        await ctx.replace(await self.section_panel(ctx, note))

    async def route_limit(self, ctx: Context, parts: list[str]) -> None:
        await self._admin(ctx)
        current = self.tv.settings(ctx.guild_id).user_limit
        await ctx.modal(modal(ctx.pid("tvc", "limitsave"), ctx.t("tempvoice.edit_limit"), text_field("limite", ctx.t("tempvoice.form_limit", maximum=LIMIT_MAX), max_length=2, value=str(current), placeholder="0")))

    async def route_limit_save(self, ctx: Context, parts: list[str]) -> None:
        await self._admin(ctx)
        raw = ("" if ctx.interaction is None else (ctx.interaction.field("limite") or "")).strip()
        if not raw.isdigit():
            raise InvalidArgument("errors.out_of_range", name=ctx.t("tempvoice.field_limit"), low=0, high=LIMIT_MAX)
        updated = self.tv.update(ctx.guild_id, user_limit=int(raw))
        await ctx.replace(await self.section_panel(ctx, ctx.t("tempvoice.limit_set", limit=updated.user_limit)))

    async def route_text(self, ctx: Context, parts: list[str]) -> None:
        await self._admin(ctx)
        current = self.tv.settings(ctx.guild_id).private_text
        self.tv.update(ctx.guild_id, private_text=0 if current else 1)
        await ctx.replace(await self.section_panel(ctx, ctx.t("tempvoice.text_off" if current else "tempvoice.text_on")))

    def summary(self, ctx: Context) -> str:
        hubs = self.tv.hubs(ctx.guild_id)
        if not hubs:
            return ctx.t("tempvoice.summary_off")
        return ctx.t("tempvoice.summary", hubs=len(hubs), active=self.tv.count(ctx.guild_id))


def setup(host: Host) -> None:
    cog = TempVoiceCog(host)
    registry = host.registry
    registry.public_route("tv:lock", cog.click_lock, answer="update", cooldown=3.0)
    registry.public_route("tv:hide", cog.click_hide, answer="update", cooldown=3.0)
    registry.public_route("tv:mute", cog.click_mute, answer="update", cooldown=3.0)
    registry.public_route("tv:limit", cog.click_limit, answer="modal", cooldown=3.0)
    registry.public_route("tv:limitsave", cog.submit_limit, answer="update", cooldown=3.0)
    registry.public_route("tv:rename", cog.click_rename, answer="modal", cooldown=3.0)
    registry.public_route("tv:renamesave", cog.submit_rename, answer="update", cooldown=30.0)
    registry.public_route("tv:give", cog.click_give, answer="reply", cooldown=3.0)
    registry.route("tvo:give", cog.route_give)
    registry.route("tvc:hubs", cog.route_hubs)
    registry.route("tvc:category", cog.route_category)
    registry.route("tvc:template", cog.route_template, answer="modal")
    registry.route("tvc:templatesave", cog.route_template_save)
    registry.route("tvc:limit", cog.route_limit, answer="modal")
    registry.route("tvc:limitsave", cog.route_limit_save)
    registry.route("tvc:text", cog.route_text)
    host.events.on_voice("temporary voice", cog.voice_changed)
    host.events.every("temporary voice sweep", SWEEP_EVERY, cog.sweep)
    host.sections.add(ConfigSection("vocaux", EMOJI, "community", cog.section_panel, cog.summary))
