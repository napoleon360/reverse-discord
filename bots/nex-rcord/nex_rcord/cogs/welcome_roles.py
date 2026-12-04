from __future__ import annotations

import asyncio
from collections import OrderedDict
from collections.abc import Awaitable, Callable
from dataclasses import dataclass
from urllib.parse import urlsplit

from rcord_bot import ActionRowBuilder, ButtonBuilder, EmbedBuilder, ForbiddenError, Intents, ModalBuilder, NotFoundError, Permissions, RateLimitError, RcordApiError, SelectMenuBuilder
from rcord_bot.files import AttachmentBuilder

from ..core.assign import assignable_role
from ..core.commands import Args, Command, Context, Param, RouteHandler
from ..core.errors import InvalidArgument, NexError
from ..core.events import MemberJoin, MemberLeave, MemberVerified
from ..core.host import Host
from ..core.mentions import AllowedMentions
from ..core.parsers import fmt_dur, parse_dur, truncate
from ..core.permissions import GRANT_ROLES
from ..core.png_engine import CARD_HEIGHT, CARD_WIDTH, CardData, initials_of, load_avatar, load_image, render_card
from ..core.safe_fetch import parse_target, public_addresses, system_resolver
from ..core.sections import ConfigSection
from ..core.welcome import TEMPLATE_MAX, ordinal, render, unknown_variables
from ..core.welcome_store import AUTOROLE_MODES, AUTOROLES_MAX, PANEL_ROLES_MAX, PANELS_MAX, Autorole, PendingRole, RolePanel, WelcomeSettings, WelcomeStore
from ..ui import (
    Choice,
    Field,
    Panel,
    back_button,
    button,
    buttons,
    card,
    category_color,
    channel_menu,
    clip,
    close_button,
    lines,
    menu,
    modal,
    notice,
    public_id,
    role_menu,
    text_field,
)

NAME = "welcome_roles"
MANAGE_GUILD = Permissions.MANAGE_GUILD
MODES: tuple[str, ...] = ("text", "embed", "card")
MODE_SLUGS: dict[str, str] = {"texte": "text", "embed": "embed", "carte": "card"}
AUTOROLE_SLUGS: dict[str, str] = {"immediat": "immediate", "differe": "delayed", "apres-captcha": "captcha", "apres-reglement": "rules"}
MASS_ACTIONS: tuple[str, ...] = ("ajouter", "retirer", "arreter")
MASS_TARGETS: tuple[str, ...] = ("tous", "humains", "robots")
DELAY_MIN = 60
DELAY_MAX = 7 * 86_400
COUNT_REFRESH = 600.0
PREVIEW_SECONDS = 600.0
PENDING_EVERY = 15.0
RULES_COOLDOWN = 10.0
PANEL_COOLDOWN = 3.0
RULES_TITLE_MAX = 200
RULES_BODY_MAX = 4_000
PANEL_TITLE_MAX = 100
PANEL_TEXT_MAX = 1_000
DM_MAX = 1_500
MASS_RETRIES = 5
SLASH_TEXT_MAX = 1_000
NAMES_MAX = 50_000
ON = chr(0x2705)
OFF = chr(0x26D4)
WARN_MARK = chr(0x26A0) + chr(0xFE0F)
JOIN_EMOJI = "\U0001F6EC"
LEAVE_EMOJI = "\U0001F6EB"
AUTOROLE_EMOJI = "\U0001F3F7️"
RULES_EMOJI = "\U0001F4DC"
PANEL_EMOJI = "\U0001F39B️"
AVATAR_SIZE = 172
KindRoute = Callable[[Context, list[str], str], Awaitable[None]]


def for_kind(handler: KindRoute, kind: str) -> RouteHandler:
    async def run(ctx: Context, parts: list[str]) -> None:
        await handler(ctx, parts, kind)

    return run


@dataclass(frozen=True)
class Sample:
    user_id: str
    name: str
    avatar_url: str | None


@dataclass
class MassReport:
    done: int = 0
    skipped: int = 0
    failed: int = 0
    stopped: str | None = None


class WelcomeCog:
    def __init__(self, host: Host) -> None:
        self.host = host
        self.services = host.services
        self.store = host.services.store
        self.welcome = WelcomeStore(self.store)
        self.access = host.services.access
        self.guilds = self.access.guilds
        self.outbox = host.services.outbox
        self.sanctions = host.services.sanctions
        self.catalog = host.services.catalog
        self.clock = host.services.clock
        self.events = host.events
        self.log = host.services.log.getChild("welcome")
        self.counts: dict[str, tuple[int, float]] = {}
        self.names: OrderedDict[tuple[str, str], str] = OrderedDict()
        self.mass_tasks: dict[str, asyncio.Task[None]] = {}
        self.awaiting: OrderedDict[tuple[str, str], Sample | None] = OrderedDict()
        base = urlsplit(host.bot.rest.base_url)
        self.instance_origin = f"{base.scheme}://{base.netloc}".lower()

    def locale(self, guild_id: str) -> str:
        return self.sanctions.guild_locale(guild_id)

    def text(self, guild_id: str, key: str, **values: object) -> str:
        return self.catalog.text(self.locale(guild_id), key, **values)

    async def member_count(self, guild_id: str, change: int) -> int:
        cached = self.counts.get(guild_id)
        now = self.clock()
        if cached is None or now - cached[1] > COUNT_REFRESH:
            roster = await self.guilds.roster(guild_id)
            for entry in roster:
                self.remember(guild_id, entry.user_id, entry.display_name)
            count = len(roster)
        else:
            count = max(0, cached[0] + change)
        self.counts[guild_id] = (count, now if cached is None or now - cached[1] > COUNT_REFRESH else cached[1])
        return count

    def remember(self, guild_id: str, user_id: str, name: str) -> None:
        key = (guild_id, user_id)
        self.names[key] = name
        self.names.move_to_end(key)
        while len(self.names) > NAMES_MAX:
            self.names.popitem(last=False)

    def template(self, guild_id: str, kind: str, settings: WelcomeSettings) -> str:
        custom = settings.join_text if kind == "join" else settings.leave_text
        return custom or self.text(guild_id, f"welcome.default_{kind}")

    async def image_bytes(self, reference: str | None) -> bytes | None:
        if not reference:
            return None
        text = reference.strip()
        if text.lower().startswith(self.instance_origin + "/"):
            text = text[len(self.instance_origin) :]
        if text.startswith("/"):
            return await self.guilds.instance_image(text.split("?", 1)[0])
        return await asyncio.to_thread(self.host.fetch, text)

    async def card_file(self, guild_id: str, kind: str, sample: Sample, line: str, count: int, background: str | None) -> AttachmentBuilder:
        locale = self.locale(guild_id)
        server = await self.guilds.guild_name(guild_id)
        avatar_data = await self.image_bytes(sample.avatar_url)
        background_data = await self.image_bytes(background)
        avatar = None if avatar_data is None else await asyncio.to_thread(load_avatar, avatar_data, AVATAR_SIZE)
        backdrop = None if background_data is None else await asyncio.to_thread(load_image, background_data, CARD_WIDTH, CARD_HEIGHT)
        data = CardData(
            title=self.catalog.text(locale, f"welcome.card_{kind}_title"),
            subtitle=sample.name,
            lines=(truncate(line, 120), self.catalog.text(locale, f"welcome.card_{kind}_count", server=server, number=ordinal(count, locale), count=count)),
            initials=initials_of(sample.name),
            avatar=avatar,
            accent=(92, 148, 13),
            background=backdrop,
        )
        image = await asyncio.to_thread(render_card, data)
        return AttachmentBuilder(image, name=f"{kind}.png", description=self.catalog.text(locale, f"welcome.card_{kind}_alt", member=sample.name))

    async def compose(self, guild_id: str, kind: str, settings: WelcomeSettings, sample: Sample, count: int) -> tuple[str, list[EmbedBuilder], list[AttachmentBuilder]]:
        locale = self.locale(guild_id)
        server = await self.guilds.guild_name(guild_id)
        member = f"<@{sample.user_id}>" if kind == "join" else sample.name
        text = render(self.template(guild_id, kind, settings), member=member, username=sample.name, server=server, count=count, locale=locale)
        mode = settings.join_mode if kind == "join" else settings.leave_mode
        if mode == "embed":
            embed = card(self.catalog.text(locale, f"welcome.embed_{kind}_title", server=server), color=category_color("welcome"), description=text, footer=self.catalog.text(locale, f"welcome.card_{kind}_count", server=server, number=ordinal(count, locale), count=count))
            return "", [embed], []
        if mode == "card":
            background = settings.join_background if kind == "join" else settings.leave_background
            plain = render(self.template(guild_id, kind, settings), member=sample.name, username=sample.name, server=server, count=count, locale=locale)
            return text, [], [await self.card_file(guild_id, kind, sample, plain, count, background)]
        return text, [], []

    async def announce(self, guild_id: str, kind: str, sample: Sample, count: int) -> bool:
        settings = self.welcome.welcome(guild_id)
        enabled = settings.join_enabled if kind == "join" else settings.leave_enabled
        channel = settings.join_channel_id if kind == "join" else settings.leave_channel_id
        if not enabled or channel is None:
            return False
        content, embeds, files = await self.compose(guild_id, kind, settings, sample, count)
        allowed = AllowedMentions.only_users(sample.user_id) if kind == "join" else AllowedMentions.nobody()
        try:
            await self.outbox.send(channel, content, embeds=embeds, files=files, allowed=allowed)
        except RcordApiError as error:
            self.log.warning("the %s message of %s could not be posted in %s: %s", kind, guild_id, channel, error)
            return False
        return True

    async def welcome_dm(self, guild_id: str, sample: Sample, count: int) -> bool:
        settings = self.welcome.welcome(guild_id)
        if not settings.dm_enabled:
            return False
        server = await self.guilds.guild_name(guild_id)
        locale = self.locale(guild_id)
        text = render(settings.dm_text or self.catalog.text(locale, "welcome.default_dm"), member=sample.name, username=sample.name, server=server, count=count, locale=locale)
        return await self.outbox.dm(sample.user_id, text)

    async def grant(self, guild_id: str, user_id: str, role_id: str, reason_key: str) -> bool:
        try:
            await assignable_role(self.access, guild_id, role_id)
        except NexError as error:
            self.log.warning("automatic role %s on %s skipped: %s", role_id, guild_id, error.key)
            return False
        try:
            await self.guilds.add_role(guild_id, user_id, role_id, self.text(guild_id, reason_key))
        except RcordApiError as error:
            self.log.warning("automatic role %s for %s on %s failed: %s", role_id, user_id, guild_id, error)
            return False
        return True

    async def joined(self, event: MemberJoin) -> None:
        if event.bot:
            return
        now = int(self.clock())
        for autorole in self.welcome.autoroles(event.guild_id):
            if autorole.mode == "immediate" or (autorole.mode == "captcha" and not event.verification_pending):
                await self.grant(event.guild_id, event.user_id, autorole.role_id, "autoroles.reason")
            elif autorole.mode == "delayed":
                self.welcome.add_pending(PendingRole(event.guild_id, event.user_id, autorole.role_id, now + autorole.delay_secs))
        count = await self.member_count(event.guild_id, 1)
        self.remember(event.guild_id, event.user_id, event.display_name or event.username)
        sample = Sample(event.user_id, event.display_name or event.username, event.avatar_url)
        if event.raid or event.verification_pending:
            key = (event.guild_id, event.user_id)
            self.awaiting[key] = None if event.raid else sample
            self.awaiting.move_to_end(key)
            while len(self.awaiting) > NAMES_MAX:
                self.awaiting.popitem(last=False)
            return
        await self.greet(event.guild_id, sample, count)

    async def greet(self, guild_id: str, sample: Sample, count: int) -> None:
        await self.announce(guild_id, "join", sample, count)
        await self.welcome_dm(guild_id, sample, count)

    async def verified(self, event: MemberVerified) -> None:
        for autorole in self.welcome.autoroles(event.guild_id):
            if autorole.mode == "captcha":
                await self.grant(event.guild_id, event.user_id, autorole.role_id, "autoroles.reason")
        sample = self.awaiting.pop((event.guild_id, event.user_id), None)
        if sample is not None:
            await self.greet(event.guild_id, sample, await self.member_count(event.guild_id, 0))

    async def left(self, event: MemberLeave) -> None:
        self.welcome.drop_pending(event.guild_id, event.user_id)
        unannounced = (event.guild_id, event.user_id) in self.awaiting
        self.awaiting.pop((event.guild_id, event.user_id), None)
        if event.user_id == self.guilds.bot_id:
            return
        if event.quiet or unannounced:
            self.names.pop((event.guild_id, event.user_id), None)
            self.counts.pop(event.guild_id, None)
            return
        count = await self.member_count(event.guild_id, -1)
        name = self.names.pop((event.guild_id, event.user_id), None) or event.username or f"<@{event.user_id}>"
        await self.announce(event.guild_id, "leave", Sample(event.user_id, name, None), count)

    async def due_roles(self) -> None:
        for pending in self.welcome.due_pending(int(self.clock())):
            self.welcome.drop_pending(pending.guild_id, pending.user_id, pending.role_id)
            if await self.access.member_or_none(pending.guild_id, pending.user_id) is None:
                continue
            await self.grant(pending.guild_id, pending.user_id, pending.role_id, "autoroles.reason")

    def rules_message(self, guild_id: str) -> tuple[EmbedBuilder, ActionRowBuilder]:
        rules = self.welcome.rules(guild_id)
        locale = self.locale(guild_id)
        embed = card(f"{RULES_EMOJI} {rules.title or self.catalog.text(locale, 'rules.default_title')}", color=category_color("welcome"), description=rules.body or self.catalog.text(locale, "rules.empty"), footer=self.catalog.text(locale, "rules.footer"))
        row = ActionRowBuilder(ButtonBuilder("success", custom_id=public_id("rules", "accept"), label=self.catalog.text(locale, "rules.accept_button")))
        return embed, row

    async def publish_rules(self, guild_id: str, channel_id: str | None) -> str:
        rules = self.welcome.rules(guild_id)
        target = channel_id or rules.channel_id
        if target is None:
            raise InvalidArgument("rules.no_channel")
        if not rules.body:
            raise InvalidArgument("rules.no_body")
        lacking = await self.access.bot_missing(guild_id, Permissions.VIEW_CHANNEL | Permissions.SEND_MESSAGES, target)
        if lacking:
            raise InvalidArgument("rules.channel_blocked", channel=f"<#{target}>")
        embed, row = self.rules_message(guild_id)
        if rules.message_id and rules.channel_id == target:
            try:
                await self.outbox.edit(target, rules.message_id, "", embeds=[embed], components=[row], allowed=AllowedMentions.nobody())
                return target
            except NotFoundError:
                self.log.info("the rules message of %s was deleted, posting it again", guild_id)
        elif rules.message_id and rules.channel_id:
            try:
                await self.guilds.delete_message(rules.channel_id, rules.message_id, None)
            except RcordApiError as error:
                self.log.info("the previous rules message of %s stayed: %s", guild_id, error)
        sent = await self.outbox.send(target, "", embeds=[embed], components=[row], allowed=AllowedMentions.nobody())
        self.welcome.update_rules(guild_id, channel_id=target, message_id=sent["id"])
        return target

    async def accept_rules(self, ctx: Context, parts: list[str]) -> None:
        roles = [autorole.role_id for autorole in self.welcome.autoroles(ctx.guild_id) if autorole.mode == "rules"]
        member = await self.access.member_or_none(ctx.guild_id, ctx.author_id)
        if member is None:
            raise NexError("errors.member_not_found", member=f"<@{ctx.author_id}>")
        missing = [role for role in roles if role not in member.role_ids]
        if roles and not missing:
            await ctx.show(Panel([notice("info", ctx.t("rules.accepted_title"), ctx.t("rules.already"))]))
            return
        granted = [role for role in missing if await self.grant(ctx.guild_id, ctx.author_id, role, "rules.reason")]
        if missing and not granted:
            raise NexError("rules.grant_failed")
        body = ctx.t("rules.accepted_roles", roles=" ".join(f"<@&{role}>" for role in granted)) if granted else ctx.t("rules.accepted")
        await ctx.show(Panel([notice("success", ctx.t("rules.accepted_title"), body)]))

    def panel_embed(self, panel: RolePanel, locale: str) -> EmbedBuilder:
        roles = "\n".join(f"<@&{role}>" for role in panel.roles) or self.catalog.text(locale, "rolepanels.no_roles")
        rules: list[str] = []
        if panel.single_mode:
            rules.append(self.catalog.text(locale, "rolepanels.rule_single"))
        elif panel.max_roles:
            rules.append(self.catalog.text(locale, "rolepanels.rule_max", count=panel.max_roles))
        if panel.required_role_id:
            rules.append(self.catalog.text(locale, "rolepanels.rule_required", role=f"<@&{panel.required_role_id}>"))
        description = lines(panel.description, "", roles, "", *rules) if panel.description else lines(roles, "", *rules)
        return card(f"{PANEL_EMOJI} {panel.title}", color=category_color("welcome"), description=description, footer=self.catalog.text(locale, "rolepanels.footer"))

    async def panel_rows(self, panel: RolePanel, locale: str) -> list[ActionRowBuilder]:
        names = {role["id"]: role["name"] for role in await self.guilds.roles(panel.guild_id)}
        if panel.style == "menu":
            picker = SelectMenuBuilder(public_id("rp", "m", panel.number), placeholder=self.catalog.text(locale, "rolepanels.menu_placeholder"), min_values=0, max_values=1 if panel.single_mode else max(1, len(panel.roles)))
            for role in panel.roles:
                picker.add_option(clip(names.get(role, role), 100), role)
            return [ActionRowBuilder(picker)]
        rows: list[ActionRowBuilder] = []
        for start in range(0, len(panel.roles), 5):
            row = ActionRowBuilder()
            for role in panel.roles[start : start + 5]:
                row.add(ButtonBuilder("secondary", custom_id=public_id("rp", "t", panel.number, role), label=clip(names.get(role, role), 80)))
            rows.append(row)
        return rows

    async def publish_panel(self, guild_id: str, number: int) -> RolePanel:
        panel = self.welcome.panel(guild_id, number)
        if panel is None:
            raise NexError("rolepanels.gone")
        if not panel.roles:
            raise InvalidArgument("rolepanels.no_roles_yet")
        if panel.channel_id is None:
            raise InvalidArgument("rolepanels.no_channel")
        lacking = await self.access.bot_missing(guild_id, Permissions.VIEW_CHANNEL | Permissions.SEND_MESSAGES, panel.channel_id)
        if lacking:
            raise InvalidArgument("rules.channel_blocked", channel=f"<#{panel.channel_id}>")
        locale = self.locale(guild_id)
        embed = self.panel_embed(panel, locale)
        rows = await self.panel_rows(panel, locale)
        if panel.message_id:
            try:
                await self.outbox.edit(panel.channel_id, panel.message_id, "", embeds=[embed], components=rows, allowed=AllowedMentions.nobody())
                return panel
            except NotFoundError:
                self.log.info("role panel %s of %s was deleted, posting it again", number, guild_id)
        sent = await self.outbox.send(panel.channel_id, "", embeds=[embed], components=rows, allowed=AllowedMentions.nobody())
        updated = self.welcome.update_panel(guild_id, number, message_id=sent["id"])
        return panel if updated is None else updated

    def _panel_of(self, ctx: Context, raw: str) -> RolePanel:
        panel = self.welcome.panel(ctx.guild_id, int(raw)) if raw.isdigit() else None
        if panel is None:
            raise NexError("rolepanels.gone")
        return panel

    async def toggle_role(self, ctx: Context, parts: list[str]) -> None:
        if len(parts) != 2:
            raise NexError("rolepanels.gone")
        panel = self._panel_of(ctx, parts[0])
        role = parts[1]
        if role not in panel.roles:
            raise NexError("rolepanels.gone")
        member = await self.access.member_or_none(ctx.guild_id, ctx.author_id)
        if member is None:
            raise NexError("errors.member_not_found", member=f"<@{ctx.author_id}>")
        reason = ctx.t("rolepanels.reason", number=panel.number)
        if role in member.role_ids:
            await self.guilds.remove_role(ctx.guild_id, ctx.author_id, role, reason)
            await ctx.show(Panel([notice("success", ctx.t("rolepanels.updated_title"), ctx.t("rolepanels.removed", role=f"<@&{role}>"))]))
            return
        if panel.required_role_id and panel.required_role_id not in member.role_ids:
            raise NexError("rolepanels.required", role=f"<@&{panel.required_role_id}>")
        held = [entry for entry in panel.roles if entry in member.role_ids]
        if not panel.single_mode and panel.max_roles and len(held) >= panel.max_roles:
            raise NexError("rolepanels.full", count=panel.max_roles)
        await assignable_role(self.access, ctx.guild_id, role)
        await self.guilds.add_role(ctx.guild_id, ctx.author_id, role, reason)
        removed: list[str] = []
        if panel.single_mode:
            for other in held:
                await self.guilds.remove_role(ctx.guild_id, ctx.author_id, other, reason)
                removed.append(other)
        body = ctx.t("rolepanels.added", role=f"<@&{role}>")
        if removed:
            body = lines(body, ctx.t("rolepanels.replaced", roles=" ".join(f"<@&{entry}>" for entry in removed)))
        await ctx.show(Panel([notice("success", ctx.t("rolepanels.updated_title"), body)]))

    async def pick_roles(self, ctx: Context, parts: list[str]) -> None:
        if len(parts) != 1:
            raise NexError("rolepanels.gone")
        panel = self._panel_of(ctx, parts[0])
        picked = [] if ctx.interaction is None else list(dict.fromkeys(value for value in ctx.interaction.values if value in panel.roles))
        member = await self.access.member_or_none(ctx.guild_id, ctx.author_id)
        if member is None:
            raise NexError("errors.member_not_found", member=f"<@{ctx.author_id}>")
        if panel.single_mode:
            picked = picked[:1]
        held = [entry for entry in panel.roles if entry in member.role_ids]
        adding = [entry for entry in picked if entry not in held]
        removing = [entry for entry in picked if entry in held]
        if panel.single_mode and adding:
            removing = [entry for entry in held if entry not in adding]
        kept = len(held) - len(removing)
        if not panel.single_mode and panel.max_roles and kept + len(adding) > panel.max_roles:
            raise NexError("rolepanels.full", count=panel.max_roles)
        if adding and panel.required_role_id and panel.required_role_id not in member.role_ids:
            raise NexError("rolepanels.required", role=f"<@&{panel.required_role_id}>")
        reason = ctx.t("rolepanels.reason", number=panel.number)
        for entry in adding:
            await assignable_role(self.access, ctx.guild_id, entry)
        for entry in adding:
            await self.guilds.add_role(ctx.guild_id, ctx.author_id, entry, reason)
        for entry in removing:
            await self.guilds.remove_role(ctx.guild_id, ctx.author_id, entry, reason)
        none = ctx.t("config.none")
        body = lines(
            ctx.t("rolepanels.menu_added", roles=" ".join(f"<@&{entry}>" for entry in adding) or none),
            ctx.t("rolepanels.menu_removed", roles=" ".join(f"<@&{entry}>" for entry in removing) or none),
        )
        await ctx.show(Panel([notice("success", ctx.t("rolepanels.updated_title"), body)]))

    async def mass_run(self, guild_id: str, channel_id: str, action: str, role_id: str, target: str, actor_id: str) -> None:
        report = MassReport()
        reason = self.text(guild_id, "massrole.reason", moderator=actor_id)
        try:
            roster = await self.guilds.roster(guild_id)
            holders = await self.guilds.member_role_map(guild_id)
            for entry in roster:
                if (target == "humains" and entry.bot) or (target == "robots" and not entry.bot) or entry.user_id == self.guilds.bot_id:
                    continue
                has = role_id in holders.get(entry.user_id, ())
                if (action == "ajouter" and has) or (action == "retirer" and not has):
                    report.skipped += 1
                    continue
                if not await self.mass_one(guild_id, entry.user_id, role_id, action, reason, report):
                    break
        except asyncio.CancelledError:
            report.stopped = "cancelled"
            await self.mass_report(guild_id, channel_id, action, role_id, report)
            raise
        except RcordApiError as error:
            self.log.warning("mass role on %s stopped: %s", guild_id, error)
            report.stopped = "error"
        await self.mass_report(guild_id, channel_id, action, role_id, report)

    async def mass_one(self, guild_id: str, user_id: str, role_id: str, action: str, reason: str, report: MassReport) -> bool:
        for _ in range(MASS_RETRIES):
            try:
                if action == "ajouter":
                    await self.guilds.add_role(guild_id, user_id, role_id, reason)
                else:
                    await self.guilds.remove_role(guild_id, user_id, role_id, reason)
                report.done += 1
                return True
            except RateLimitError as error:
                await self.host.sleep(max(0.5, error.retry_after or 1.0))
            except ForbiddenError:
                report.stopped = "forbidden"
                return False
            except NotFoundError:
                report.skipped += 1
                return True
        report.failed += 1
        return True

    async def mass_report(self, guild_id: str, channel_id: str, action: str, role_id: str, report: MassReport) -> None:
        tone = "success" if report.stopped is None else "warning"
        stopped = None if report.stopped is None else self.text(guild_id, f"massrole.stopped.{report.stopped}")
        body = lines(self.text(guild_id, "massrole.report", done=report.done, skipped=report.skipped, failed=report.failed), stopped)
        title = self.text(guild_id, f"massrole.title_{'add' if action == 'ajouter' else 'remove'}", role=f"<@&{role_id}>")
        try:
            await self.outbox.send(channel_id, "", embeds=[notice(tone, self.text(guild_id, "massrole.report_title"), lines(title, body))], allowed=AllowedMentions.nobody())
        except RcordApiError as error:
            self.log.warning("the mass role report of %s could not be posted: %s", guild_id, error)

    def mass_running(self, guild_id: str) -> bool:
        task = self.mass_tasks.get(guild_id)
        return task is not None and not task.done()

    async def _grant_warning(self, ctx: Context) -> str | None:
        if not await self.access.bot_missing(ctx.guild_id, GRANT_ROLES):
            return None
        return WARN_MARK + " " + ctx.t("security.bot_lacks", permissions=ctx.t("permissions.MANAGE_GUILD"))

    def _members_intent(self, ctx: Context) -> str | None:
        if self.host.intents() & Intents.GUILD_MEMBERS:
            return None
        return WARN_MARK + " " + ctx.t("security.no_members_intent")

    def _back(self, ctx: Context) -> ButtonBuilder:
        return back_button(ctx.t, ctx.pid("cfg", "home"))

    def _with_note(self, note: str | None, panel: Panel, ctx: Context) -> Panel:
        if not note:
            return panel
        return Panel([notice("success", ctx.t("config.saved"), note), *panel.embeds], panel.rows, panel.content)

    def _state(self, ctx: Context, enabled: bool) -> str:
        return f"{ON} {ctx.t('config.enabled')}" if enabled else f"{OFF} {ctx.t('config.disabled')}"

    async def message_panel(self, ctx: Context, kind: str, note: str | None = None) -> Panel:
        settings = self.welcome.welcome(ctx.guild_id)
        enabled = settings.join_enabled if kind == "join" else settings.leave_enabled
        channel = settings.join_channel_id if kind == "join" else settings.leave_channel_id
        mode = settings.join_mode if kind == "join" else settings.leave_mode
        background = settings.join_background if kind == "join" else settings.leave_background
        group = "wj" if kind == "join" else "wl"
        none = ctx.t("config.none")
        fields = [
            Field(ctx.t("automod.field_state"), self._state(ctx, enabled), True),
            Field(ctx.t("welcome.field_channel"), f"<#{channel}>" if channel else none, True),
            Field(ctx.t("welcome.field_mode"), ctx.t(f"welcome.modes.{mode}"), True),
            Field(ctx.t("welcome.field_text"), truncate(self.template(ctx.guild_id, kind, settings), 1000)),
        ]
        if mode == "card":
            fields.append(Field(ctx.t("welcome.field_background"), truncate(background, 300) if background else ctx.t("welcome.background_default")))
        if kind == "join":
            fields.append(Field(ctx.t("welcome.field_dm"), lines(self._state(ctx, settings.dm_enabled), truncate(settings.dm_text or ctx.t("welcome.default_dm"), 500))))
        warnings = [line for line in [self._members_intent(ctx)] if line]
        if enabled and channel is None:
            warnings.append(WARN_MARK + " " + ctx.t("welcome.no_channel"))
        if channel is not None:
            needed = Permissions.VIEW_CHANNEL | Permissions.SEND_MESSAGES | (Permissions.ATTACH_FILES if mode == "card" else 0)
            lacking = await self.access.bot_missing(ctx.guild_id, needed, channel)
            if lacking:
                warnings.append(WARN_MARK + " " + ctx.t("welcome.channel_blocked", channel=f"<#{channel}>"))
        title = f"{JOIN_EMOJI if kind == 'join' else LEAVE_EMOJI} {ctx.t('config.sections.arrivee' if kind == 'join' else 'config.sections.depart')}"
        embed = card(title, color=category_color("welcome"), description=lines(ctx.t("welcome.variables"), *warnings), fields=fields)
        first = buttons(
            button("secondary" if enabled else "success", ctx.pid(group, "toggle"), ctx.t("automod.turn_off" if enabled else "automod.turn_on")),
            button("primary", ctx.pid(group, "text"), ctx.t("welcome.edit_text")),
            button("primary", ctx.pid(group, "bg"), ctx.t("welcome.edit_background")) if mode == "card" else None,
            button("secondary", ctx.pid(group, "preview"), ctx.t("welcome.preview")),
            button("secondary", ctx.pid(group, "test"), ctx.t("welcome.test")),
        )
        modes = menu(ctx.pid(group, "mode"), ctx.t("welcome.pick_mode"), [Choice(ctx.t(f"welcome.modes.{value}"), value, default=value == mode) for value in MODES])
        picker = channel_menu(ctx.pid(group, "chan"), ctx.t("welcome.pick_channel"), current=[channel] if channel else [], min_values=0)
        dm_row = buttons(
            button("secondary" if settings.dm_enabled else "success", ctx.pid("wj", "dm"), ctx.t("welcome.dm_turn_off" if settings.dm_enabled else "welcome.dm_turn_on")),
            button("primary", ctx.pid("wj", "dmtext"), ctx.t("welcome.dm_edit")),
        ) if kind == "join" else None
        return self._with_note(note, Panel([embed]).with_rows(first, modes, picker, dm_row, buttons(self._back(ctx))), ctx)

    async def join_panel(self, ctx: Context, note: str | None = None) -> Panel:
        return await self.message_panel(ctx, "join", note)

    async def leave_panel(self, ctx: Context, note: str | None = None) -> Panel:
        return await self.message_panel(ctx, "leave", note)

    async def autoroles_panel(self, ctx: Context, note: str | None = None) -> Panel:
        autoroles = self.welcome.autoroles(ctx.guild_id)
        names = {role["id"]: role["name"] for role in await self.guilds.roles(ctx.guild_id)}
        listed = "\n".join(f"<@&{entry.role_id}> : {self.mode_text(ctx, entry)}" for entry in autoroles) or ctx.t("autoroles.none")
        warnings = [line for line in [self._members_intent(ctx)] if line]
        grant = await self._grant_warning(ctx)
        if grant is not None:
            warnings.append(grant)
        embed = card(f"{AUTOROLE_EMOJI} {ctx.t('config.sections.autoroles')}", color=category_color("welcome"), description=lines(ctx.t("autoroles.intro", maximum=AUTOROLES_MAX), *warnings), fields=[Field(ctx.t("autoroles.field_list"), listed)])
        adder = role_menu(ctx.pid("wa", "add"), ctx.t("autoroles.pick_add"), min_values=1)
        rows: list[ActionRowBuilder | None] = [adder]
        if autoroles:
            rows.append(menu(ctx.pid("wa", "pick"), ctx.t("autoroles.pick_edit"), [Choice(clip(names.get(entry.role_id, entry.role_id), 100), entry.role_id, description=self.mode_text(ctx, entry)) for entry in autoroles]))
        rows.append(buttons(self._back(ctx)))
        return self._with_note(note, Panel([embed]).with_rows(*rows), ctx)

    def mode_text(self, ctx: Context, autorole: Autorole) -> str:
        if autorole.mode == "delayed":
            return ctx.t("autoroles.modes.delayed_for", duration=fmt_dur(autorole.delay_secs, ctx.locale))
        return ctx.t(f"autoroles.modes.{autorole.mode}")

    async def autorole_panel(self, ctx: Context, role_id: str, note: str | None = None) -> Panel:
        autorole = next((entry for entry in self.welcome.autoroles(ctx.guild_id) if entry.role_id == role_id), None)
        if autorole is None:
            return await self.autoroles_panel(ctx, note)
        embed = card(f"{AUTOROLE_EMOJI} {ctx.t('autoroles.edit_title')}", color=category_color("welcome"), description=f"<@&{role_id}>", fields=[Field(ctx.t("autoroles.field_mode"), self.mode_text(ctx, autorole))])
        modes = menu(ctx.pid("wa", "mode", role_id), ctx.t("autoroles.pick_mode"), [Choice(ctx.t(f"autoroles.modes.{mode}"), mode, default=mode == autorole.mode) for mode in AUTOROLE_MODES])
        actions = buttons(
            button("primary", ctx.pid("wa", "delay", role_id), ctx.t("autoroles.edit_delay")) if autorole.mode == "delayed" else None,
            button("danger", ctx.pid("wa", "remove", role_id), ctx.t("autoroles.remove")),
            back_button(ctx.t, ctx.pid("wa", "home"), ctx.t("autoroles.back")),
        )
        return self._with_note(note, Panel([embed]).with_rows(modes, actions), ctx)

    async def rules_panel(self, ctx: Context, note: str | None = None) -> Panel:
        rules = self.welcome.rules(ctx.guild_id)
        granted = [entry.role_id for entry in self.welcome.autoroles(ctx.guild_id) if entry.mode == "rules"]
        none = ctx.t("config.none")
        info = card(
            f"{RULES_EMOJI} {ctx.t('config.sections.reglement')}",
            color=category_color("welcome"),
            description=lines(ctx.t("rules.intro"), await self._grant_warning(ctx) if granted else None),
            fields=[
                Field(ctx.t("welcome.field_channel"), f"<#{rules.channel_id}>" if rules.channel_id else none, True),
                Field(ctx.t("rules.field_published"), ctx.t("rules.published") if rules.message_id else ctx.t("rules.not_published"), True),
                Field(ctx.t("rules.field_roles"), " ".join(f"<@&{role}>" for role in granted) or ctx.t("rules.no_roles")),
            ],
        )
        preview, _row = self.rules_message(ctx.guild_id)
        actions = buttons(
            button("primary", ctx.pid("wr", "edit"), ctx.t("rules.edit")),
            button("success", ctx.pid("wr", "publish"), ctx.t("rules.publish" if not rules.message_id else "rules.republish")),
            self._back(ctx),
        )
        picker = channel_menu(ctx.pid("wr", "chan"), ctx.t("welcome.pick_channel"), current=[rules.channel_id] if rules.channel_id else [], min_values=0)
        return self._with_note(note, Panel([info, preview]).with_rows(picker, actions), ctx)

    async def panels_home(self, ctx: Context, note: str | None = None) -> Panel:
        panels = self.welcome.panels(ctx.guild_id)
        listed = "\n".join(f"**{panel.number}.** {panel.title} — {ctx.t('rolepanels.count', count=len(panel.roles))}" + (f" — <#{panel.channel_id}>" if panel.message_id and panel.channel_id else "") for panel in panels) or ctx.t("rolepanels.none")
        embed = card(f"{PANEL_EMOJI} {ctx.t('config.sections.panneaux')}", color=category_color("welcome"), description=ctx.t("rolepanels.intro", maximum=PANEL_ROLES_MAX), fields=[Field(ctx.t("rolepanels.field_list"), listed)])
        rows: list[ActionRowBuilder | None] = []
        if panels:
            rows.append(menu(ctx.pid("wp", "open"), ctx.t("rolepanels.pick"), [Choice(clip(f"{panel.number}. {panel.title}", 100), str(panel.number)) for panel in panels[:25]]))
        rows.append(buttons(button("success", ctx.pid("wp", "new"), ctx.t("rolepanels.create"), disabled=len(panels) >= PANELS_MAX), self._back(ctx)))
        return self._with_note(note, Panel([embed]).with_rows(*rows), ctx)

    async def builder(self, ctx: Context, number: int, note: str | None = None) -> Panel:
        panel = self.welcome.panel(ctx.guild_id, number)
        if panel is None:
            return await self.panels_home(ctx, note)
        none = ctx.t("config.none")
        settings = card(
            f"{PANEL_EMOJI} {ctx.t('rolepanels.builder_title', number=panel.number)}",
            color=category_color("welcome"),
            description=lines(ctx.t("rolepanels.builder_intro"), await self._grant_warning(ctx)),
            fields=[
                Field(ctx.t("rolepanels.field_style"), ctx.t(f"rolepanels.styles.{panel.style}"), True),
                Field(ctx.t("rolepanels.field_single"), ctx.t("config.on" if panel.single_mode else "config.off"), True),
                Field(ctx.t("rolepanels.field_max"), str(panel.max_roles) if panel.max_roles else ctx.t("rolepanels.unlimited"), True),
                Field(ctx.t("rolepanels.field_required"), f"<@&{panel.required_role_id}>" if panel.required_role_id else none, True),
                Field(ctx.t("welcome.field_channel"), f"<#{panel.channel_id}>" if panel.channel_id else none, True),
                Field(ctx.t("rules.field_published"), ctx.t("rules.published") if panel.message_id else ctx.t("rules.not_published"), True),
            ],
        )
        preview = self.panel_embed(panel, ctx.locale)
        preview.set_footer(ctx.t("rolepanels.preview_footer", controls=ctx.t(f"rolepanels.styles.{panel.style}")))
        roles = role_menu(ctx.pid("wp", "roles", number), ctx.t("rolepanels.pick_roles"), current=list(panel.roles), min_values=0, max_values=PANEL_ROLES_MAX)
        style = menu(ctx.pid("wp", "style", number), ctx.t("rolepanels.pick_style"), [Choice(ctx.t(f"rolepanels.styles.{value}"), value, default=value == panel.style) for value in ("buttons", "menu")])
        required = role_menu(ctx.pid("wp", "req", number), ctx.t("rolepanels.pick_required"), current=[panel.required_role_id] if panel.required_role_id else [], min_values=0)
        channel = channel_menu(ctx.pid("wp", "chan", number), ctx.t("rolepanels.pick_channel"), current=[panel.channel_id] if panel.channel_id else [], min_values=0)
        actions = buttons(
            button("secondary", ctx.pid("wp", "single", number), ctx.t("rolepanels.single_toggle")),
            button("primary", ctx.pid("wp", "edit", number), ctx.t("rolepanels.edit")),
            button("success", ctx.pid("wp", "publish", number), ctx.t("rolepanels.publish")),
            button("danger", ctx.pid("wp", "delete", number), ctx.t("rolepanels.delete")),
            back_button(ctx.t, ctx.pid("wp", "home"), ctx.t("rolepanels.back")),
        )
        return self._with_note(note, Panel([settings, preview]).with_rows(roles, style, required, channel, actions), ctx)

    async def _require(self, ctx: Context) -> None:
        await ctx.require(MANAGE_GUILD)

    def _picked(self, ctx: Context) -> list[str]:
        return [] if ctx.interaction is None else list(ctx.interaction.values)

    def _field(self, ctx: Context, name: str) -> str:
        return "" if ctx.interaction is None else (ctx.interaction.field(name) or "")

    def _prefix(self, kind: str) -> str:
        return "join" if kind == "join" else "leave"

    async def text_of(self, ctx: Context, raw: str) -> str | None:
        cleaned = raw.strip()
        if not cleaned:
            return None
        if len(cleaned) > TEMPLATE_MAX:
            raise InvalidArgument("errors.too_long", name=ctx.t("welcome.text_label"), maximum=TEMPLATE_MAX)
        unknown = unknown_variables(cleaned)
        if unknown:
            raise InvalidArgument("welcome.unknown_variables", names=", ".join("{" + name + "}" for name in unknown))
        return cleaned

    async def check_background(self, raw: str) -> str | None:
        cleaned = raw.strip()
        if not cleaned:
            return None
        if cleaned.startswith("/") or cleaned.lower().startswith(self.instance_origin + "/"):
            path = cleaned[len(self.instance_origin) :] if not cleaned.startswith("/") else cleaned
            if not path.startswith("/api/v1/avatars/"):
                raise InvalidArgument("welcome.url_invalid")
            return cleaned
        target = parse_target(cleaned)
        await asyncio.to_thread(public_addresses, target, system_resolver)
        return cleaned

    async def set_channel(self, ctx: Context, kind: str, channel_id: str | None) -> str:
        column = f"{self._prefix(kind)}_channel_id"
        if channel_id is None:
            self.welcome.update_welcome(ctx.guild_id, **{column: None, f"{self._prefix(kind)}_enabled": False})
            return ctx.t("welcome.channel_cleared")
        channel = next((entry for entry in await self.guilds.channels(ctx.guild_id) if entry.channel_id == channel_id), None)
        if channel is None:
            raise InvalidArgument("config.channel_foreign")
        if channel.kind != "text":
            raise InvalidArgument("config.channel_not_text")
        self.welcome.update_welcome(ctx.guild_id, **{column: channel_id})
        return ctx.t("welcome.channel_set", channel=f"<#{channel_id}>")

    async def author_sample(self, ctx: Context) -> Sample:
        member = await self.access.member_or_none(ctx.guild_id, ctx.author_id)
        if member is None:
            return Sample(ctx.author_id, ctx.author_id, None)
        return Sample(ctx.author_id, member.name, member.avatar_url)

    async def route_toggle(self, ctx: Context, parts: list[str], kind: str) -> None:
        await self._require(ctx)
        settings = self.welcome.welcome(ctx.guild_id)
        enabled = settings.join_enabled if kind == "join" else settings.leave_enabled
        channel = settings.join_channel_id if kind == "join" else settings.leave_channel_id
        if not enabled and channel is None:
            raise InvalidArgument("welcome.no_channel")
        self.welcome.update_welcome(ctx.guild_id, **{f"{self._prefix(kind)}_enabled": not enabled})
        await ctx.replace(await self.message_panel(ctx, kind, ctx.t("welcome.enabled" if not enabled else "welcome.disabled")))

    async def route_text_form(self, ctx: Context, parts: list[str], kind: str) -> None:
        await self._require(ctx)
        settings = self.welcome.welcome(ctx.guild_id)
        current = settings.join_text if kind == "join" else settings.leave_text
        field = text_field("texte", ctx.t("welcome.text_label"), placeholder=ctx.t("welcome.text_placeholder"), max_length=TEMPLATE_MAX, paragraph=True, required=False, value=current or self.template(ctx.guild_id, kind, settings))
        await ctx.modal(modal(ctx.pid("wj" if kind == "join" else "wl", "textsave"), ctx.t("welcome.text_title"), field))

    async def route_text_save(self, ctx: Context, parts: list[str], kind: str) -> None:
        await self._require(ctx)
        value = await self.text_of(ctx, self._field(ctx, "texte"))
        self.welcome.update_welcome(ctx.guild_id, **{f"{self._prefix(kind)}_text": value})
        await ctx.replace(await self.message_panel(ctx, kind, ctx.t("welcome.text_saved" if value else "welcome.text_reset")))

    async def route_background_form(self, ctx: Context, parts: list[str], kind: str) -> None:
        await self._require(ctx)
        settings = self.welcome.welcome(ctx.guild_id)
        current = settings.join_background if kind == "join" else settings.leave_background
        field = text_field("fond", ctx.t("welcome.background_label"), placeholder=ctx.t("welcome.background_placeholder"), max_length=400, required=False, value=current)
        await ctx.modal(modal(ctx.pid("wj" if kind == "join" else "wl", "bgsave"), ctx.t("welcome.background_title"), field))

    async def route_background_save(self, ctx: Context, parts: list[str], kind: str) -> None:
        await self._require(ctx)
        value = await self.check_background(self._field(ctx, "fond"))
        self.welcome.update_welcome(ctx.guild_id, **{f"{self._prefix(kind)}_background": value})
        await ctx.replace(await self.message_panel(ctx, kind, ctx.t("welcome.background_saved" if value else "welcome.background_reset")))

    async def route_mode(self, ctx: Context, parts: list[str], kind: str) -> None:
        await self._require(ctx)
        picked = self._picked(ctx)
        mode = picked[0] if picked else "text"
        if mode not in MODES:
            raise InvalidArgument("errors.bad_choice", value=mode, choices=", ".join(MODES))
        self.welcome.update_welcome(ctx.guild_id, **{f"{self._prefix(kind)}_mode": mode})
        await ctx.replace(await self.message_panel(ctx, kind, ctx.t("welcome.mode_set", mode=ctx.t(f"welcome.modes.{mode}"))))

    async def route_channel(self, ctx: Context, parts: list[str], kind: str) -> None:
        await self._require(ctx)
        picked = self._picked(ctx)
        note = await self.set_channel(ctx, kind, picked[0] if picked else None)
        await ctx.replace(await self.message_panel(ctx, kind, note))

    async def preview(self, ctx: Context, kind: str) -> None:
        settings = self.welcome.welcome(ctx.guild_id)
        mode = settings.join_mode if kind == "join" else settings.leave_mode
        if mode == "card":
            await ctx.require_bot(Permissions.VIEW_CHANNEL | Permissions.SEND_MESSAGES | Permissions.ATTACH_FILES, ctx.channel_id)
        await ctx.defer(ephemeral=mode != "card")
        sample = await self.author_sample(ctx)
        count = await self.member_count(ctx.guild_id, 0)
        if mode != "card":
            content, embeds, _files = await self.compose(ctx.guild_id, kind, settings, sample, count)
            head = notice("info", ctx.t("welcome.preview_title"), ctx.t("welcome.preview_note"))
            await ctx.answer(content, embeds=[head, *embeds], ephemeral=True, allowed=AllowedMentions.nobody())
            return
        interaction = ctx.interaction
        if interaction is None:
            raise RuntimeError("a card preview needs an interaction")
        content, _embeds, files = await self.compose(ctx.guild_id, kind, settings, sample, count)
        closing = buttons(close_button(ctx.t, ctx.pid("panel", "close")))
        head = notice("info", ctx.t("welcome.preview_title"), ctx.t("welcome.preview_card_note", minutes=int(PREVIEW_SECONDS // 60)))
        sent = await self.outbox.edit_original(interaction, content, embeds=[head], components=[] if closing is None else [closing], files=files, allowed=AllowedMentions.nobody())
        self.vanish(sent["channel_id"], sent["id"], PREVIEW_SECONDS)

    def vanish(self, channel_id: str, message_id: str, seconds: float) -> None:
        async def remove() -> None:
            try:
                await self.guilds.delete_message(channel_id, message_id, None)
            except RcordApiError as error:
                self.log.info("a preview %s stayed in %s: %s", message_id, channel_id, error)

        self.events.later("welcome preview", seconds, remove)

    async def route_preview(self, ctx: Context, parts: list[str], kind: str) -> None:
        await self._require(ctx)
        await self.preview(ctx, kind)

    async def test(self, ctx: Context, kind: str) -> None:
        settings = self.welcome.welcome(ctx.guild_id)
        channel = settings.join_channel_id if kind == "join" else settings.leave_channel_id
        if channel is None:
            raise InvalidArgument("welcome.no_channel")
        await ctx.defer(ephemeral=True)
        sample = await self.author_sample(ctx)
        count = await self.member_count(ctx.guild_id, 0)
        content, embeds, files = await self.compose(ctx.guild_id, kind, settings, sample, count)
        await self.outbox.send(channel, content, embeds=embeds, files=files, allowed=AllowedMentions.nobody())
        await ctx.answer(embeds=[notice("success", ctx.t("welcome.test_title"), ctx.t("welcome.test_sent", channel=f"<#{channel}>"))], ephemeral=True)

    async def route_test(self, ctx: Context, parts: list[str], kind: str) -> None:
        await self._require(ctx)
        await self.test(ctx, kind)

    async def route_dm(self, ctx: Context, parts: list[str]) -> None:
        await self._require(ctx)
        settings = self.welcome.welcome(ctx.guild_id)
        self.welcome.update_welcome(ctx.guild_id, dm_enabled=not settings.dm_enabled)
        await ctx.replace(await self.message_panel(ctx, "join", ctx.t("welcome.dm_on" if not settings.dm_enabled else "welcome.dm_off")))

    async def route_dm_form(self, ctx: Context, parts: list[str]) -> None:
        await self._require(ctx)
        settings = self.welcome.welcome(ctx.guild_id)
        field = text_field("texte", ctx.t("welcome.dm_label"), placeholder=ctx.t("welcome.text_placeholder"), max_length=DM_MAX, paragraph=True, required=False, value=settings.dm_text or ctx.t("welcome.default_dm"))
        await ctx.modal(modal(ctx.pid("wj", "dmsave"), ctx.t("welcome.dm_title"), field))

    async def route_dm_save(self, ctx: Context, parts: list[str]) -> None:
        await self._require(ctx)
        value = await self.text_of(ctx, self._field(ctx, "texte"))
        self.welcome.update_welcome(ctx.guild_id, dm_text=value)
        await ctx.replace(await self.message_panel(ctx, "join", ctx.t("welcome.text_saved" if value else "welcome.text_reset")))

    async def add_autorole(self, ctx: Context, role_id: str | None, mode: str, delay: int) -> str:
        role = await assignable_role(self.access, ctx.guild_id, role_id)
        current = self.welcome.autoroles(ctx.guild_id)
        if all(entry.role_id != role["id"] for entry in current) and len(current) >= AUTOROLES_MAX:
            raise InvalidArgument("autoroles.full", maximum=AUTOROLES_MAX)
        if mode == "delayed" and not DELAY_MIN <= delay <= DELAY_MAX:
            raise InvalidArgument("autoroles.delay_range")
        self.welcome.set_autorole(ctx.guild_id, Autorole(role["id"], mode, delay if mode == "delayed" else 0))
        return ctx.t("autoroles.saved", role=f"<@&{role['id']}>", mode=self.mode_text(ctx, Autorole(role["id"], mode, delay if mode == "delayed" else 0)))

    async def route_autoroles_home(self, ctx: Context, parts: list[str]) -> None:
        await self._require(ctx)
        await ctx.replace(await self.autoroles_panel(ctx))

    async def route_autorole_add(self, ctx: Context, parts: list[str]) -> None:
        await self._require(ctx)
        picked = self._picked(ctx)
        note = await self.add_autorole(ctx, picked[0] if picked else None, "immediate", 0)
        await ctx.replace(await self.autorole_panel(ctx, picked[0], note))

    async def route_autorole_pick(self, ctx: Context, parts: list[str]) -> None:
        await self._require(ctx)
        picked = self._picked(ctx)
        await ctx.replace(await self.autorole_panel(ctx, picked[0] if picked else ""))

    async def route_autorole_mode(self, ctx: Context, parts: list[str]) -> None:
        await self._require(ctx)
        picked = self._picked(ctx)
        mode = picked[0] if picked else "immediate"
        if mode not in AUTOROLE_MODES or not parts:
            raise InvalidArgument("errors.bad_choice", value=mode, choices=", ".join(AUTOROLE_MODES))
        existing = next((entry for entry in self.welcome.autoroles(ctx.guild_id) if entry.role_id == parts[0]), None)
        delay = existing.delay_secs if existing is not None and existing.delay_secs else 3_600
        note = await self.add_autorole(ctx, parts[0], mode, delay)
        await ctx.replace(await self.autorole_panel(ctx, parts[0], note))

    async def route_autorole_delay_form(self, ctx: Context, parts: list[str]) -> None:
        await self._require(ctx)
        if not parts:
            raise InvalidArgument("errors.stale_button")
        await ctx.modal(modal(ctx.pid("wa", "delaysave", parts[0]), ctx.t("autoroles.delay_title"), text_field("delai", ctx.t("autoroles.delay_label"), placeholder=ctx.t("autoroles.delay_placeholder"), max_length=10)))

    async def route_autorole_delay_save(self, ctx: Context, parts: list[str]) -> None:
        await self._require(ctx)
        if not parts:
            raise InvalidArgument("errors.stale_button")
        seconds = parse_dur(self._field(ctx, "delai"))
        if seconds is None:
            raise InvalidArgument("autoroles.delay_range")
        note = await self.add_autorole(ctx, parts[0], "delayed", seconds)
        await ctx.replace(await self.autorole_panel(ctx, parts[0], note))

    async def route_autorole_remove(self, ctx: Context, parts: list[str]) -> None:
        await self._require(ctx)
        if not parts or not self.welcome.remove_autorole(ctx.guild_id, parts[0]):
            raise InvalidArgument("autoroles.not_listed")
        await ctx.replace(await self.autoroles_panel(ctx, ctx.t("autoroles.removed", role=f"<@&{parts[0]}>")))

    async def route_rules_form(self, ctx: Context, parts: list[str]) -> None:
        await self._require(ctx)
        rules = self.welcome.rules(ctx.guild_id)
        await ctx.modal(
            modal(
                ctx.pid("wr", "save"),
                ctx.t("rules.edit_title"),
                text_field("titre", ctx.t("rules.title_label"), max_length=RULES_TITLE_MAX, required=False, value=rules.title or ctx.t("rules.default_title")),
                text_field("texte", ctx.t("rules.body_label"), placeholder=ctx.t("rules.body_placeholder"), max_length=RULES_BODY_MAX, paragraph=True, value=rules.body),
            )
        )

    async def route_rules_save(self, ctx: Context, parts: list[str]) -> None:
        await self._require(ctx)
        body = self._field(ctx, "texte").strip()
        if not body:
            raise InvalidArgument("rules.no_body")
        self.welcome.update_rules(ctx.guild_id, title=self._field(ctx, "titre").strip() or None, body=body)
        await ctx.replace(await self.rules_panel(ctx, ctx.t("rules.saved")))

    async def route_rules_channel(self, ctx: Context, parts: list[str]) -> None:
        await self._require(ctx)
        picked = self._picked(ctx)
        if not picked:
            self.welcome.update_rules(ctx.guild_id, channel_id=None)
            await ctx.replace(await self.rules_panel(ctx, ctx.t("welcome.channel_cleared")))
            return
        channel = next((entry for entry in await self.guilds.channels(ctx.guild_id) if entry.channel_id == picked[0]), None)
        if channel is None or channel.kind != "text":
            raise InvalidArgument("config.channel_not_text")
        self.welcome.update_rules(ctx.guild_id, channel_id=picked[0])
        await ctx.replace(await self.rules_panel(ctx, ctx.t("welcome.channel_set", channel=f"<#{picked[0]}>")))

    async def route_rules_publish(self, ctx: Context, parts: list[str]) -> None:
        await self._require(ctx)
        channel = await self.publish_rules(ctx.guild_id, None)
        await ctx.replace(await self.rules_panel(ctx, ctx.t("rules.published_in", channel=f"<#{channel}>")))

    def _number(self, parts: list[str]) -> int:
        if not parts or not parts[0].isdigit():
            raise InvalidArgument("errors.stale_button")
        return int(parts[0])

    async def route_panels_home(self, ctx: Context, parts: list[str]) -> None:
        await self._require(ctx)
        await ctx.replace(await self.panels_home(ctx))

    async def route_panel_open(self, ctx: Context, parts: list[str]) -> None:
        await self._require(ctx)
        picked = self._picked(ctx)
        await ctx.replace(await self.builder(ctx, self._number(picked or parts)))

    async def route_panel_new_form(self, ctx: Context, parts: list[str]) -> None:
        await self._require(ctx)
        await ctx.modal(self.panel_form(ctx, ctx.pid("wp", "newsave"), None))

    def panel_form(self, ctx: Context, custom_id: str, panel: RolePanel | None) -> ModalBuilder:
        return modal(
            custom_id,
            ctx.t("rolepanels.form_title"),
            text_field("titre", ctx.t("rolepanels.title_label"), max_length=PANEL_TITLE_MAX, value=None if panel is None else panel.title),
            text_field("description", ctx.t("rolepanels.description_label"), max_length=PANEL_TEXT_MAX, paragraph=True, required=False, value=None if panel is None else panel.description),
            text_field("maximum", ctx.t("rolepanels.max_label"), placeholder=ctx.t("rolepanels.max_placeholder"), max_length=2, required=False, value=None if panel is None else str(panel.max_roles)),
        )

    def _max(self, raw: str) -> int:
        text = raw.strip() or "0"
        if not text.isdigit() or not 0 <= int(text) <= PANEL_ROLES_MAX:
            raise InvalidArgument("errors.out_of_range", name="maximum", low=0, high=PANEL_ROLES_MAX)
        return int(text)

    async def route_panel_new_save(self, ctx: Context, parts: list[str]) -> None:
        await self._require(ctx)
        if len(self.welcome.panels(ctx.guild_id)) >= PANELS_MAX:
            raise InvalidArgument("rolepanels.too_many", maximum=PANELS_MAX)
        title = self._field(ctx, "titre").strip()
        if not title:
            raise InvalidArgument("rolepanels.no_title")
        maximum = self._max(self._field(ctx, "maximum"))
        panel = self.welcome.create_panel(ctx.guild_id, title)
        self.welcome.update_panel(ctx.guild_id, panel.number, description=self._field(ctx, "description").strip() or None, max_roles=maximum)
        await ctx.replace(await self.builder(ctx, panel.number, ctx.t("rolepanels.created", number=panel.number)))

    async def route_panel_edit_form(self, ctx: Context, parts: list[str]) -> None:
        await self._require(ctx)
        number = self._number(parts)
        panel = self.welcome.panel(ctx.guild_id, number)
        if panel is None:
            raise NexError("rolepanels.gone")
        await ctx.modal(self.panel_form(ctx, ctx.pid("wp", "editsave", number), panel))

    async def route_panel_edit_save(self, ctx: Context, parts: list[str]) -> None:
        await self._require(ctx)
        number = self._number(parts)
        title = self._field(ctx, "titre").strip()
        if not title:
            raise InvalidArgument("rolepanels.no_title")
        self.welcome.update_panel(ctx.guild_id, number, title=title, description=self._field(ctx, "description").strip() or None, max_roles=self._max(self._field(ctx, "maximum")))
        await ctx.replace(await self.builder(ctx, number, ctx.t("rolepanels.saved")))

    async def route_panel_roles(self, ctx: Context, parts: list[str]) -> None:
        await self._require(ctx)
        number = self._number(parts)
        picked = self._picked(ctx)[:PANEL_ROLES_MAX]
        for role_id in picked:
            await assignable_role(self.access, ctx.guild_id, role_id)
        self.welcome.set_panel_roles(ctx.guild_id, number, picked)
        await ctx.replace(await self.builder(ctx, number, ctx.t("rolepanels.roles_saved", count=len(picked))))

    async def route_panel_style(self, ctx: Context, parts: list[str]) -> None:
        await self._require(ctx)
        number = self._number(parts)
        picked = self._picked(ctx)
        style = picked[0] if picked else "buttons"
        if style not in ("buttons", "menu"):
            raise InvalidArgument("errors.bad_choice", value=style, choices="buttons, menu")
        self.welcome.update_panel(ctx.guild_id, number, style=style)
        await ctx.replace(await self.builder(ctx, number, ctx.t("rolepanels.style_set", style=ctx.t(f"rolepanels.styles.{style}"))))

    async def route_panel_required(self, ctx: Context, parts: list[str]) -> None:
        await self._require(ctx)
        number = self._number(parts)
        picked = self._picked(ctx)
        role_id = picked[0] if picked else None
        if role_id is not None and (role_id == ctx.guild_id or role_id not in {role["id"] for role in await self.guilds.roles(ctx.guild_id)}):
            raise InvalidArgument("config.role_invalid")
        self.welcome.update_panel(ctx.guild_id, number, required_role_id=role_id)
        await ctx.replace(await self.builder(ctx, number, ctx.t("rolepanels.required_set" if role_id else "rolepanels.required_cleared", role=f"<@&{role_id}>")))

    async def route_panel_channel(self, ctx: Context, parts: list[str]) -> None:
        await self._require(ctx)
        number = self._number(parts)
        picked = self._picked(ctx)
        if picked:
            channel = next((entry for entry in await self.guilds.channels(ctx.guild_id) if entry.channel_id == picked[0]), None)
            if channel is None or channel.kind != "text":
                raise InvalidArgument("config.channel_not_text")
        self.welcome.update_panel(ctx.guild_id, number, channel_id=picked[0] if picked else None)
        await ctx.replace(await self.builder(ctx, number, ctx.t("welcome.channel_set", channel=f"<#{picked[0]}>") if picked else ctx.t("welcome.channel_cleared")))

    async def route_panel_single(self, ctx: Context, parts: list[str]) -> None:
        await self._require(ctx)
        number = self._number(parts)
        panel = self.welcome.panel(ctx.guild_id, number)
        if panel is None:
            raise NexError("rolepanels.gone")
        self.welcome.update_panel(ctx.guild_id, number, single_mode=not panel.single_mode)
        await ctx.replace(await self.builder(ctx, number, ctx.t("rolepanels.single_on" if not panel.single_mode else "rolepanels.single_off")))

    async def route_panel_publish(self, ctx: Context, parts: list[str]) -> None:
        await self._require(ctx)
        number = self._number(parts)
        panel = await self.publish_panel(ctx.guild_id, number)
        await ctx.replace(await self.builder(ctx, number, ctx.t("rolepanels.published_in", channel=f"<#{panel.channel_id}>")))

    async def route_panel_delete(self, ctx: Context, parts: list[str]) -> None:
        await self._require(ctx)
        number = self._number(parts)
        panel = self.welcome.panel(ctx.guild_id, number)
        if panel is None:
            raise NexError("rolepanels.gone")
        if panel.message_id and panel.channel_id:
            try:
                await self.guilds.delete_message(panel.channel_id, panel.message_id, None)
            except RcordApiError as error:
                self.log.info("the message of role panel %s stayed: %s", number, error)
        self.welcome.delete_panel(ctx.guild_id, number)
        await ctx.replace(await self.panels_home(ctx, ctx.t("rolepanels.deleted", number=number)))

    def _slug(self, table: dict[str, str], raw: str | None, default: str) -> str:
        value = table.get(raw or default)
        if value is None:
            raise InvalidArgument("errors.bad_choice", value=raw or "", choices=", ".join(table))
        return value

    async def slash_message(self, ctx: Context, args: Args, kind: str) -> None:
        notes: list[str] = []
        prefix = self._prefix(kind)
        channel = args.channel("salon")
        if channel is not None:
            notes.append(await self.set_channel(ctx, kind, channel))
        mode = args.text("mode")
        if mode is not None:
            self.welcome.update_welcome(ctx.guild_id, **{f"{prefix}_mode": self._slug(MODE_SLUGS, mode, "texte")})
        text = args.text("texte")
        if text is not None:
            self.welcome.update_welcome(ctx.guild_id, **{f"{prefix}_text": await self.text_of(ctx, text)})
        background = args.text("fond")
        if background is not None:
            self.welcome.update_welcome(ctx.guild_id, **{f"{prefix}_background": await self.check_background(background)})
        enabled = args.boolean("actif")
        if enabled is not None:
            settings = self.welcome.welcome(ctx.guild_id)
            if enabled and (settings.join_channel_id if kind == "join" else settings.leave_channel_id) is None:
                raise InvalidArgument("welcome.no_channel")
            self.welcome.update_welcome(ctx.guild_id, **{f"{prefix}_enabled": enabled})
            notes.append(ctx.t("welcome.enabled" if enabled else "welcome.disabled"))
        if mode is not None or text is not None or background is not None:
            notes.append(ctx.t("config.saved_short"))
        await ctx.show(await self.message_panel(ctx, kind, lines(*notes) if notes else None))

    async def slash_join(self, ctx: Context, args: Args) -> None:
        await self.slash_message(ctx, args, "join")

    async def slash_leave(self, ctx: Context, args: Args) -> None:
        await self.slash_message(ctx, args, "leave")

    async def slash_dm(self, ctx: Context, args: Args) -> None:
        values: dict[str, object] = {}
        enabled = args.boolean("actif")
        if enabled is not None:
            values["dm_enabled"] = enabled
        text = args.text("texte")
        if text is not None:
            values["dm_text"] = await self.text_of(ctx, text)
        if values:
            self.welcome.update_welcome(ctx.guild_id, **values)
        await ctx.show(await self.message_panel(ctx, "join", ctx.t("config.saved_short") if values else None))

    async def slash_test(self, ctx: Context, args: Args) -> None:
        await self.test(ctx, "leave" if args.text("type") == "depart" else "join")

    async def slash_autoroles(self, ctx: Context, args: Args) -> None:
        action = args.text("action") or "voir"
        role = args.role("role")
        if action == "voir":
            await ctx.show(await self.autoroles_panel(ctx))
            return
        if role is None:
            raise InvalidArgument("autoroles.role_needed")
        if action == "retirer":
            if not self.welcome.remove_autorole(ctx.guild_id, role):
                raise InvalidArgument("autoroles.not_listed")
            await ctx.show(await self.autoroles_panel(ctx, ctx.t("autoroles.removed", role=f"<@&{role}>")))
            return
        mode = self._slug(AUTOROLE_SLUGS, args.text("mode"), "immediat")
        delay = args.duration("delai") or 0
        note = await self.add_autorole(ctx, role, mode, delay)
        await ctx.show(await self.autoroles_panel(ctx, note))

    async def slash_rules(self, ctx: Context, args: Args) -> None:
        values: dict[str, object] = {}
        title = args.text("titre")
        if title is not None:
            values["title"] = title.strip()[:RULES_TITLE_MAX] or None
        body = args.text("texte")
        if body is not None:
            values["body"] = body.replace("\\n", "\n").strip() or None
        channel = args.channel("salon")
        if channel is not None:
            found = next((entry for entry in await self.guilds.channels(ctx.guild_id) if entry.channel_id == channel), None)
            if found is None or found.kind != "text":
                raise InvalidArgument("config.channel_not_text")
            values["channel_id"] = channel
        if values:
            self.welcome.update_rules(ctx.guild_id, **values)
        note = ctx.t("config.saved_short") if values else None
        if args.boolean("publier"):
            published = await self.publish_rules(ctx.guild_id, None)
            note = ctx.t("rules.published_in", channel=f"<#{published}>")
        await ctx.show(await self.rules_panel(ctx, note))

    async def slash_panels(self, ctx: Context, args: Args) -> None:
        await ctx.show(await self.panels_home(ctx))

    async def slash_panel_create(self, ctx: Context, args: Args) -> None:
        if len(self.welcome.panels(ctx.guild_id)) >= PANELS_MAX:
            raise InvalidArgument("rolepanels.too_many", maximum=PANELS_MAX)
        title = (args.text("titre") or "").strip()
        if not title:
            raise InvalidArgument("rolepanels.no_title")
        panel = self.welcome.create_panel(ctx.guild_id, title[:PANEL_TITLE_MAX])
        values: dict[str, object] = {}
        description = args.text("description")
        if description:
            values["description"] = description.replace("\\n", "\n").strip()[:PANEL_TEXT_MAX]
        style = args.text("style")
        if style is not None:
            values["style"] = "menu" if style == "menu" else "buttons"
        single = args.boolean("choix_unique")
        if single is not None:
            values["single_mode"] = single
        maximum = args.integer("maximum")
        if maximum is not None:
            values["max_roles"] = self._max(str(maximum))
        required = args.role("role_requis")
        if required is not None:
            values["required_role_id"] = required
        if values:
            self.welcome.update_panel(ctx.guild_id, panel.number, **values)
        await ctx.show(await self.builder(ctx, panel.number, ctx.t("rolepanels.created", number=panel.number)))

    async def slash_panel_publish(self, ctx: Context, args: Args) -> None:
        number = args.integer("numero") or 0
        channel = args.channel("salon")
        if self.welcome.panel(ctx.guild_id, number) is None:
            raise NexError("rolepanels.gone")
        if channel is not None:
            found = next((entry for entry in await self.guilds.channels(ctx.guild_id) if entry.channel_id == channel), None)
            if found is None or found.kind != "text":
                raise InvalidArgument("config.channel_not_text")
            self.welcome.update_panel(ctx.guild_id, number, channel_id=channel)
        panel = await self.publish_panel(ctx.guild_id, number)
        await ctx.show(await self.builder(ctx, number, ctx.t("rolepanels.published_in", channel=f"<#{panel.channel_id}>")))

    async def slash_mass(self, ctx: Context, args: Args) -> None:
        action = args.text("action") or "ajouter"
        if action == "arreter":
            task = self.mass_tasks.get(ctx.guild_id)
            if task is None or task.done():
                raise InvalidArgument("massrole.not_running")
            task.cancel()
            await ctx.show(Panel([notice("warning", ctx.t("massrole.report_title"), ctx.t("massrole.cancelling"))]))
            return
        if self.mass_running(ctx.guild_id):
            raise InvalidArgument("massrole.running")
        role_id = args.role("role")
        if role_id is None:
            raise InvalidArgument("autoroles.role_needed")
        roles = await self.guilds.roles(ctx.guild_id)
        role = next((entry for entry in roles if entry["id"] == role_id), None)
        if role is None or role_id == ctx.guild_id:
            raise InvalidArgument("config.role_invalid")
        await assignable_role(self.access, ctx.guild_id, role_id)
        target = args.text("cible") or "humains"
        task = asyncio.get_running_loop().create_task(self.mass_run(ctx.guild_id, ctx.channel_id, action, role_id, target, ctx.author_id))
        self.mass_tasks[ctx.guild_id] = task
        task.add_done_callback(lambda done: self.mass_tasks.pop(ctx.guild_id, None) if self.mass_tasks.get(ctx.guild_id) is done else None)
        await ctx.show(Panel([notice("info", ctx.t("massrole.report_title"), ctx.t("massrole.started", role=f"<@&{role_id}>", target=ctx.t(f"massrole.targets.{target}")))]))

    def join_summary(self, ctx: Context) -> str:
        settings = self.welcome.welcome(ctx.guild_id)
        if not settings.join_enabled:
            return ctx.t("config.disabled")
        return f"<#{settings.join_channel_id}> ({ctx.t(f'welcome.modes.{settings.join_mode}')})"

    def leave_summary(self, ctx: Context) -> str:
        settings = self.welcome.welcome(ctx.guild_id)
        if not settings.leave_enabled:
            return ctx.t("config.disabled")
        return f"<#{settings.leave_channel_id}> ({ctx.t(f'welcome.modes.{settings.leave_mode}')})"

    def autoroles_summary(self, ctx: Context) -> str:
        return ctx.t("autoroles.summary", count=len(self.welcome.autoroles(ctx.guild_id)))

    def rules_summary(self, ctx: Context) -> str:
        rules = self.welcome.rules(ctx.guild_id)
        return ctx.t("rules.published") if rules.message_id else ctx.t("rules.not_published")

    def panels_summary(self, ctx: Context) -> str:
        return ctx.t("rolepanels.count", count=len(self.welcome.panels(ctx.guild_id)))


def setup(host: Host) -> None:
    cog = WelcomeCog(host)
    registry = host.registry
    guard = (MANAGE_GUILD,)
    message = (Param("actif", "boolean"), Param("salon", "channel"), Param("mode", "word", choices=tuple(MODE_SLUGS)), Param("texte", "text", max_length=SLASH_TEXT_MAX), Param("fond", "text", max_length=400))
    registry.add(Command(("config", "accueil", "arrivee"), cog.slash_join, message, permissions=guard))
    registry.add(Command(("config", "accueil", "depart"), cog.slash_leave, message, permissions=guard))
    registry.add(Command(("config", "accueil", "mp"), cog.slash_dm, (Param("actif", "boolean"), Param("texte", "text", max_length=SLASH_TEXT_MAX)), permissions=guard))
    registry.add(Command(("config", "accueil", "tester"), cog.slash_test, (Param("type", "word", required=True, choices=("arrivee", "depart")),), permissions=guard, cooldown=10.0))
    registry.add(
        Command(
            ("config", "autoroles"),
            cog.slash_autoroles,
            (Param("action", "word", required=True, choices=("voir", "ajouter", "retirer")), Param("role", "role"), Param("mode", "word", choices=tuple(AUTOROLE_SLUGS)), Param("delai", "duration")),
            permissions=guard,
            bot_permissions=GRANT_ROLES,
        )
    )
    registry.add(
        Command(
            ("config", "reglement"),
            cog.slash_rules,
            (Param("salon", "channel"), Param("titre", "text", max_length=RULES_TITLE_MAX), Param("texte", "text", max_length=SLASH_TEXT_MAX), Param("publier", "boolean")),
            permissions=guard,
        )
    )
    registry.add(Command(("config", "panneaux-roles", "voir"), cog.slash_panels, permissions=guard))
    registry.add(
        Command(
            ("config", "panneaux-roles", "creer"),
            cog.slash_panel_create,
            (
                Param("titre", "text", required=True, max_length=PANEL_TITLE_MAX),
                Param("description", "text", max_length=PANEL_TEXT_MAX),
                Param("style", "word", choices=("boutons", "menu")),
                Param("choix_unique", "boolean"),
                Param("maximum", "integer", min_value=0, max_value=PANEL_ROLES_MAX),
                Param("role_requis", "role"),
            ),
            permissions=guard,
        )
    )
    registry.add(Command(("config", "panneaux-roles", "publier"), cog.slash_panel_publish, (Param("numero", "integer", required=True, min_value=1), Param("salon", "channel")), permissions=guard))
    registry.add(
        Command(
            ("config", "role-masse"),
            cog.slash_mass,
            (Param("action", "word", required=True, choices=MASS_ACTIONS), Param("role", "role"), Param("cible", "word", choices=MASS_TARGETS)),
            permissions=guard,
            bot_permissions=GRANT_ROLES,
            cooldown=30.0,
        )
    )
    for group, kind in (("wj", "join"), ("wl", "leave")):
        registry.route(f"{group}:toggle", for_kind(cog.route_toggle, kind))
        registry.route(f"{group}:text", for_kind(cog.route_text_form, kind), answer="modal")
        registry.route(f"{group}:textsave", for_kind(cog.route_text_save, kind))
        registry.route(f"{group}:bg", for_kind(cog.route_background_form, kind), answer="modal")
        registry.route(f"{group}:bgsave", for_kind(cog.route_background_save, kind))
        registry.route(f"{group}:mode", for_kind(cog.route_mode, kind))
        registry.route(f"{group}:chan", for_kind(cog.route_channel, kind))
        registry.route(f"{group}:preview", for_kind(cog.route_preview, kind), answer="modal")
        registry.route(f"{group}:test", for_kind(cog.route_test, kind), answer="reply")
    registry.route("wj:dm", cog.route_dm)
    registry.route("wj:dmtext", cog.route_dm_form, answer="modal")
    registry.route("wj:dmsave", cog.route_dm_save)
    registry.route("wa:home", cog.route_autoroles_home)
    registry.route("wa:add", cog.route_autorole_add)
    registry.route("wa:pick", cog.route_autorole_pick)
    registry.route("wa:mode", cog.route_autorole_mode)
    registry.route("wa:delay", cog.route_autorole_delay_form, answer="modal")
    registry.route("wa:delaysave", cog.route_autorole_delay_save)
    registry.route("wa:remove", cog.route_autorole_remove)
    registry.route("wr:edit", cog.route_rules_form, answer="modal")
    registry.route("wr:save", cog.route_rules_save)
    registry.route("wr:chan", cog.route_rules_channel)
    registry.route("wr:publish", cog.route_rules_publish)
    registry.route("wp:home", cog.route_panels_home)
    registry.route("wp:open", cog.route_panel_open)
    registry.route("wp:new", cog.route_panel_new_form, answer="modal")
    registry.route("wp:newsave", cog.route_panel_new_save)
    registry.route("wp:edit", cog.route_panel_edit_form, answer="modal")
    registry.route("wp:editsave", cog.route_panel_edit_save)
    registry.route("wp:roles", cog.route_panel_roles)
    registry.route("wp:style", cog.route_panel_style)
    registry.route("wp:req", cog.route_panel_required)
    registry.route("wp:chan", cog.route_panel_channel)
    registry.route("wp:single", cog.route_panel_single)
    registry.route("wp:publish", cog.route_panel_publish)
    registry.route("wp:delete", cog.route_panel_delete)
    registry.public_route("rules:accept", cog.accept_rules, cooldown=RULES_COOLDOWN)
    registry.public_route("rp:t", cog.toggle_role, cooldown=PANEL_COOLDOWN)
    registry.public_route("rp:m", cog.pick_roles, cooldown=PANEL_COOLDOWN)
    host.events.on_join("welcome", cog.joined)
    host.events.on_leave("welcome", cog.left)
    host.events.on_verified("autoroles", cog.verified)
    host.events.every("delayed autoroles", PENDING_EVERY, cog.due_roles)
    sections = (
        ("arrivee", JOIN_EMOJI, cog.join_panel, cog.join_summary),
        ("depart", LEAVE_EMOJI, cog.leave_panel, cog.leave_summary),
        ("autoroles", AUTOROLE_EMOJI, cog.autoroles_panel, cog.autoroles_summary),
        ("reglement", RULES_EMOJI, cog.rules_panel, cog.rules_summary),
        ("panneaux", PANEL_EMOJI, cog.panels_home, cog.panels_summary),
    )
    for name, emoji, build, summary in sections:
        host.sections.add(ConfigSection(name, emoji, "welcome", build, summary))
