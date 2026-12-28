from __future__ import annotations

import asyncio
import random
from collections import OrderedDict, deque
from dataclasses import replace
from urllib.parse import urlsplit

from rcord_bot import ButtonBuilder, ForbiddenError, Intents, Permissions, RcordApiError, TextInputBuilder
from rcord_bot.files import AttachmentBuilder
from rcord_bot.models import Message

from ..core.assign import assignable_role, bot_top
from ..core.automod import (
    ACTIONS,
    CHECK_ORDER,
    CONTENT_RULES,
    ENTRY_MAX,
    EXEMPT_CHANNELS_MAX,
    EXEMPT_ROLES_MAX,
    LIMITS,
    LIST_MAX,
    LISTED_RULES,
    PERCENT_HIGH,
    PERCENT_LOW,
    WINDOW_RULES,
    BurstGuard,
    FloodTracker,
    Hit,
    RuleConfig,
    WordPattern,
    check_content,
    check_flood,
    clean_domain,
    invite_refs,
)
from ..core.captcha import ANSWER_MAX, CHALLENGE_SECONDS, code_canonical, digest, new_code, new_salt, same, text_canonical, text_challenge
from ..core.commands import AnswerMode, Args, Command, Context, Param, RouteHandler
from ..core.errors import InvalidArgument, NexError
from ..core.events import MemberJoin, MemberLeave, MemberVerified, MessageEdit
from ..core.guilds import AuditEntry, Overwrite
from ..core.host import Host
from ..core.locks import SEND, ChannelLocker, EveryoneRule
from ..core.media import adult_elsewhere, channel_chain
from ..core.mentions import AllowedMentions
from ..core.migrations import AUTOMOD_RULES
from ..core.parsers import TIMEOUT_MAX, fmt_dur, truncate
from ..core.permissions import GRANT_ROLES, missing, names_of
from ..core.pipeline import Verdict
from ..core.png_engine import render_captcha
from ..core.sections import ConfigSection
from ..core.security_store import Challenge, Lockdown, SecuritySettings, SecurityStore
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
    lines,
    menu,
    modal,
    notice,
    public_id,
    role_menu,
    text_field,
    user_menu,
)

NAME = "security"
MANAGE_GUILD = Permissions.MANAGE_GUILD
VIEW = Permissions.VIEW_CHANNEL
ALWAYS_EXEMPT = Permissions.ADMINISTRATOR | Permissions.MANAGE_GUILD
MODERATOR_BITS = Permissions.MANAGE_MESSAGES | Permissions.MODERATE_MEMBERS | Permissions.KICK_MEMBERS | Permissions.BAN_MEMBERS
DANGEROUS = (
    Permissions.ADMINISTRATOR
    | Permissions.MANAGE_GUILD
    | Permissions.MANAGE_ROLES
    | Permissions.MANAGE_CHANNELS
    | Permissions.MANAGE_WEBHOOKS
    | Permissions.BAN_MEMBERS
    | Permissions.KICK_MEMBERS
)
CAPTCHA_CHANNEL_BITS = VIEW | Permissions.SEND_MESSAGES | Permissions.ATTACH_FILES | Permissions.MANAGE_MESSAGES
NOTICE_SECONDS = 10.0
LIST_FORM_MAX = 4000
SEEN_MAX = 5_000
RAID_CHECK_EVERY = 5.0
CAPTCHA_CHECK_EVERY = 5.0
NUKE_POLL_EVERY = 10.0
NUKE_PAGE = 100
NUKE_QUIET_SECONDS = 300.0
NUKE_FAMILIES: dict[str, str] = {
    "channel_create": "channels",
    "channel_delete": "channels",
    "role_create": "roles",
    "role_delete": "roles",
    "webhook_create": "webhooks",
    "webhook_delete": "webhooks",
}
RULE_SLUGS: dict[str, str] = {
    "spam": "spam",
    "doublons": "duplicates",
    "mentions": "mentions",
    "majuscules": "caps",
    "emojis": "emojis",
    "zalgo": "zalgo",
    "invitations": "invites",
    "liens": "links",
    "mots": "words",
}
ACTION_SLUGS: dict[str, str] = {"supprimer": "delete", "avertir": "warn", "exclure": "timeout", "expulser": "kick"}
LIST_ACTIONS: tuple[str, ...] = ("ajouter", "retirer", "vider")
EXEMPT_ACTIONS: tuple[str, ...] = ("ajouter", "retirer")
YOUNG_ACTIONS: dict[str, str] = {"expulser": "kick", "quarantaine": "quarantine"}
EXEMPT_KINDS = ("text", "forum", "media", "category", "voice", "stage")
REVEALING_RULES = frozenset({"words", "links", "invites"})
ON = chr(0x2705)
OFF = chr(0x26D4)
WARN_MARK = chr(0x26A0) + chr(0xFE0F)
RULE_EMOJI = "\U0001F6E1️"
RAID_EMOJI = "\U0001F6A8"
NUKE_EMOJI = "\U0001F4A3"
CAPTCHA_EMOJI = "\U0001F9E9"
RAID_JOINS_RANGE = (2, 100)
RAID_WINDOW_RANGE = (1, 300)
RAID_MINUTES_RANGE = (1, 1_440)
AGE_RANGE = (0, 365)
NUKE_THRESHOLD_RANGE = (2, 50)
NUKE_WINDOW_RANGE = (5, 600)
ATTEMPTS_RANGE = (1, 10)
TIMEOUT_MINUTES_RANGE = (1, TIMEOUT_MAX // 60)
TRUSTED_MAX = 25
SLASH_TEXT_MAX = 1_000


def _in_range(value: int, bounds: tuple[int, int], name: str) -> int:
    low, high = bounds
    if not low <= value <= high:
        raise InvalidArgument("errors.out_of_range", name=name, low=low, high=high)
    return value


def _number(raw: str, bounds: tuple[int, int], name: str) -> int:
    text = raw.strip()
    if not text.lstrip("-").isdigit():
        raise InvalidArgument("errors.out_of_range", name=name, low=bounds[0], high=bounds[1])
    return _in_range(int(text), bounds, name)


def layered(category: Overwrite | None, own: Overwrite | None) -> EveryoneRule:
    if category is None:
        return EveryoneRule.of(own)
    if own is None:
        return EveryoneRule(False, category.allow, category.deny)
    return EveryoneRule(True, (category.allow & ~own.deny) | own.allow, (category.deny & ~own.allow) | own.deny)


class SecurityCog:
    def __init__(self, host: Host) -> None:
        self.host = host
        self.services = host.services
        self.store = host.services.store
        self.security = SecurityStore(self.store)
        self.access = host.services.access
        self.guilds = self.access.guilds
        self.outbox = host.services.outbox
        self.sanctions = host.services.sanctions
        self.catalog = host.services.catalog
        self.clock = host.services.clock
        self.events = host.events
        self.log = host.services.log.getChild("security")
        self.locker = ChannelLocker(self.store, self.guilds)
        self.flood = FloodTracker()
        self.burst = BurstGuard()
        self.noticed = BurstGuard()
        self.seen: OrderedDict[str, tuple[str, str, str | None]] = OrderedDict()
        self.joins: dict[str, deque[float]] = {}
        self.raid_guards: dict[str, asyncio.Lock] = {}
        self.nuke_actions: dict[tuple[str, str, str], deque[int]] = {}
        self.nuke_answered: dict[tuple[str, str], float] = {}
        self.audit_refused: set[str] = set()
        self.captcha_guard = asyncio.Lock()
        self.rng = host.randomness
        self.instance_host = (urlsplit(host.bot.rest.base_url).hostname or "").lower() or None

    def locale(self, guild_id: str) -> str:
        return self.sanctions.guild_locale(guild_id)

    def text(self, guild_id: str, key: str, **values: object) -> str:
        return self.catalog.text(self.locale(guild_id), key, **values)

    def _remember(self, message_id: str, author_id: str, content: str, thread_id: str | None) -> None:
        self.seen[message_id] = (author_id, content, thread_id)
        self.seen.move_to_end(message_id)
        while len(self.seen) > SEEN_MAX:
            self.seen.popitem(last=False)

    async def screen(self, message: Message) -> Verdict:
        guild_id = message.get("guild_id") or ""
        author_id = message["author_id"]
        content = message.get("content") or ""
        now = self.clock()
        thread_id = message.get("thread_id")
        self._remember(message["id"], author_id, content, thread_id)
        self.flood.record(guild_id, author_id, content, now)
        configs = self.security.automod(guild_id)
        if not any(config.enabled for config in configs.values()):
            return Verdict.ALLOW
        if self.security.settings(guild_id).captcha_channel_id == message["channel_id"]:
            return Verdict.ALLOW
        found = await self.evaluate(guild_id, author_id, message["channel_id"], thread_id, content, configs, now, flood=True)
        if found is None:
            return Verdict.ALLOW
        config, hit = found
        await self.enforce(guild_id, author_id, message["channel_id"], message["id"], thread_id is not None, config, hit, content, spoiler=message.get("spoiler") is True)
        return Verdict.BLOCK

    async def edited(self, event: MessageEdit) -> None:
        configs = self.security.automod(event.guild_id)
        if not any(configs[rule].enabled for rule in CONTENT_RULES):
            return
        known = self.seen.get(event.message_id)
        thread_id = event.thread_id
        if known is not None:
            author_id, before, seen_thread = known
            thread_id = thread_id or seen_thread
            if before == event.content:
                return
        else:
            stored = await self.guilds.stored_message(event.channel_id, event.message_id)
            if stored is None:
                return
            author_id = stored.author_id
        self._remember(event.message_id, author_id, event.content, thread_id)
        if author_id == self.guilds.bot_id:
            return
        member = await self.access.member_or_none(event.guild_id, author_id)
        if member is None or member.bot:
            return
        if self.security.settings(event.guild_id).captcha_channel_id == event.channel_id:
            return
        found = await self.evaluate(event.guild_id, author_id, event.channel_id, thread_id, event.content, configs, self.clock(), flood=False)
        if found is not None:
            config, hit = found
            await self.enforce(event.guild_id, author_id, event.channel_id, event.message_id, thread_id is not None, config, hit, event.content, spoiler=event.spoiler)

    async def evaluate(
        self,
        guild_id: str,
        author_id: str,
        channel_id: str,
        thread_id: str | None,
        content: str,
        configs: dict[str, RuleConfig],
        now: float,
        *,
        flood: bool,
    ) -> tuple[RuleConfig, Hit] | None:
        for rule in CHECK_ORDER:
            config = configs[rule]
            if not config.enabled or (not flood and rule not in CONTENT_RULES):
                continue
            if await self.channel_exempt(guild_id, config, channel_id, thread_id):
                continue
            hit = await self.detect(guild_id, author_id, config, content, now)
            if hit is None:
                continue
            if await self.member_exempt(guild_id, author_id, config):
                continue
            return config, hit
        return None

    async def blocked_rule(self, guild_id: str, author_id: str, channel_id: str, text: str) -> str | None:
        configs = self.security.automod(guild_id)
        if not text or not any(configs[rule].enabled for rule in CONTENT_RULES):
            return None
        found = await self.evaluate(guild_id, author_id, channel_id, None, text, configs, self.clock(), flood=False)
        return None if found is None else found[0].rule

    async def channel_exempt(self, guild_id: str, config: RuleConfig, channel_id: str, thread_id: str | None) -> bool:
        if not config.channels:
            return False
        return any(entry in config.channels for entry in await channel_chain(self.guilds, guild_id, channel_id, thread_id))

    async def detect(self, guild_id: str, author_id: str, config: RuleConfig, content: str, now: float) -> Hit | None:
        if config.rule in WINDOW_RULES:
            return check_flood(config, self.flood, guild_id, author_id, content, now)
        if config.rule == "invites":
            return await self.invite_hit(guild_id, config, content)
        return check_content(config, content, self.instance_host)

    async def invite_hit(self, guild_id: str, config: RuleConfig, content: str) -> Hit | None:
        refs = invite_refs(content)
        if refs.foreign:
            return Hit("invites", "discord")
        for ref in refs.local:
            if ref.host is not None and ref.host != self.instance_host:
                return Hit("invites", ref.host)
            target = await self.guilds.invite_guild(ref.code)
            if target is None or target == guild_id or target in config.entries:
                continue
            return Hit("invites", ref.code)
        return None

    async def member_exempt(self, guild_id: str, author_id: str, config: RuleConfig) -> bool:
        if await self.access.is_owner(guild_id, author_id):
            return True
        granted = await self.access.permissions(guild_id, author_id)
        if granted & ALWAYS_EXEMPT:
            return True
        member = await self.access.member_or_none(guild_id, author_id)
        held = set(() if member is None else member.role_ids)
        if held & config.roles:
            return True
        if not config.exempt_moderators:
            return False
        if granted & MODERATOR_BITS:
            return True
        return bool(held & set(self.store.settings(guild_id).moderator_roles))

    async def enforce(self, guild_id: str, author_id: str, channel_id: str, message_id: str, in_thread: bool, config: RuleConfig, hit: Hit, content: str, *, spoiler: bool = False) -> None:
        rule_name = self.text(guild_id, f"automod.rules.{config.rule}")
        reason = self.text(guild_id, "automod.reason", rule=rule_name)
        try:
            await self.guilds.delete_message(channel_id, message_id, reason)
        except RcordApiError as error:
            self.log.warning("AutoMod could not delete message %s in %s: %s", message_id, channel_id, error)
        now = self.clock()
        if not self.burst.allow((guild_id, author_id, config.rule), now):
            return
        applied = await self.sanction(guild_id, author_id, config, reason)
        if not in_thread and self.noticed.allow((guild_id, author_id, "notice"), now):
            await self.notify(guild_id, author_id, channel_id, rule_name)
        if config.log:
            adult = await adult_elsewhere(self.guilds, guild_id, channel_id, self.store.settings(guild_id).log_channel_id)
            veil = self.text(guild_id, "automod.log_adult") if adult else self.text(guild_id, "automod.log_spoiler") if spoiler else None
            fields = [
                Field(self.text(guild_id, "automod.log_member"), f"<@{author_id}>", True),
                Field(self.text(guild_id, "automod.log_channel"), f"<#{channel_id}>", True),
                Field(self.text(guild_id, "automod.log_action"), applied, True),
                Field(self.text(guild_id, "automod.log_detail"), veil if veil is not None and hit.rule in REVEALING_RULES else truncate(hit.detail, 200)),
                Field(self.text(guild_id, "automod.log_excerpt"), veil if veil is not None else truncate(content, 900) or self.text(guild_id, "automod.log_empty")),
            ]
            await self.sanctions.log_embed(guild_id, notice("warning", self.text(guild_id, "automod.log_title", rule=rule_name), fields=fields))

    async def sanction(self, guild_id: str, author_id: str, config: RuleConfig, reason: str) -> str:
        bot_id = self.guilds.bot_id
        try:
            if config.action == "warn":
                outcome = await self.sanctions.warn(guild_id, bot_id, author_id, reason, automatic=True)
            elif config.action == "timeout":
                outcome = await self.sanctions.timeout(guild_id, bot_id, author_id, config.timeout_secs, reason, automatic=True)
            elif config.action == "kick":
                outcome = await self.sanctions.kick(guild_id, bot_id, author_id, reason, automatic=True)
            else:
                return self.text(guild_id, "automod.actions.delete")
        except (NexError, RcordApiError) as error:
            self.log.warning("AutoMod could not sanction %s on %s: %s", author_id, guild_id, error)
            return self.text(guild_id, "automod.sanction_failed", action=self.text(guild_id, f"automod.actions.{config.action}"))
        return self.text(guild_id, "automod.sanction_case", action=self.text(guild_id, f"automod.actions.{config.action}"), case=outcome.case.number)

    async def notify(self, guild_id: str, author_id: str, channel_id: str, rule_name: str) -> None:
        try:
            sent = await self.outbox.send(channel_id, self.text(guild_id, "automod.notice", member=f"<@{author_id}>", rule=rule_name), allowed=AllowedMentions.only_users(author_id))
        except RcordApiError as error:
            self.log.info("AutoMod notice refused in %s: %s", channel_id, error)
            return
        self.vanish(channel_id, sent["id"])

    def vanish(self, channel_id: str, message_id: str, seconds: float = NOTICE_SECONDS) -> None:
        async def remove() -> None:
            try:
                await self.guilds.delete_message(channel_id, message_id, None)
            except RcordApiError as error:
                self.log.info("a temporary message %s stayed in %s: %s", message_id, channel_id, error)

        self.events.later("temporary message", seconds, remove)

    async def joined(self, event: MemberJoin) -> None:
        if event.bot:
            return
        settings = self.security.settings(event.guild_id)
        if settings.account_age_days > 0 and await self.young(event, settings):
            return
        if settings.raid_enabled:
            now = self.clock()
            times = self.joins.setdefault(event.guild_id, deque(maxlen=500))
            times.append(now)
            while times and now - times[0] > settings.raid_window_secs:
                times.popleft()
            if len(times) >= settings.raid_joins and self.security.lockdown(event.guild_id) is None:
                await self.start_raid(event.guild_id, settings, len(times))
        if self.security.lockdown(event.guild_id) is not None:
            event.raid = True

    async def young(self, event: MemberJoin, settings: SecuritySettings) -> bool:
        created = event.created_ms
        if created is None or int(self.clock() * 1000) - created >= settings.account_age_days * 86_400_000:
            return False
        reason = self.text(event.guild_id, "raid.young_reason", days=settings.account_age_days)
        if settings.young_action == "quarantine" and settings.quarantine_role_id:
            try:
                await self.guilds.add_role(event.guild_id, event.user_id, settings.quarantine_role_id, reason)
            except RcordApiError as error:
                self.log.warning("quarantine of %s on %s failed: %s", event.user_id, event.guild_id, error)
                return False
            event.stopped = True
            await self.sanctions.log_embed(event.guild_id, notice("warning", self.text(event.guild_id, "raid.quarantined_title"), self.text(event.guild_id, "raid.quarantined", member=f"<@{event.user_id}>", role=f"<@&{settings.quarantine_role_id}>", days=settings.account_age_days)))
            return True
        self.events.hush(event.guild_id, event.user_id)
        try:
            await self.sanctions.kick(event.guild_id, self.guilds.bot_id, event.user_id, reason, automatic=True)
        except (NexError, RcordApiError) as error:
            self.log.warning("kicking the young account %s on %s failed: %s", event.user_id, event.guild_id, error)
            return False
        event.stopped = True
        return True

    def guard_of(self, guild_id: str) -> asyncio.Lock:
        return self.raid_guards.setdefault(guild_id, asyncio.Lock())

    async def public_channels(self, guild_id: str) -> list[tuple[str, EveryoneRule]]:
        channels = await self.guilds.channels(guild_id)
        overwrites = await self.guilds.guild_overwrites(guild_id)
        roles = await self.guilds.roles(guild_id)
        base = next((role["permissions"] for role in roles if role["id"] == guild_id), 0)
        everyone = {entry.channel_id: entry for entry in overwrites if entry.target_id == guild_id and entry.kind == "role"}
        kept = {self.store.settings(guild_id).log_channel_id, self.security.settings(guild_id).captcha_channel_id} - {None}
        found: list[tuple[str, EveryoneRule]] = []
        for channel in channels:
            if channel.kind not in ("text", "forum", "media") or channel.channel_id in kept or self.store.lock_of(channel.channel_id) is not None:
                continue
            own = everyone.get(channel.channel_id)
            effective = layered(None if channel.parent_id is None else everyone.get(channel.parent_id), own)
            granted = (base & ~effective.deny) | effective.allow
            if granted & VIEW and granted & SEND:
                found.append((channel.channel_id, EveryoneRule.of(own)))
        return found

    async def start_raid(self, guild_id: str, settings: SecuritySettings, joins: int) -> int:
        async with self.guard_of(guild_id):
            if self.security.lockdown(guild_id) is not None:
                return 0
            now = int(self.clock())
            until = now + settings.raid_unlock_minutes * 60
            self.security.save_lockdown(Lockdown(guild_id, now, until, 0))
            reason = self.text(guild_id, "raid.lock_reason")
            locked = 0
            failed = 0
            for channel_id, rule in await self.public_channels(guild_id):
                try:
                    await self.locker.apply(guild_id, channel_id, rule, self.guilds.bot_id, reason, origin="raid")
                    locked += 1
                except (RcordApiError, NexError) as error:
                    failed += 1
                    self.log.warning("raid lock of %s on %s failed: %s", channel_id, guild_id, error)
            self.security.save_lockdown(Lockdown(guild_id, now, until, locked))
        body = self.text(guild_id, "raid.locked", joins=joins, seconds=settings.raid_window_secs, channels=locked, minutes=settings.raid_unlock_minutes)
        if failed:
            body = lines(body, WARN_MARK + " " + self.text(guild_id, "raid.lock_failed", count=failed))
        await self.sanctions.log_embed(guild_id, notice("error", self.text(guild_id, "raid.locked_title"), body))
        self.log.warning("raid detected on %s: %d joins, %d channels locked", guild_id, joins, locked)
        return locked

    async def lift_raid(self, guild_id: str) -> int:
        async with self.guard_of(guild_id):
            reason = self.text(guild_id, "raid.unlock_reason")
            released = 0
            for lock in self.store.locks_of(guild_id, "raid"):
                try:
                    await self.locker.release(guild_id, lock.channel_id, reason)
                    released += 1
                except NexError:
                    self.store.remove_lock(lock.channel_id)
                except RcordApiError as error:
                    self.log.warning("raid unlock of %s on %s failed: %s", lock.channel_id, guild_id, error)
                    self.store.remove_lock(lock.channel_id)
            self.security.clear_lockdown(guild_id)
            self.joins.pop(guild_id, None)
        await self.sanctions.log_embed(guild_id, notice("success", self.text(guild_id, "raid.lifted_title"), self.text(guild_id, "raid.lifted", channels=released)))
        return released

    async def expire_raids(self) -> None:
        for lockdown in self.security.due_lockdowns(int(self.clock())):
            await self.lift_raid(lockdown.guild_id)

    async def poll_nuke(self) -> None:
        for settings in self.security.nuke_guilds():
            guild_id = settings.guild_id
            try:
                entries = await self.guilds.audit_entries(guild_id, settings.nuke_cursor, NUKE_PAGE)
            except ForbiddenError:
                if guild_id not in self.audit_refused:
                    self.audit_refused.add(guild_id)
                    self.log.warning("anti-nuke of %s cannot read the audit log", guild_id)
                continue
            except RcordApiError as error:
                self.log.warning("anti-nuke of %s could not read the audit log: %s", guild_id, error)
                continue
            self.audit_refused.discard(guild_id)
            if not entries:
                continue
            self.security.update(guild_id, nuke_cursor=entries[-1].entry_id)
            await self.inspect_entries(guild_id, settings, entries)

    async def inspect_entries(self, guild_id: str, settings: SecuritySettings, entries: list[AuditEntry]) -> None:
        trusted = set(self.security.trusted(guild_id))
        owner = await self.guilds.owner_id(guild_id)
        for entry in entries:
            actor = entry.actor_id
            created = entry.created_at
            family = NUKE_FAMILIES.get(entry.action)
            if family is None or actor is None or actor in (self.guilds.bot_id, owner) or actor in trusted:
                continue
            times = self.nuke_actions.setdefault((guild_id, actor, family), deque(maxlen=200))
            times.append(created)
            while times and created - times[0] > settings.nuke_window_secs:
                times.popleft()
            if len(times) >= settings.nuke_threshold:
                await self.answer_nuke(guild_id, actor, family, len(times))

    async def answer_nuke(self, guild_id: str, actor_id: str, family: str, count: int) -> None:
        key = (guild_id, actor_id)
        now = self.clock()
        if now - self.nuke_answered.get(key, -NUKE_QUIET_SECONDS) < NUKE_QUIET_SECONDS:
            return
        self.nuke_answered[key] = now
        roles = await self.guilds.roles(guild_id)
        member = await self.access.member_or_none(guild_id, actor_id)
        top = await bot_top(self.access, guild_id, roles)
        granted = await self.access.permissions(guild_id, self.guilds.bot_id)
        reason = self.text(guild_id, "nuke.reason", action=self.text(guild_id, f"nuke.families.{family}"), count=count)
        removed: list[str] = []
        kept: list[str] = []
        for role in roles:
            if member is None or role["id"] not in member.role_ids or not role["permissions"] & DANGEROUS:
                continue
            if role["position"] >= top or missing(granted, role["permissions"]):
                kept.append(role["name"])
                continue
            try:
                await self.guilds.remove_role(guild_id, actor_id, role["id"], reason)
                removed.append(role["name"])
            except RcordApiError as error:
                self.log.warning("anti-nuke could not remove %s from %s: %s", role["id"], actor_id, error)
                kept.append(role["name"])
        none = self.text(guild_id, "config.none")
        name = actor_id if member is None else member.name
        fields = [
            Field(self.text(guild_id, "nuke.field_member"), f"<@{actor_id}> ({name})", True),
            Field(self.text(guild_id, "nuke.field_action"), self.text(guild_id, f"nuke.families.{family}"), True),
            Field(self.text(guild_id, "nuke.field_count"), str(count), True),
            Field(self.text(guild_id, "nuke.field_removed"), ", ".join(removed) or none),
            Field(self.text(guild_id, "nuke.field_kept"), ", ".join(kept) or none),
        ]
        await self.sanctions.log_embed(guild_id, notice("error", self.text(guild_id, "nuke.alert_title"), self.text(guild_id, "nuke.alert"), fields=fields))
        owner = await self.guilds.owner_id(guild_id)
        server = await self.guilds.guild_name(guild_id)
        message = self.text(
            guild_id,
            "nuke.owner_dm",
            server=server,
            member=f"{name} ({actor_id})",
            action=self.text(guild_id, f"nuke.families.{family}"),
            count=count,
            removed=", ".join(removed) or none,
            kept=", ".join(kept) or none,
        )
        await self.outbox.dm(owner, message)

    async def captcha_join(self, event: MemberJoin) -> None:
        if event.bot:
            return
        settings = self.security.settings(event.guild_id)
        if not settings.captcha_enabled or settings.captcha_channel_id is None:
            return
        event.verification_pending = True
        if settings.captcha_unverified_role_id:
            try:
                await self.guilds.add_role(event.guild_id, event.user_id, settings.captcha_unverified_role_id, self.text(event.guild_id, "captcha.role_reason"))
            except RcordApiError as error:
                self.log.warning("captcha could not give the unverified role to %s on %s: %s", event.user_id, event.guild_id, error)
        await self.issue(event.guild_id, event.user_id, settings)

    async def issue(self, guild_id: str, user_id: str, settings: SecuritySettings) -> Challenge | None:
        channel_id = settings.captcha_channel_id
        if channel_id is None:
            return None
        previous = self.security.challenge(guild_id, user_id)
        if previous is not None and previous.message_id:
            self.vanish(previous.channel_id, previous.message_id, 0)
        code = new_code(self.rng)
        salt = new_salt()
        image = await asyncio.to_thread(render_captcha, code, random.Random(self.rng.getrandbits(64)))
        locale = self.services.locale_for(guild_id, user_id)
        prompt = self.catalog.text(locale, "captcha.prompt", member=f"<@{user_id}>", minutes=CHALLENGE_SECONDS // 60, attempts=settings.captcha_attempts)
        row = buttons(
            button("primary", public_id("cap", "answer", user_id), self.catalog.text(locale, "captcha.answer_button")),
            button("secondary", public_id("cap", "alt", user_id), self.catalog.text(locale, "captcha.alt_button")) if settings.captcha_text_alt else None,
        )
        attachment = AttachmentBuilder(image, name="verification.png", description=self.catalog.text(locale, "captcha.image_alt"))
        try:
            sent = await self.outbox.send(channel_id, prompt, components=[] if row is None else [row], files=[attachment], allowed=AllowedMentions.only_users(user_id))
        except RcordApiError as error:
            self.log.warning("captcha could not post the challenge of %s in %s: %s", user_id, channel_id, error)
            return None
        now = int(self.clock())
        challenge = Challenge(guild_id, user_id, "image", digest(code_canonical(code), salt), salt, now + CHALLENGE_SECONDS, 0, False, channel_id, sent["id"], now)
        self.security.save_challenge(challenge)
        return challenge

    async def check_answer(self, guild_id: str, user_id: str, answer: str) -> tuple[str, int]:
        async with self.captcha_guard:
            challenge = self.security.challenge(guild_id, user_id)
            if challenge is None:
                return "none", 0
            if challenge.expires_at <= int(self.clock()):
                await self.fail(challenge, "captcha.reason_expired")
                return "expired", 0
            canonical = code_canonical(answer) if challenge.kind == "image" else text_canonical(answer, self.catalog)
            if canonical and same(digest(canonical, challenge.salt), challenge.answer_digest):
                await self.passed(challenge)
                return "passed", 0
            attempts = self.security.record_attempt(guild_id, user_id)
            allowed = self.security.settings(guild_id).captcha_attempts
            if attempts >= allowed:
                await self.fail(challenge, "captcha.reason_attempts")
                return "failed", 0
            return "wrong", allowed - attempts

    async def passed(self, challenge: Challenge) -> None:
        guild_id = challenge.guild_id
        user_id = challenge.user_id
        self.security.delete_challenge(guild_id, user_id)
        settings = self.security.settings(guild_id)
        reason = self.text(guild_id, "captcha.role_reason")
        if settings.captcha_unverified_role_id:
            try:
                await self.guilds.remove_role(guild_id, user_id, settings.captcha_unverified_role_id, reason)
            except RcordApiError as error:
                self.log.warning("captcha could not remove the unverified role of %s: %s", user_id, error)
        if settings.captcha_verified_role_id:
            try:
                await self.guilds.add_role(guild_id, user_id, settings.captcha_verified_role_id, reason)
            except RcordApiError as error:
                self.log.warning("captcha could not give the verified role to %s: %s", user_id, error)
        self.security.bump(guild_id, "captcha_passed")
        if challenge.message_id:
            self.vanish(challenge.channel_id, challenge.message_id, 0)
        await self.events.member_verified(MemberVerified(guild_id, user_id))

    async def fail(self, challenge: Challenge, reason_key: str) -> None:
        guild_id = challenge.guild_id
        self.security.delete_challenge(guild_id, challenge.user_id)
        self.security.bump(guild_id, "captcha_failed")
        if challenge.message_id:
            self.vanish(challenge.channel_id, challenge.message_id, 0)
        self.events.hush(guild_id, challenge.user_id)
        try:
            await self.sanctions.kick(guild_id, self.guilds.bot_id, challenge.user_id, self.text(guild_id, reason_key), automatic=True)
        except (NexError, RcordApiError) as error:
            self.log.warning("captcha could not kick %s from %s: %s", challenge.user_id, guild_id, error)
            return
        self.security.bump(guild_id, "captcha_kicked")

    async def expire_challenges(self) -> None:
        for challenge in self.security.due_challenges(int(self.clock())):
            async with self.captcha_guard:
                current = self.security.challenge(challenge.guild_id, challenge.user_id)
                if current is None or current.expires_at > int(self.clock()):
                    continue
                await self.fail(current, "captcha.reason_expired")

    async def typed(self, message: Message) -> Verdict:
        guild_id = message.get("guild_id") or ""
        settings = self.security.settings(guild_id)
        if not settings.captcha_enabled or message["channel_id"] != settings.captcha_channel_id:
            return Verdict.ALLOW
        author_id = message["author_id"]
        if self.security.challenge(guild_id, author_id) is None:
            return Verdict.ALLOW
        try:
            await self.guilds.delete_message(message["channel_id"], message["id"], None)
        except RcordApiError as error:
            self.log.info("captcha could not delete a typed answer: %s", error)
        result, remaining = await self.check_answer(guild_id, author_id, (message.get("content") or "")[:ANSWER_MAX])
        locale = self.services.locale_for(guild_id, author_id)
        key = {"passed": "captcha.typed_passed", "wrong": "captcha.typed_wrong", "failed": "captcha.typed_failed", "expired": "captcha.typed_failed"}.get(result)
        if key is not None:
            try:
                sent = await self.outbox.send(message["channel_id"], self.catalog.text(locale, key, member=f"<@{author_id}>", remaining=remaining), allowed=AllowedMentions.only_users(author_id))
                self.vanish(message["channel_id"], sent["id"])
            except RcordApiError as error:
                self.log.info("captcha could not answer in the verification channel: %s", error)
        return Verdict.BLOCK

    def _owner_of(self, ctx: Context, parts: list[str]) -> str:
        if not parts or parts[0] != ctx.author_id:
            raise NexError("captcha.not_yours")
        return parts[0]

    async def answer_form(self, ctx: Context, parts: list[str]) -> None:
        user_id = self._owner_of(ctx, parts)
        if self.security.challenge(ctx.guild_id, user_id) is None:
            raise NexError("captcha.none")
        field = text_field("reponse", ctx.t("captcha.answer_label"), placeholder=ctx.t("captcha.answer_placeholder"), max_length=ANSWER_MAX)
        await ctx.modal(modal(public_id("cap", "submit", user_id), ctx.t("captcha.answer_title"), field))

    async def answer_submit(self, ctx: Context, parts: list[str]) -> None:
        user_id = self._owner_of(ctx, parts)
        answer = "" if ctx.interaction is None else (ctx.interaction.field("reponse") or "")
        result, remaining = await self.check_answer(ctx.guild_id, user_id, answer[:ANSWER_MAX])
        if result == "passed":
            await ctx.show(Panel([notice("success", ctx.t("captcha.passed_title"), ctx.t("captcha.passed"))]))
        elif result == "wrong":
            await ctx.show(Panel([notice("warning", ctx.t("captcha.wrong_title"), ctx.t("captcha.wrong", remaining=remaining))]))
        elif result in ("failed", "expired"):
            await ctx.show(Panel([notice("error", ctx.t("captcha.failed_title"), ctx.t("captcha.failed"))]))
        else:
            raise NexError("captcha.none")

    async def alternative(self, ctx: Context, parts: list[str]) -> None:
        user_id = self._owner_of(ctx, parts)
        if not self.security.settings(ctx.guild_id).captcha_text_alt:
            raise NexError("captcha.alt_disabled")
        async with self.captcha_guard:
            challenge = self.security.challenge(ctx.guild_id, user_id)
            if challenge is None:
                raise NexError("captcha.none")
            question = challenge.question
            if not challenge.alt_used or question is None:
                built = text_challenge(self.catalog, ctx.locale, self.rng)
                salt = new_salt()
                question = built.question
                self.security.save_challenge(
                    replace(challenge, kind="text", answer_digest=digest(built.canonical, salt), salt=salt, expires_at=int(self.clock()) + CHALLENGE_SECONDS, alt_used=True, question=question)
                )
        body = lines(question, "", ctx.t("captcha.alt_help", minutes=CHALLENGE_SECONDS // 60))
        await ctx.show(Panel([notice("info", ctx.t("captcha.alt_title"), body)]).with_rows(buttons(button("primary", public_id("cap", "answer", user_id), ctx.t("captcha.answer_button")))))

    async def left(self, event: MemberLeave) -> None:
        challenge = self.security.challenge(event.guild_id, event.user_id)
        if challenge is None:
            return
        self.security.delete_challenge(event.guild_id, event.user_id)
        if challenge.message_id:
            self.vanish(challenge.channel_id, challenge.message_id, 0)

    def _title(self, ctx: Context, key: str, emoji: str) -> str:
        return f"{emoji} {ctx.t(key)}"

    def _state(self, ctx: Context, enabled: bool) -> str:
        return f"{ON} {ctx.t('config.enabled')}" if enabled else f"{OFF} {ctx.t('config.disabled')}"

    async def _lacking(self, ctx: Context, bits: int, channel: str | None = None) -> str | None:
        lacking = await self.access.bot_missing(ctx.guild_id, bits, channel)
        if not lacking:
            return None
        return WARN_MARK + " " + ctx.t("security.bot_lacks", permissions=", ".join(ctx.t(f"permissions.{name}") for name in names_of(lacking)))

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

    def rule_summary(self, ctx: Context, config: RuleConfig) -> str:
        action = ctx.t(f"automod.actions.{config.action}")
        if config.action == "timeout":
            action = ctx.t("automod.timeout_for", duration=fmt_dur(config.timeout_secs, ctx.locale))
        return f"{ON if config.enabled else OFF} {ctx.t(f'automod.rules.{config.rule}')} : {action}"

    def threshold_text(self, ctx: Context, config: RuleConfig) -> str | None:
        rule = config.rule
        if rule in WINDOW_RULES:
            return ctx.t(f"automod.limits.{rule}", count=config.limit, seconds=config.window)
        if rule == "caps":
            return ctx.t("automod.limits.caps", count=config.limit, percent=config.percent)
        if rule in ("mentions", "emojis", "zalgo"):
            return ctx.t(f"automod.limits.{rule}", count=config.limit)
        return None

    async def automod_home(self, ctx: Context, note: str | None = None) -> Panel:
        configs = self.security.automod(ctx.guild_id)
        summary = "\n".join(self.rule_summary(ctx, configs[rule]) for rule in AUTOMOD_RULES)
        warnings = [line for line in [await self._lacking(ctx, Permissions.MANAGE_MESSAGES)] if line]
        embed = card(
            self._title(ctx, "config.sections.automod", RULE_EMOJI),
            color=category_color("security"),
            description=lines(ctx.t("automod.intro"), *warnings),
            fields=[Field(ctx.t("automod.field_rules"), summary)],
            footer=ctx.t("automod.footer"),
        )
        choices = [
            Choice(ctx.t(f"automod.rules.{rule}"), rule, description=ctx.t(f"automod.blurb.{rule}"), emoji=ON if configs[rule].enabled else OFF)
            for rule in AUTOMOD_RULES
        ]
        panel = Panel([embed], [menu(ctx.pid("am", "rule"), ctx.t("automod.pick_rule"), choices)]).with_rows(
            buttons(button("secondary", ctx.pid("am", "test"), ctx.t("automod.test_button")), self._back(ctx))
        )
        return self._with_note(note, panel, ctx)

    async def rule_panel(self, ctx: Context, rule: str, note: str | None = None) -> Panel:
        config = self.security.rule(ctx.guild_id, rule)
        none = ctx.t("config.none")
        fields = [
            Field(ctx.t("automod.field_state"), self._state(ctx, config.enabled), True),
            Field(ctx.t("automod.field_action"), self.rule_summary(ctx, config).split(" : ", 1)[1], True),
        ]
        threshold = self.threshold_text(ctx, config)
        if threshold:
            fields.append(Field(ctx.t("automod.field_threshold"), threshold, True))
        fields.append(Field(ctx.t("automod.field_channels"), " ".join(f"<#{channel}>" for channel in sorted(config.channels)) or none))
        fields.append(Field(ctx.t("automod.field_roles"), " ".join(f"<@&{role}>" for role in sorted(config.roles)) or none))
        fields.append(Field(ctx.t("automod.field_moderators"), ctx.t("config.on" if config.exempt_moderators else "config.off"), True))
        fields.append(Field(ctx.t("automod.field_log"), ctx.t("config.on" if config.log else "config.off"), True))
        if rule in LISTED_RULES:
            shown = ", ".join(config.entries[:30]) + (" …" if len(config.entries) > 30 else "")
            fields.append(Field(ctx.t(f"automod.list_titles.{rule}", count=len(config.entries)), truncate(shown, 1000) or ctx.t(f"automod.list_empty.{rule}")))
        warnings: list[str] = []
        needed = {"delete": Permissions.MANAGE_MESSAGES, "warn": Permissions.MANAGE_MESSAGES | Permissions.MODERATE_MEMBERS, "timeout": Permissions.MANAGE_MESSAGES | Permissions.MODERATE_MEMBERS, "kick": Permissions.MANAGE_MESSAGES | Permissions.KICK_MEMBERS}[config.action]
        lacking = await self._lacking(ctx, needed)
        if lacking:
            warnings.append(lacking)
        embed = card(f"{RULE_EMOJI} {ctx.t(f'automod.rules.{rule}')}", color=category_color("security"), description=lines(ctx.t(f"automod.help.{rule}"), *warnings), fields=fields)
        first = buttons(
            button("secondary" if config.enabled else "success", ctx.pid("am", "toggle", rule), ctx.t("automod.turn_off" if config.enabled else "automod.turn_on")),
            button("primary", ctx.pid("am", "limits", rule), ctx.t("automod.edit_limits")),
            button("primary", ctx.pid("am", "list", rule), ctx.t("automod.edit_list")) if rule in LISTED_RULES else None,
            button("secondary", ctx.pid("am", "mods", rule), ctx.t("automod.moderators_toggle")),
            button("secondary", ctx.pid("am", "log", rule), ctx.t("automod.log_toggle")),
        )
        actions = menu(ctx.pid("am", "action", rule), ctx.t("automod.pick_action"), [Choice(ctx.t(f"automod.actions.{action}"), action, default=action == config.action) for action in ACTIONS])
        channels = channel_menu(ctx.pid("am", "chan", rule), ctx.t("automod.pick_channels"), kinds=EXEMPT_KINDS, current=sorted(config.channels), min_values=0, max_values=25)
        roles = role_menu(ctx.pid("am", "roles", rule), ctx.t("automod.pick_roles"), current=sorted(config.roles), min_values=0, max_values=EXEMPT_ROLES_MAX)
        back = buttons(back_button(ctx.t, ctx.pid("am", "home"), ctx.t("automod.back_rules")))
        return self._with_note(note, Panel([embed]).with_rows(first, actions, channels, roles, back), ctx)

    async def raid_panel(self, ctx: Context, note: str | None = None) -> Panel:
        settings = self.security.settings(ctx.guild_id)
        lockdown = self.security.lockdown(ctx.guild_id)
        none = ctx.t("config.none")
        age = ctx.t("raid.age_off") if settings.account_age_days == 0 else ctx.t(
            "raid.age_on",
            days=settings.account_age_days,
            action=ctx.t(f"raid.young.{settings.young_action}"),
        )
        fields = [
            Field(ctx.t("automod.field_state"), self._state(ctx, settings.raid_enabled), True),
            Field(ctx.t("raid.field_threshold"), ctx.t("raid.threshold", joins=settings.raid_joins, seconds=settings.raid_window_secs), True),
            Field(ctx.t("raid.field_unlock"), ctx.t("raid.unlock_after", minutes=settings.raid_unlock_minutes), True),
            Field(ctx.t("raid.field_age"), age),
            Field(ctx.t("raid.field_quarantine"), f"<@&{settings.quarantine_role_id}>" if settings.quarantine_role_id else none, True),
        ]
        if lockdown is not None:
            fields.append(Field(ctx.t("raid.field_active"), ctx.t("raid.active", channels=lockdown.channels, until=f"<t:{lockdown.until_at}:R>")))
        warnings = [
            line
            for line in [
                self._members_intent(ctx),
                await self._lacking(ctx, Permissions.MANAGE_ROLES),
                await self._lacking(ctx, GRANT_ROLES) if settings.account_age_days and settings.young_action == "quarantine" else None,
                await self._lacking(ctx, Permissions.KICK_MEMBERS) if settings.account_age_days and settings.young_action == "kick" else None,
            ]
            if line
        ]
        embed = card(self._title(ctx, "config.sections.antiraid", RAID_EMOJI), color=category_color("security"), description=lines(ctx.t("raid.intro"), *warnings), fields=fields)
        first = buttons(
            button("secondary" if settings.raid_enabled else "success", ctx.pid("ar", "toggle"), ctx.t("automod.turn_off" if settings.raid_enabled else "automod.turn_on")),
            button("primary", ctx.pid("ar", "limits"), ctx.t("automod.edit_limits")),
            button("danger", ctx.pid("ar", "lift"), ctx.t("raid.lift_button")) if lockdown is not None else None,
        )
        young = menu(ctx.pid("ar", "young"), ctx.t("raid.pick_young"), [Choice(ctx.t(f"raid.young.{value}"), value, default=value == settings.young_action) for value in ("kick", "quarantine")])
        quarantine = role_menu(ctx.pid("ar", "qrole"), ctx.t("raid.pick_quarantine"), current=[settings.quarantine_role_id] if settings.quarantine_role_id else [], min_values=0)
        return self._with_note(note, Panel([embed]).with_rows(first, young, quarantine, buttons(self._back(ctx))), ctx)

    async def nuke_panel(self, ctx: Context, note: str | None = None) -> Panel:
        settings = self.security.settings(ctx.guild_id)
        trusted = self.security.trusted(ctx.guild_id)
        fields = [
            Field(ctx.t("automod.field_state"), self._state(ctx, settings.nuke_enabled), True),
            Field(ctx.t("nuke.field_threshold"), ctx.t("nuke.threshold", count=settings.nuke_threshold, seconds=settings.nuke_window_secs), True),
            Field(ctx.t("nuke.field_trusted"), " ".join(f"<@{user}>" for user in trusted) or ctx.t("config.none")),
        ]
        warnings = [line for line in [await self._lacking(ctx, Permissions.VIEW_AUDIT_LOG), await self._lacking(ctx, GRANT_ROLES)] if line]
        embed = card(self._title(ctx, "config.sections.antinuke", NUKE_EMOJI), color=category_color("security"), description=lines(ctx.t("nuke.intro"), ctx.t("nuke.strip_rule"), *warnings), fields=fields)
        first = buttons(
            button("secondary" if settings.nuke_enabled else "success", ctx.pid("an", "toggle"), ctx.t("automod.turn_off" if settings.nuke_enabled else "automod.turn_on")),
            button("primary", ctx.pid("an", "limits"), ctx.t("automod.edit_limits")),
        )
        picker = user_menu(ctx.pid("an", "trust"), ctx.t("nuke.pick_trusted"), current=trusted, min_values=0, max_values=TRUSTED_MAX)
        return self._with_note(note, Panel([embed]).with_rows(first, picker, buttons(self._back(ctx))), ctx)

    async def captcha_checks(self, ctx: Context, settings: SecuritySettings) -> list[str]:
        checks: list[str] = [line for line in [self._members_intent(ctx)] if line]
        if settings.captcha_channel_id is None:
            checks.append(WARN_MARK + " " + ctx.t("captcha.check_no_channel"))
        if settings.captcha_unverified_role_id is None:
            checks.append(WARN_MARK + " " + ctx.t("captcha.check_no_role"))
        lacking = await self._lacking(ctx, GRANT_ROLES | Permissions.KICK_MEMBERS)
        if lacking:
            checks.append(lacking)
        channel = settings.captcha_channel_id
        if channel is not None:
            in_channel = await self._lacking(ctx, CAPTCHA_CHANNEL_BITS, channel)
            if in_channel:
                checks.append(in_channel)
            overwrites = await self.guilds.overwrites(channel)
            everyone = next((entry for entry in overwrites if entry.target_id == ctx.guild_id), None)
            if everyone is None or not everyone.deny & VIEW:
                checks.append(WARN_MARK + " " + ctx.t("captcha.check_public"))
            role = settings.captcha_unverified_role_id
            if role is not None:
                granted = next((entry for entry in overwrites if entry.target_id == role), None)
                if granted is None or not granted.allow & VIEW or not granted.allow & SEND:
                    checks.append(WARN_MARK + " " + ctx.t("captcha.check_role_access", role=f"<@&{role}>"))
        if not checks:
            checks.append(ON + " " + ctx.t("captcha.check_ok"))
        return checks

    async def captcha_panel(self, ctx: Context, note: str | None = None) -> Panel:
        settings = self.security.settings(ctx.guild_id)
        none = ctx.t("config.none")
        alt = ctx.t("config.on" if settings.captcha_text_alt else "config.off")
        stats = ctx.t("captcha.stats", passed=settings.captcha_passed, failed=settings.captcha_failed, kicked=settings.captcha_kicked, pending=self.security.open_challenges(ctx.guild_id))
        fields = [
            Field(ctx.t("automod.field_state"), self._state(ctx, settings.captcha_enabled), True),
            Field(ctx.t("captcha.field_channel"), f"<#{settings.captcha_channel_id}>" if settings.captcha_channel_id else none, True),
            Field(ctx.t("captcha.field_attempts"), str(settings.captcha_attempts), True),
            Field(ctx.t("captcha.field_unverified"), f"<@&{settings.captcha_unverified_role_id}>" if settings.captcha_unverified_role_id else none, True),
            Field(ctx.t("captcha.field_verified"), f"<@&{settings.captcha_verified_role_id}>" if settings.captcha_verified_role_id else none, True),
            Field(ctx.t("captcha.field_alt"), lines(alt, ctx.t("captcha.alt_warning"))),
            Field(ctx.t("captcha.field_checks"), "\n".join(await self.captcha_checks(ctx, settings))),
            Field(ctx.t("captcha.field_stats"), stats),
        ]
        embed = card(self._title(ctx, "config.sections.captcha", CAPTCHA_EMOJI), color=category_color("security"), description=ctx.t("captcha.intro", minutes=CHALLENGE_SECONDS // 60), fields=fields)
        first = buttons(
            button("secondary" if settings.captcha_enabled else "success", ctx.pid("cp", "toggle"), ctx.t("automod.turn_off" if settings.captcha_enabled else "automod.turn_on")),
            button("primary", ctx.pid("cp", "tries"), ctx.t("captcha.edit_attempts")),
            button("secondary", ctx.pid("cp", "alt"), ctx.t("captcha.alt_turn_off" if settings.captcha_text_alt else "captcha.alt_turn_on")),
            button("secondary", ctx.pid("cp", "setup"), ctx.t("captcha.setup_button")) if settings.captcha_channel_id and settings.captcha_unverified_role_id else None,
        )
        channel = channel_menu(ctx.pid("cp", "chan"), ctx.t("captcha.pick_channel"), current=[settings.captcha_channel_id] if settings.captcha_channel_id else [], min_values=0)
        unverified = role_menu(ctx.pid("cp", "unv"), ctx.t("captcha.pick_unverified"), current=[settings.captcha_unverified_role_id] if settings.captcha_unverified_role_id else [], min_values=0)
        verified = role_menu(ctx.pid("cp", "ver"), ctx.t("captcha.pick_verified"), current=[settings.captcha_verified_role_id] if settings.captcha_verified_role_id else [], min_values=0)
        return self._with_note(note, Panel([embed]).with_rows(first, channel, unverified, verified, buttons(self._back(ctx))), ctx)

    def save(self, ctx: Context, config: RuleConfig) -> RuleConfig:
        return self.security.save_rule(ctx.guild_id, config)

    def set_limits(self, ctx: Context, config: RuleConfig, *, limit: int | None = None, window: int | None = None, percent: int | None = None, minutes: int | None = None) -> RuleConfig:
        bounds = LIMITS[config.rule]
        updated = config
        if limit is not None and config.rule not in LISTED_RULES:
            updated = replace(updated, limit=_in_range(limit, (bounds.low, bounds.high), ctx.t("automod.limit_name")))
        if window is not None and config.rule in WINDOW_RULES:
            updated = replace(updated, window=_in_range(window, (bounds.window_low, bounds.window_high), ctx.t("automod.window_name")))
        if percent is not None and config.rule == "caps":
            updated = replace(updated, percent=_in_range(percent, (PERCENT_LOW, PERCENT_HIGH), ctx.t("automod.percent_name")))
        if minutes is not None:
            updated = replace(updated, timeout_secs=_in_range(minutes, TIMEOUT_MINUTES_RANGE, ctx.t("automod.timeout_name")) * 60)
        return updated

    async def clean_entry(self, ctx: Context, rule: str, raw: str) -> str:
        value = raw.strip()
        if not value or len(value) > ENTRY_MAX:
            raise InvalidArgument("automod.bad_entry", value=truncate(value, 60), maximum=ENTRY_MAX)
        if rule == "words":
            if WordPattern.parse(value) is None:
                raise InvalidArgument("automod.bad_word", value=truncate(value, 60))
            return value.lower()
        if rule == "links":
            return clean_domain(value)
        if value.isdigit():
            return value
        refs = invite_refs(value)
        code = refs.local[0].code if refs.local else value
        target = await self.guilds.invite_guild(code)
        if target is None:
            raise InvalidArgument("automod.bad_invite", value=truncate(value, 60))
        return target

    async def change_entries(self, ctx: Context, rule: str, action: str, raw: str) -> str:
        config = self.security.rule(ctx.guild_id, rule)
        if action == "vider":
            self.save(ctx, replace(config, entries=()))
            return ctx.t("automod.list_cleared")
        values = [await self.clean_entry(ctx, rule, part) for part in raw.replace("\n", ",").split(",") if part.strip()]
        if not values:
            raise InvalidArgument("automod.bad_entry", value="", maximum=ENTRY_MAX)
        if action == "retirer":
            kept = tuple(entry for entry in config.entries if entry not in values)
            self.save(ctx, replace(config, entries=kept))
            return ctx.t("automod.list_removed", count=len(config.entries) - len(kept))
        merged = tuple(dict.fromkeys([*config.entries, *values]))
        if len(merged) > LIST_MAX:
            raise InvalidArgument("automod.list_full", maximum=LIST_MAX)
        self.save(ctx, replace(config, entries=merged))
        return ctx.t("automod.list_added", count=len(merged) - len(config.entries))

    async def preview(self, ctx: Context, text: str) -> Panel:
        configs = self.security.automod(ctx.guild_id)
        found: list[str] = []
        for rule in CHECK_ORDER:
            config = configs[rule]
            if rule in WINDOW_RULES:
                found.append(f"➖ {ctx.t(f'automod.rules.{rule}')} : {ctx.t('automod.test_flood')}")
                continue
            hit = await self.invite_hit(ctx.guild_id, config, text) if rule == "invites" else check_content(config, text, self.instance_host)
            state = ctx.t("automod.test_active" if config.enabled else "automod.test_inactive")
            if hit is None:
                found.append(f"{ON} {ctx.t(f'automod.rules.{rule}')} : {ctx.t('automod.test_pass')}")
            else:
                found.append(f"{WARN_MARK} {ctx.t(f'automod.rules.{rule}')} : {ctx.t('automod.test_hit', detail=truncate(hit.detail, 80))} ({state})")
        embed = card(f"{RULE_EMOJI} {ctx.t('automod.test_title')}", color=category_color("security"), description=ctx.t("automod.test_intro"), fields=[Field(ctx.t("automod.test_text"), truncate(text, 1000)), Field(ctx.t("automod.test_result"), "\n".join(found))])
        return Panel([embed]).with_rows(buttons(button("secondary", ctx.pid("am", "test"), ctx.t("automod.test_again")), back_button(ctx.t, ctx.pid("am", "home"), ctx.t("automod.back_rules"))))

    async def _require(self, ctx: Context) -> None:
        await ctx.require(MANAGE_GUILD)

    def _picked(self, ctx: Context) -> list[str]:
        return [] if ctx.interaction is None else list(ctx.interaction.values)

    def _field(self, ctx: Context, name: str) -> str:
        return "" if ctx.interaction is None else (ctx.interaction.field(name) or "")

    def _rule(self, parts: list[str]) -> str:
        if not parts or parts[0] not in AUTOMOD_RULES:
            raise InvalidArgument("errors.stale_button")
        return parts[0]

    async def route_home(self, ctx: Context, parts: list[str]) -> None:
        await self._require(ctx)
        await ctx.replace(await self.automod_home(ctx))

    async def route_rule(self, ctx: Context, parts: list[str]) -> None:
        await self._require(ctx)
        picked = self._picked(ctx)
        await ctx.replace(await self.rule_panel(ctx, self._rule(picked or parts)))

    async def route_toggle(self, ctx: Context, parts: list[str]) -> None:
        await self._require(ctx)
        rule = self._rule(parts)
        config = self.security.rule(ctx.guild_id, rule)
        self.save(ctx, replace(config, enabled=not config.enabled))
        await ctx.replace(await self.rule_panel(ctx, rule, ctx.t("automod.rule_on" if not config.enabled else "automod.rule_off", rule=ctx.t(f"automod.rules.{rule}"))))

    async def route_action(self, ctx: Context, parts: list[str]) -> None:
        await self._require(ctx)
        rule = self._rule(parts)
        picked = self._picked(ctx)
        action = picked[0] if picked else "delete"
        if action not in ACTIONS:
            raise InvalidArgument("errors.bad_choice", value=action, choices=", ".join(ACTIONS))
        config = self.security.rule(ctx.guild_id, rule)
        self.save(ctx, replace(config, action=action))
        await ctx.replace(await self.rule_panel(ctx, rule, ctx.t("automod.action_set", action=ctx.t(f"automod.actions.{action}"))))

    async def route_limits_form(self, ctx: Context, parts: list[str]) -> None:
        await self._require(ctx)
        rule = self._rule(parts)
        config = self.security.rule(ctx.guild_id, rule)
        inputs: list[TextInputBuilder] = []
        if rule not in LISTED_RULES:
            inputs.append(text_field("limite", ctx.t(f"automod.limit_labels.{rule}"), max_length=3, value=str(config.limit)))
        if rule in WINDOW_RULES:
            inputs.append(text_field("fenetre", ctx.t("automod.window_label"), max_length=4, value=str(config.window)))
        if rule == "caps":
            inputs.append(text_field("pourcentage", ctx.t("automod.percent_label"), max_length=3, value=str(config.percent)))
        inputs.append(text_field("minutes", ctx.t("automod.timeout_label"), max_length=5, value=str(config.timeout_secs // 60)))
        await ctx.modal(modal(ctx.pid("am", "limitsave", rule), ctx.t("automod.limits_title"), *inputs))

    async def route_limits_save(self, ctx: Context, parts: list[str]) -> None:
        await self._require(ctx)
        rule = self._rule(parts)
        config = self.security.rule(ctx.guild_id, rule)

        def read(name: str, bounds: tuple[int, int], label: str) -> int | None:
            raw = self._field(ctx, name)
            return None if not raw.strip() else _number(raw, bounds, label)

        bounds = LIMITS[rule]
        updated = self.set_limits(
            ctx,
            config,
            limit=read("limite", (bounds.low, bounds.high), ctx.t("automod.limit_name")),
            window=read("fenetre", (bounds.window_low, bounds.window_high), ctx.t("automod.window_name")),
            percent=read("pourcentage", (PERCENT_LOW, PERCENT_HIGH), ctx.t("automod.percent_name")),
            minutes=read("minutes", TIMEOUT_MINUTES_RANGE, ctx.t("automod.timeout_name")),
        )
        self.save(ctx, updated)
        await ctx.replace(await self.rule_panel(ctx, rule, ctx.t("automod.limits_saved")))

    async def route_channels(self, ctx: Context, parts: list[str]) -> None:
        await self._require(ctx)
        rule = self._rule(parts)
        picked = self._picked(ctx)
        if len(picked) > EXEMPT_CHANNELS_MAX:
            raise InvalidArgument("automod.exempt_full", maximum=EXEMPT_CHANNELS_MAX)
        known = {channel.channel_id for channel in await self.guilds.channels(ctx.guild_id)}
        config = self.security.rule(ctx.guild_id, rule)
        self.save(ctx, replace(config, channels=frozenset(channel for channel in picked if channel in known)))
        await ctx.replace(await self.rule_panel(ctx, rule, ctx.t("automod.exemptions_saved")))

    async def route_roles(self, ctx: Context, parts: list[str]) -> None:
        await self._require(ctx)
        rule = self._rule(parts)
        picked = self._picked(ctx)
        if len(picked) > EXEMPT_ROLES_MAX:
            raise InvalidArgument("automod.exempt_full", maximum=EXEMPT_ROLES_MAX)
        known = {role["id"] for role in await self.guilds.roles(ctx.guild_id)}
        config = self.security.rule(ctx.guild_id, rule)
        self.save(ctx, replace(config, roles=frozenset(role for role in picked if role in known and role != ctx.guild_id)))
        await ctx.replace(await self.rule_panel(ctx, rule, ctx.t("automod.exemptions_saved")))

    async def route_moderators(self, ctx: Context, parts: list[str]) -> None:
        await self._require(ctx)
        rule = self._rule(parts)
        config = self.security.rule(ctx.guild_id, rule)
        self.save(ctx, replace(config, exempt_moderators=not config.exempt_moderators))
        await ctx.replace(await self.rule_panel(ctx, rule, ctx.t("automod.moderators_on" if not config.exempt_moderators else "automod.moderators_off")))

    async def route_log(self, ctx: Context, parts: list[str]) -> None:
        await self._require(ctx)
        rule = self._rule(parts)
        config = self.security.rule(ctx.guild_id, rule)
        self.save(ctx, replace(config, log=not config.log))
        await ctx.replace(await self.rule_panel(ctx, rule, ctx.t("automod.log_on" if not config.log else "automod.log_off")))

    async def route_list_form(self, ctx: Context, parts: list[str]) -> None:
        await self._require(ctx)
        rule = self._rule(parts)
        if rule not in LISTED_RULES:
            raise InvalidArgument("errors.stale_button")
        config = self.security.rule(ctx.guild_id, rule)
        whole = "\n".join(config.entries)
        placeholder = ctx.t(f"automod.list_placeholders.{rule}")
        if len(whole) <= LIST_FORM_MAX:
            field = text_field("liste", ctx.t(f"automod.list_labels.{rule}"), placeholder=placeholder, max_length=LIST_FORM_MAX, paragraph=True, required=False, value=whole)
            await ctx.modal(modal(ctx.pid("am", "listsave", rule), ctx.t("automod.list_title"), field))
            return
        added = text_field("ajouter", ctx.t("automod.list_add", count=len(config.entries)), placeholder=placeholder, max_length=LIST_FORM_MAX, paragraph=True, required=False)
        removed = text_field("retirer", ctx.t("automod.list_remove"), placeholder=placeholder, max_length=LIST_FORM_MAX, paragraph=True, required=False)
        await ctx.modal(modal(ctx.pid("am", "listsave", rule, "delta"), ctx.t("automod.list_title"), added, removed))

    async def entries_of(self, ctx: Context, rule: str, raw: str) -> list[str]:
        return [await self.clean_entry(ctx, rule, part) for part in raw.replace(",", "\n").split("\n") if part.strip()]

    async def route_list_save(self, ctx: Context, parts: list[str]) -> None:
        await self._require(ctx)
        rule = self._rule(parts)
        config = self.security.rule(ctx.guild_id, rule)
        if parts[1:2] == ["delta"]:
            dropped = set(await self.entries_of(ctx, rule, self._field(ctx, "retirer")))
            values = [entry for entry in config.entries if entry not in dropped] + await self.entries_of(ctx, rule, self._field(ctx, "ajouter"))
        else:
            values = await self.entries_of(ctx, rule, self._field(ctx, "liste"))
        unique = tuple(dict.fromkeys(values))
        if len(unique) > LIST_MAX:
            raise InvalidArgument("automod.list_full", maximum=LIST_MAX)
        self.save(ctx, replace(config, entries=unique))
        await ctx.replace(await self.rule_panel(ctx, rule, ctx.t("automod.list_saved", count=len(unique))))

    async def route_test_form(self, ctx: Context, parts: list[str]) -> None:
        await self._require(ctx)
        field = text_field("texte", ctx.t("automod.test_text"), placeholder=ctx.t("automod.test_placeholder"), max_length=2000, paragraph=True)
        await ctx.modal(modal(ctx.pid("am", "testrun"), ctx.t("automod.test_title"), field))

    async def route_test_run(self, ctx: Context, parts: list[str]) -> None:
        await self._require(ctx)
        await ctx.replace(await self.preview(ctx, self._field(ctx, "texte")))

    async def set_raid(self, ctx: Context, **values: object) -> SecuritySettings:
        return self.security.update(ctx.guild_id, **values)

    async def raid_toggle(self, ctx: Context, parts: list[str]) -> None:
        await self._require(ctx)
        settings = self.security.settings(ctx.guild_id)
        await self.set_raid(ctx, raid_enabled=not settings.raid_enabled)
        await ctx.replace(await self.raid_panel(ctx, ctx.t("raid.enabled" if not settings.raid_enabled else "raid.disabled")))

    async def raid_limits_form(self, ctx: Context, parts: list[str]) -> None:
        await self._require(ctx)
        settings = self.security.settings(ctx.guild_id)
        await ctx.modal(
            modal(
                ctx.pid("ar", "limitsave"),
                ctx.t("raid.limits_title"),
                text_field("arrivees", ctx.t("raid.joins_label"), max_length=3, value=str(settings.raid_joins)),
                text_field("secondes", ctx.t("raid.window_label"), max_length=3, value=str(settings.raid_window_secs)),
                text_field("minutes", ctx.t("raid.minutes_label"), max_length=4, value=str(settings.raid_unlock_minutes)),
                text_field("age", ctx.t("raid.age_label"), max_length=3, value=str(settings.account_age_days)),
            )
        )

    async def raid_limits_save(self, ctx: Context, parts: list[str]) -> None:
        await self._require(ctx)
        values = {
            "raid_joins": _number(self._field(ctx, "arrivees"), RAID_JOINS_RANGE, ctx.t("raid.joins_label")),
            "raid_window_secs": _number(self._field(ctx, "secondes"), RAID_WINDOW_RANGE, ctx.t("raid.window_label")),
            "raid_unlock_minutes": _number(self._field(ctx, "minutes"), RAID_MINUTES_RANGE, ctx.t("raid.minutes_label")),
            "account_age_days": _number(self._field(ctx, "age"), AGE_RANGE, ctx.t("raid.age_label")),
        }
        await self.set_raid(ctx, **values)
        await ctx.replace(await self.raid_panel(ctx, ctx.t("automod.limits_saved")))

    async def raid_young(self, ctx: Context, parts: list[str]) -> None:
        await self._require(ctx)
        picked = self._picked(ctx)
        action = picked[0] if picked else "kick"
        if action not in ("kick", "quarantine"):
            raise InvalidArgument("errors.bad_choice", value=action, choices="kick, quarantine")
        if action == "quarantine" and self.security.settings(ctx.guild_id).quarantine_role_id is None:
            raise InvalidArgument("raid.quarantine_needs_role")
        await self.set_raid(ctx, young_action=action)
        await ctx.replace(await self.raid_panel(ctx, ctx.t("raid.young_set", action=ctx.t(f"raid.young.{action}"))))

    async def raid_quarantine(self, ctx: Context, parts: list[str]) -> None:
        await self._require(ctx)
        picked = self._picked(ctx)
        if not picked:
            await self.set_raid(ctx, quarantine_role_id=None, young_action="kick")
            await ctx.replace(await self.raid_panel(ctx, ctx.t("raid.quarantine_cleared")))
            return
        role = await assignable_role(self.access, ctx.guild_id, picked[0])
        await self.set_raid(ctx, quarantine_role_id=role["id"])
        await ctx.replace(await self.raid_panel(ctx, ctx.t("raid.quarantine_set", role=f"<@&{role['id']}>")))

    async def raid_lift(self, ctx: Context, parts: list[str]) -> None:
        await self._require(ctx)
        if self.security.lockdown(ctx.guild_id) is None:
            raise InvalidArgument("raid.not_active")
        released = await self.lift_raid(ctx.guild_id)
        await ctx.replace(await self.raid_panel(ctx, ctx.t("raid.lifted", channels=released)))

    async def enable_nuke(self, ctx: Context, enabled: bool) -> None:
        if enabled:
            cursor = await self.guilds.latest_audit_id(ctx.guild_id)
            self.security.update(ctx.guild_id, nuke_enabled=True, nuke_cursor=cursor)
        else:
            self.security.update(ctx.guild_id, nuke_enabled=False)

    async def nuke_toggle(self, ctx: Context, parts: list[str]) -> None:
        await self._require(ctx)
        settings = self.security.settings(ctx.guild_id)
        await self.enable_nuke(ctx, not settings.nuke_enabled)
        await ctx.replace(await self.nuke_panel(ctx, ctx.t("nuke.enabled" if not settings.nuke_enabled else "nuke.disabled")))

    async def nuke_limits_form(self, ctx: Context, parts: list[str]) -> None:
        await self._require(ctx)
        settings = self.security.settings(ctx.guild_id)
        await ctx.modal(
            modal(
                ctx.pid("an", "limitsave"),
                ctx.t("nuke.limits_title"),
                text_field("seuil", ctx.t("nuke.threshold_label"), max_length=2, value=str(settings.nuke_threshold)),
                text_field("secondes", ctx.t("nuke.window_label"), max_length=3, value=str(settings.nuke_window_secs)),
            )
        )

    async def nuke_limits_save(self, ctx: Context, parts: list[str]) -> None:
        await self._require(ctx)
        self.security.update(
            ctx.guild_id,
            nuke_threshold=_number(self._field(ctx, "seuil"), NUKE_THRESHOLD_RANGE, ctx.t("nuke.threshold_label")),
            nuke_window_secs=_number(self._field(ctx, "secondes"), NUKE_WINDOW_RANGE, ctx.t("nuke.window_label")),
        )
        await ctx.replace(await self.nuke_panel(ctx, ctx.t("automod.limits_saved")))

    async def nuke_trust(self, ctx: Context, parts: list[str]) -> None:
        await self._require(ctx)
        picked = self._picked(ctx)[:TRUSTED_MAX]
        saved = self.security.set_trusted(ctx.guild_id, picked)
        await ctx.replace(await self.nuke_panel(ctx, ctx.t("nuke.trusted_saved", count=len(saved))))

    async def enable_captcha(self, ctx: Context, enabled: bool) -> None:
        settings = self.security.settings(ctx.guild_id)
        if enabled and settings.captcha_channel_id is None:
            raise InvalidArgument("captcha.needs_channel")
        if enabled and settings.captcha_unverified_role_id is None:
            raise InvalidArgument("captcha.needs_role")
        self.security.update(ctx.guild_id, captcha_enabled=enabled)

    async def captcha_toggle(self, ctx: Context, parts: list[str]) -> None:
        await self._require(ctx)
        settings = self.security.settings(ctx.guild_id)
        await self.enable_captcha(ctx, not settings.captcha_enabled)
        await ctx.replace(await self.captcha_panel(ctx, ctx.t("captcha.enabled" if not settings.captcha_enabled else "captcha.disabled")))

    async def captcha_tries_form(self, ctx: Context, parts: list[str]) -> None:
        await self._require(ctx)
        settings = self.security.settings(ctx.guild_id)
        await ctx.modal(modal(ctx.pid("cp", "triessave"), ctx.t("captcha.attempts_title"), text_field("essais", ctx.t("captcha.attempts_label"), max_length=2, value=str(settings.captcha_attempts))))

    async def captcha_tries_save(self, ctx: Context, parts: list[str]) -> None:
        await self._require(ctx)
        attempts = _number(self._field(ctx, "essais"), ATTEMPTS_RANGE, ctx.t("captcha.attempts_label"))
        self.security.update(ctx.guild_id, captcha_attempts=attempts)
        await ctx.replace(await self.captcha_panel(ctx, ctx.t("captcha.attempts_set", count=attempts)))

    async def captcha_alt(self, ctx: Context, parts: list[str]) -> None:
        await self._require(ctx)
        settings = self.security.settings(ctx.guild_id)
        self.security.update(ctx.guild_id, captcha_text_alt=not settings.captcha_text_alt)
        await ctx.replace(await self.captcha_panel(ctx, ctx.t("captcha.alt_on" if not settings.captcha_text_alt else "captcha.alt_off")))

    async def set_captcha_channel(self, ctx: Context, channel_id: str | None) -> str:
        if channel_id is None:
            self.security.update(ctx.guild_id, captcha_channel_id=None, captcha_enabled=False)
            return ctx.t("captcha.channel_cleared")
        channel = next((entry for entry in await self.guilds.channels(ctx.guild_id) if entry.channel_id == channel_id), None)
        if channel is None:
            raise InvalidArgument("config.channel_foreign")
        if channel.kind != "text":
            raise InvalidArgument("config.channel_not_text")
        self.security.update(ctx.guild_id, captcha_channel_id=channel_id)
        return ctx.t("captcha.channel_set", channel=f"<#{channel_id}>")

    async def set_captcha_role(self, ctx: Context, column: str, role_id: str | None) -> str:
        if role_id is None:
            values: dict[str, object] = {column: None}
            if column == "captcha_unverified_role_id":
                values["captcha_enabled"] = False
            self.security.update(ctx.guild_id, **values)
            return ctx.t("captcha.role_cleared")
        role = await assignable_role(self.access, ctx.guild_id, role_id)
        other = "captcha_verified_role_id" if column == "captcha_unverified_role_id" else "captcha_unverified_role_id"
        if getattr(self.security.settings(ctx.guild_id), other) == role["id"]:
            raise InvalidArgument("captcha.same_roles")
        self.security.update(ctx.guild_id, **{column: role["id"]})
        return ctx.t("captcha.role_set", role=f"<@&{role['id']}>")

    async def captcha_channel(self, ctx: Context, parts: list[str]) -> None:
        await self._require(ctx)
        picked = self._picked(ctx)
        note = await self.set_captcha_channel(ctx, picked[0] if picked else None)
        await ctx.replace(await self.captcha_panel(ctx, note))

    async def captcha_unverified(self, ctx: Context, parts: list[str]) -> None:
        await self._require(ctx)
        picked = self._picked(ctx)
        note = await self.set_captcha_role(ctx, "captcha_unverified_role_id", picked[0] if picked else None)
        await ctx.replace(await self.captcha_panel(ctx, note))

    async def captcha_verified(self, ctx: Context, parts: list[str]) -> None:
        await self._require(ctx)
        picked = self._picked(ctx)
        note = await self.set_captcha_role(ctx, "captcha_verified_role_id", picked[0] if picked else None)
        await ctx.replace(await self.captcha_panel(ctx, note))

    async def captcha_setup(self, ctx: Context, parts: list[str]) -> None:
        await self._require(ctx)
        settings = self.security.settings(ctx.guild_id)
        channel = settings.captcha_channel_id
        role = settings.captcha_unverified_role_id
        if channel is None or role is None:
            raise InvalidArgument("captcha.needs_channel")
        await ctx.require_bot(Permissions.MANAGE_ROLES)
        reason = ctx.t("captcha.setup_reason")
        overwrites = await self.guilds.overwrites(channel)
        everyone = next((entry for entry in overwrites if entry.target_id == ctx.guild_id), None)
        await self.guilds.set_overwrite(channel, self.guilds.bot_id, "member", CAPTCHA_CHANNEL_BITS, 0, reason)
        await self.guilds.set_overwrite(channel, role, "role", VIEW | SEND, 0, reason)
        await self.guilds.set_overwrite(channel, ctx.guild_id, "role", (0 if everyone is None else everyone.allow) & ~VIEW, (0 if everyone is None else everyone.deny) | VIEW, reason)
        await ctx.replace(await self.captcha_panel(ctx, ctx.t("captcha.setup_done", channel=f"<#{channel}>")))

    async def slash_automod(self, ctx: Context, args: Args) -> None:
        await ctx.show(await self.automod_home(ctx))

    def _slug_rule(self, raw: str | None) -> str:
        rule = RULE_SLUGS.get(raw or "")
        if rule is None:
            raise InvalidArgument("errors.bad_choice", value=raw or "", choices=", ".join(RULE_SLUGS))
        return rule

    async def slash_rule(self, ctx: Context, args: Args) -> None:
        rule = self._slug_rule(args.text("regle"))
        config = self.security.rule(ctx.guild_id, rule)
        enabled = args.boolean("actif")
        action_slug = args.text("action")
        duration = args.duration("duree")
        if duration is not None and duration % 60:
            raise InvalidArgument("automod.timeout_minutes")
        updated = self.set_limits(ctx, config, limit=args.integer("limite"), window=args.integer("fenetre"), percent=args.integer("pourcentage"), minutes=None if duration is None else duration // 60)
        if enabled is not None:
            updated = replace(updated, enabled=enabled)
        if action_slug is not None:
            action = ACTION_SLUGS.get(action_slug)
            if action is None:
                raise InvalidArgument("errors.bad_choice", value=action_slug, choices=", ".join(ACTION_SLUGS))
            updated = replace(updated, action=action)
        journal = args.boolean("journal")
        if journal is not None:
            updated = replace(updated, log=journal)
        moderators = args.boolean("moderateurs")
        if moderators is not None:
            updated = replace(updated, exempt_moderators=moderators)
        self.save(ctx, updated)
        await ctx.show(await self.rule_panel(ctx, rule, ctx.t("automod.rule_saved", rule=ctx.t(f"automod.rules.{rule}"))))

    async def slash_list(self, ctx: Context, args: Args) -> None:
        rule = self._slug_rule(args.text("regle"))
        if rule not in LISTED_RULES:
            raise InvalidArgument("automod.not_a_list")
        action = args.text("action") or "ajouter"
        if action not in LIST_ACTIONS:
            raise InvalidArgument("errors.bad_choice", value=action, choices=", ".join(LIST_ACTIONS))
        note = await self.change_entries(ctx, rule, action, args.text("valeur") or "")
        await ctx.show(await self.rule_panel(ctx, rule, note))

    async def slash_exemption(self, ctx: Context, args: Args) -> None:
        rule = self._slug_rule(args.text("regle"))
        action = args.text("action") or "ajouter"
        channel = args.channel("salon")
        role = args.role("role")
        if channel is None and role is None:
            raise InvalidArgument("automod.exemption_target")
        config = self.security.rule(ctx.guild_id, rule)
        channels = set(config.channels)
        roles = set(config.roles)
        if action == "retirer":
            channels.discard(channel or "")
            roles.discard(role or "")
        else:
            if channel is not None:
                if channel not in {entry.channel_id for entry in await self.guilds.channels(ctx.guild_id)}:
                    raise InvalidArgument("config.channel_foreign")
                channels.add(channel)
            if role is not None:
                if role == ctx.guild_id or role not in {entry["id"] for entry in await self.guilds.roles(ctx.guild_id)}:
                    raise InvalidArgument("config.role_invalid")
                roles.add(role)
        if len(channels) > EXEMPT_CHANNELS_MAX or len(roles) > EXEMPT_ROLES_MAX:
            raise InvalidArgument("automod.exempt_full", maximum=EXEMPT_CHANNELS_MAX if len(channels) > EXEMPT_CHANNELS_MAX else EXEMPT_ROLES_MAX)
        self.save(ctx, replace(config, channels=frozenset(channels), roles=frozenset(roles)))
        await ctx.show(await self.rule_panel(ctx, rule, ctx.t("automod.exemptions_saved")))

    async def slash_test(self, ctx: Context, args: Args) -> None:
        await ctx.show(await self.preview(ctx, args.text("texte") or ""))

    async def slash_raid(self, ctx: Context, args: Args) -> None:
        values: dict[str, object] = {}
        enabled = args.boolean("actif")
        if enabled is not None:
            values["raid_enabled"] = enabled
        for option, column, bounds in (("arrivees", "raid_joins", RAID_JOINS_RANGE), ("secondes", "raid_window_secs", RAID_WINDOW_RANGE), ("minutes", "raid_unlock_minutes", RAID_MINUTES_RANGE), ("age_compte", "account_age_days", AGE_RANGE)):
            value = args.integer(option)
            if value is not None:
                values[column] = _in_range(value, bounds, option)
        role = args.role("role_quarantaine")
        if role is not None:
            values["quarantine_role_id"] = (await assignable_role(self.access, ctx.guild_id, role))["id"]
        young = args.text("action_jeune")
        if young is not None:
            action = YOUNG_ACTIONS.get(young)
            if action is None:
                raise InvalidArgument("errors.bad_choice", value=young, choices=", ".join(YOUNG_ACTIONS))
            if action == "quarantine" and values.get("quarantine_role_id", self.security.settings(ctx.guild_id).quarantine_role_id) is None:
                raise InvalidArgument("raid.quarantine_needs_role")
            values["young_action"] = action
        if values:
            self.security.update(ctx.guild_id, **values)
        await ctx.show(await self.raid_panel(ctx, ctx.t("config.saved_short") if values else None))

    async def slash_lift(self, ctx: Context, args: Args) -> None:
        if self.security.lockdown(ctx.guild_id) is None:
            raise InvalidArgument("raid.not_active")
        released = await self.lift_raid(ctx.guild_id)
        await ctx.show(await self.raid_panel(ctx, ctx.t("raid.lifted", channels=released)))

    async def slash_nuke(self, ctx: Context, args: Args) -> None:
        changed = False
        enabled = args.boolean("actif")
        if enabled is not None:
            await self.enable_nuke(ctx, enabled)
            changed = True
        values: dict[str, object] = {}
        threshold = args.integer("seuil")
        if threshold is not None:
            values["nuke_threshold"] = _in_range(threshold, NUKE_THRESHOLD_RANGE, "seuil")
        window = args.integer("secondes")
        if window is not None:
            values["nuke_window_secs"] = _in_range(window, NUKE_WINDOW_RANGE, "secondes")
        if values:
            self.security.update(ctx.guild_id, **values)
            changed = True
        trusted = list(self.security.trusted(ctx.guild_id))
        add = args.member("confiance")
        remove = args.member("retirer_confiance")
        if add is not None and add not in trusted:
            if len(trusted) >= TRUSTED_MAX:
                raise InvalidArgument("nuke.trusted_full", maximum=TRUSTED_MAX)
            trusted.append(add)
            changed = True
        if remove is not None and remove in trusted:
            trusted.remove(remove)
            changed = True
        self.security.set_trusted(ctx.guild_id, trusted)
        await ctx.show(await self.nuke_panel(ctx, ctx.t("config.saved_short") if changed else None))

    async def slash_captcha(self, ctx: Context, args: Args) -> None:
        notes: list[str] = []
        channel = args.channel("salon")
        if channel is not None:
            notes.append(await self.set_captcha_channel(ctx, channel))
        unverified = args.role("role_non_verifie")
        if unverified is not None:
            notes.append(await self.set_captcha_role(ctx, "captcha_unverified_role_id", unverified))
        verified = args.role("role_verifie")
        if verified is not None:
            notes.append(await self.set_captcha_role(ctx, "captcha_verified_role_id", verified))
        alternative = args.boolean("alternative")
        if alternative is not None:
            self.security.update(ctx.guild_id, captcha_text_alt=alternative)
            notes.append(ctx.t("captcha.alt_on" if alternative else "captcha.alt_off"))
        attempts = args.integer("essais")
        if attempts is not None:
            self.security.update(ctx.guild_id, captcha_attempts=_in_range(attempts, ATTEMPTS_RANGE, "essais"))
            notes.append(ctx.t("captcha.attempts_set", count=attempts))
        enabled = args.boolean("actif")
        if enabled is not None:
            await self.enable_captcha(ctx, enabled)
            notes.append(ctx.t("captcha.enabled" if enabled else "captcha.disabled"))
        await ctx.show(await self.captcha_panel(ctx, lines(*notes) if notes else None))

    def automod_summary(self, ctx: Context) -> str:
        return ctx.t("automod.summary", count=self.security.enabled_rules(ctx.guild_id), total=len(AUTOMOD_RULES))

    def raid_summary(self, ctx: Context) -> str:
        settings = self.security.settings(ctx.guild_id)
        if not settings.raid_enabled:
            return ctx.t("config.disabled")
        return ctx.t("raid.threshold", joins=settings.raid_joins, seconds=settings.raid_window_secs)

    def nuke_summary(self, ctx: Context) -> str:
        return ctx.t("config.enabled" if self.security.settings(ctx.guild_id).nuke_enabled else "config.disabled")

    def captcha_summary(self, ctx: Context) -> str:
        settings = self.security.settings(ctx.guild_id)
        if settings.captcha_channel_id is None:
            return ctx.t("captcha.summary_no_channel")
        return ctx.t("config.enabled" if settings.captcha_enabled else "config.disabled")


def setup(host: Host) -> None:
    cog = SecurityCog(host)
    host.text_guard = cog.blocked_rule
    registry = host.registry
    guard = (MANAGE_GUILD,)
    rule = Param("regle", "word", required=True, choices=tuple(RULE_SLUGS))
    registry.add(Command(("config", "automod", "voir"), cog.slash_automod, permissions=guard))
    registry.add(
        Command(
            ("config", "automod", "regle"),
            cog.slash_rule,
            (
                rule,
                Param("actif", "boolean"),
                Param("action", "word", choices=tuple(ACTION_SLUGS)),
                Param("duree", "duration"),
                Param("limite", "integer", min_value=1, max_value=100),
                Param("fenetre", "integer", min_value=1, max_value=3_600),
                Param("pourcentage", "integer", min_value=PERCENT_LOW, max_value=PERCENT_HIGH),
                Param("journal", "boolean"),
                Param("moderateurs", "boolean"),
            ),
            permissions=guard,
        )
    )
    registry.add(
        Command(
            ("config", "automod", "liste"),
            cog.slash_list,
            (Param("regle", "word", required=True, choices=("invitations", "liens", "mots")), Param("action", "word", required=True, choices=LIST_ACTIONS), Param("valeur", "text", max_length=1_000)),
            permissions=guard,
        )
    )
    registry.add(
        Command(
            ("config", "automod", "exemption"),
            cog.slash_exemption,
            (rule, Param("action", "word", required=True, choices=EXEMPT_ACTIONS), Param("salon", "channel"), Param("role", "role")),
            permissions=guard,
        )
    )
    registry.add(Command(("config", "automod", "tester"), cog.slash_test, (Param("texte", "text", required=True, max_length=SLASH_TEXT_MAX),), permissions=guard))
    registry.add(
        Command(
            ("config", "antiraid", "regler"),
            cog.slash_raid,
            (
                Param("actif", "boolean"),
                Param("arrivees", "integer", min_value=RAID_JOINS_RANGE[0], max_value=RAID_JOINS_RANGE[1]),
                Param("secondes", "integer", min_value=RAID_WINDOW_RANGE[0], max_value=RAID_WINDOW_RANGE[1]),
                Param("minutes", "integer", min_value=RAID_MINUTES_RANGE[0], max_value=RAID_MINUTES_RANGE[1]),
                Param("age_compte", "integer", min_value=AGE_RANGE[0], max_value=AGE_RANGE[1]),
                Param("action_jeune", "word", choices=tuple(YOUNG_ACTIONS)),
                Param("role_quarantaine", "role"),
            ),
            permissions=guard,
        )
    )
    registry.add(Command(("config", "antiraid", "lever"), cog.slash_lift, permissions=guard, bot_permissions=Permissions.MANAGE_ROLES))
    registry.add(
        Command(
            ("config", "antinuke"),
            cog.slash_nuke,
            (
                Param("actif", "boolean"),
                Param("seuil", "integer", min_value=NUKE_THRESHOLD_RANGE[0], max_value=NUKE_THRESHOLD_RANGE[1]),
                Param("secondes", "integer", min_value=NUKE_WINDOW_RANGE[0], max_value=NUKE_WINDOW_RANGE[1]),
                Param("confiance", "member"),
                Param("retirer_confiance", "member"),
            ),
            permissions=guard,
        )
    )
    registry.add(
        Command(
            ("config", "captcha"),
            cog.slash_captcha,
            (
                Param("actif", "boolean"),
                Param("salon", "channel"),
                Param("role_non_verifie", "role"),
                Param("role_verifie", "role"),
                Param("alternative", "boolean"),
                Param("essais", "integer", min_value=ATTEMPTS_RANGE[0], max_value=ATTEMPTS_RANGE[1]),
            ),
            permissions=guard,
        )
    )
    routes: tuple[tuple[str, RouteHandler, AnswerMode], ...] = (
        ("am:home", cog.route_home, "update"),
        ("am:rule", cog.route_rule, "update"),
        ("am:toggle", cog.route_toggle, "update"),
        ("am:action", cog.route_action, "update"),
        ("am:limits", cog.route_limits_form, "modal"),
        ("am:limitsave", cog.route_limits_save, "update"),
        ("am:chan", cog.route_channels, "update"),
        ("am:roles", cog.route_roles, "update"),
        ("am:mods", cog.route_moderators, "update"),
        ("am:log", cog.route_log, "update"),
        ("am:list", cog.route_list_form, "modal"),
        ("am:listsave", cog.route_list_save, "update"),
        ("am:test", cog.route_test_form, "modal"),
        ("am:testrun", cog.route_test_run, "update"),
        ("ar:toggle", cog.raid_toggle, "update"),
        ("ar:limits", cog.raid_limits_form, "modal"),
        ("ar:limitsave", cog.raid_limits_save, "update"),
        ("ar:young", cog.raid_young, "update"),
        ("ar:qrole", cog.raid_quarantine, "update"),
        ("ar:lift", cog.raid_lift, "update"),
        ("an:toggle", cog.nuke_toggle, "update"),
        ("an:limits", cog.nuke_limits_form, "modal"),
        ("an:limitsave", cog.nuke_limits_save, "update"),
        ("an:trust", cog.nuke_trust, "update"),
        ("cp:toggle", cog.captcha_toggle, "update"),
        ("cp:tries", cog.captcha_tries_form, "modal"),
        ("cp:triessave", cog.captcha_tries_save, "update"),
        ("cp:alt", cog.captcha_alt, "update"),
        ("cp:chan", cog.captcha_channel, "update"),
        ("cp:unv", cog.captcha_unverified, "update"),
        ("cp:ver", cog.captcha_verified, "update"),
        ("cp:setup", cog.captcha_setup, "update"),
    )
    for key, handler, answer in routes:
        registry.route(key, handler, answer=answer)
    registry.public_route("cap:answer", cog.answer_form, answer="modal", cooldown=3.0)
    registry.public_route("cap:submit", cog.answer_submit, answer="reply", cooldown=3.0)
    registry.public_route("cap:alt", cog.alternative, answer="reply", cooldown=5.0)
    host.pipeline.add_filter("captcha", cog.typed)
    host.pipeline.add_filter("automod", cog.screen)
    host.events.on_join("security", cog.joined)
    host.events.on_join("captcha", cog.captcha_join)
    host.events.on_leave("captcha", cog.left)
    host.events.on_edit("automod", cog.edited)
    host.events.every("raid unlock", RAID_CHECK_EVERY, cog.expire_raids)
    host.events.every("captcha expiry", CAPTCHA_CHECK_EVERY, cog.expire_challenges)
    host.events.every("anti-nuke", NUKE_POLL_EVERY, cog.poll_nuke)
    sections = (
        ("automod", RULE_EMOJI, cog.automod_home, cog.automod_summary),
        ("antiraid", RAID_EMOJI, cog.raid_panel, cog.raid_summary),
        ("antinuke", NUKE_EMOJI, cog.nuke_panel, cog.nuke_summary),
        ("captcha", CAPTCHA_EMOJI, cog.captcha_panel, cog.captcha_summary),
    )
    for name, emoji, build, summary in sections:
        host.sections.add(ConfigSection(name, emoji, "security", build, summary))
