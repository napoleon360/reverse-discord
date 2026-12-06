from __future__ import annotations

import logging
import time
from collections.abc import Callable
from dataclasses import dataclass

from rcord_bot import EmbedBuilder, NotFoundError, Permissions, RcordApiError

from ..ui import Field, card, kind_color, lines

from .access import Access
from .errors import InvalidArgument, NexError, NotFound
from .i18n import Catalog, fill, placeholders, resolve_locale
from .mentions import AllowedMentions
from .outbox import Outbox
from .parsers import BAN_MAX, BAN_MIN, TIMEOUT_MAX, TIMEOUT_MIN, Threshold, fmt_dur, truncate
from .store import Case, DmStatus, GuildSettings, Store

MODERATE = Permissions.MODERATE_MEMBERS
KIND_PERMISSIONS: dict[str, int] = {
    "warn": MODERATE,
    "unwarn": MODERATE,
    "clearwarns": MODERATE,
    "note": MODERATE,
    "timeout": MODERATE,
    "untimeout": MODERATE,
    "kick": Permissions.KICK_MEMBERS,
    "ban": Permissions.BAN_MEMBERS,
    "unban": Permissions.BAN_MEMBERS,
    "softban": Permissions.BAN_MEMBERS,
}
DM_KINDS = frozenset({"warn", "timeout", "kick", "ban", "softban"})
SOFTBAN_PURGE_SECONDS = 7 * 86_400
PURGE_WINDOWS: dict[str, int] = {"aucune": 0, "1h": 3_600, "6h": 21_600, "12h": 43_200, "24h": 86_400, "3j": 259_200, "7j": 604_800}
PURGE_CHOICES: tuple[str, ...] = tuple(PURGE_WINDOWS)
SOFTBAN_DEFAULT_PURGE = PURGE_WINDOWS["24h"]
TEMPLATE_VARIABLES = frozenset({"serveur", "action", "raison", "duree", "moderateur", "membre"})
TEMPLATE_MAX = 1_000
REASON_MAX = 500
FIELD_MAX = 1_000
RETRY_MAX_SECONDS = 3_600
DURATION_KINDS = frozenset({"timeout", "ban"})


@dataclass(frozen=True)
class Outcome:
    case: Case
    dm: DmStatus | None = None
    warns: int = 0
    threshold: Outcome | None = None
    threshold_rule: Threshold | None = None
    threshold_skipped: str | None = None


def purge_seconds(choice: str) -> int:
    if choice not in PURGE_WINDOWS:
        raise InvalidArgument("errors.bad_choice", value=choice, choices=", ".join(PURGE_CHOICES))
    return PURGE_WINDOWS[choice]


def clean_reason(reason: str | None) -> str | None:
    if reason is None:
        return None
    stripped = reason.strip()
    if not stripped:
        return None
    return truncate(stripped, REASON_MAX)


def validate_template(text: str) -> str:
    cleaned = text.strip()
    if not cleaned:
        raise InvalidArgument("config.template_empty")
    if len(cleaned) > TEMPLATE_MAX:
        raise InvalidArgument("config.template_long", maximum=TEMPLATE_MAX)
    unknown = sorted(placeholders(cleaned) - TEMPLATE_VARIABLES)
    if unknown:
        raise InvalidArgument("config.template_unknown", names=", ".join("{" + name + "}" for name in unknown))
    return cleaned


class Sanctions:
    def __init__(
        self,
        store: Store,
        access: Access,
        outbox: Outbox,
        catalog: Catalog,
        *,
        clock: Callable[[], float] = time.time,
        logger: logging.Logger | None = None,
    ) -> None:
        self.store = store
        self.access = access
        self.guilds = access.guilds
        self.outbox = outbox
        self.catalog = catalog
        self._clock = clock
        self._log = logger or logging.getLogger("nex.sanctions")

    def guild_locale(self, guild_id: str) -> str:
        return resolve_locale(None, self.store.settings(guild_id).locale)

    def member_locale(self, guild_id: str, user_id: str) -> str:
        return resolve_locale(self.store.user_locale(user_id), self.store.settings(guild_id).locale)

    def duration_text(self, seconds: int | None, locale: str) -> str:
        return self.catalog.text(locale, "cases.permanent") if seconds is None else fmt_dur(seconds, locale)

    async def _name(self, guild_id: str, user_id: str) -> str:
        member = await self.guilds.member(guild_id, user_id)
        return user_id if member is None else member.name

    async def _dm(self, settings: GuildSettings, kind: str, target_id: str, moderator_id: str, reason: str | None, duration: int | None) -> DmStatus:
        if not settings.sanction_dm:
            return "disabled"
        locale = self.member_locale(settings.guild_id, target_id)
        values: dict[str, object] = {
            "serveur": await self.guilds.guild_name(settings.guild_id),
            "action": self.catalog.text(locale, f"actions.{kind}"),
            "raison": reason or self.catalog.text(locale, "cases.no_reason"),
            "duree": self.duration_text(duration, locale),
            "moderateur": await self._name(settings.guild_id, moderator_id),
            "membre": await self._name(settings.guild_id, target_id),
        }
        template = settings.sanction_dm_template
        text = fill(template, values) if template else self.dm_text(locale, kind, values)
        sent = await self.outbox.dm(target_id, text)
        return "sent" if sent else "failed"

    def dm_text(self, locale: str, kind: str, values: dict[str, object]) -> str:
        text = self.catalog.text
        return lines(
            text(locale, "dm.title", **values),
            text(locale, "dm.reason", **values),
            text(locale, "dm.duration", **values) if kind in DURATION_KINDS else None,
        )

    def case_embed(self, case: Case, locale: str) -> EmbedBuilder:
        text = self.catalog.text
        fields = [
            Field(text(locale, "cases.member"), f"<@{case.target_id}>\n`{case.target_id}`", True),
            Field(text(locale, "cases.moderator"), f"<@{case.moderator_id}>" + (text(locale, "cases.automatic") if case.automatic else ""), True),
        ]
        if case.duration_secs is not None:
            fields.append(Field(text(locale, "cases.duration"), fmt_dur(case.duration_secs, locale), True))
        if case.kind == "warn":
            fields.append(Field(text(locale, "cases.state"), text(locale, "cases.active" if case.active else "cases.inactive"), True))
        if case.dm_status is not None:
            fields.append(Field(text(locale, "cases.dm"), text(locale, f"cases.dm_{case.dm_status}"), True))
        if case.related_case is not None:
            fields.append(Field(text(locale, "cases.related"), text(locale, "cases.related_value", number=case.related_case), True))
        reason = truncate(case.reason, FIELD_MAX) if case.reason else text(locale, "cases.no_reason_shown")
        return card(
            text(locale, "cases.title", number=case.number, action=text(locale, f"actions.{case.kind}")),
            color=kind_color(case.kind),
            description=reason,
            fields=fields,
            timestamp_ms=case.created_at * 1000,
        )

    async def log_embed(self, guild_id: str, embed: EmbedBuilder) -> bool:
        channel_id = self.store.settings(guild_id).log_channel_id
        if channel_id is None:
            return False
        try:
            await self.outbox.send(channel_id, embeds=[embed], allowed=AllowedMentions.nobody())
        except RcordApiError as error:
            self._log.warning("log channel %s of guild %s refused a message: %s", channel_id, guild_id, error)
            return False
        return True

    async def _record(
        self,
        guild_id: str,
        kind: str,
        target_id: str,
        moderator_id: str,
        reason: str | None,
        *,
        duration: int | None = None,
        active: bool = False,
        automatic: bool = False,
        dm: DmStatus | None = None,
        related: int | None = None,
    ) -> Case:
        case = self.store.create_case(
            guild_id,
            kind,
            target_id,
            moderator_id,
            reason,
            duration_secs=duration,
            active=active,
            automatic=automatic,
            dm_status=dm,
            related_case=related,
        )
        await self.log_embed(guild_id, self.case_embed(case, self.guild_locale(guild_id)))
        return case

    async def warn(self, guild_id: str, moderator_id: str, target_id: str, reason: str | None, *, automatic: bool = False) -> Outcome:
        cleaned = clean_reason(reason)
        await self.access.check_target(guild_id, moderator_id, target_id)
        settings = self.store.settings(guild_id)
        dm = await self._dm(settings, "warn", target_id, moderator_id, cleaned, None)
        case = await self._record(guild_id, "warn", target_id, moderator_id, cleaned, active=True, automatic=automatic, dm=dm)
        count = len(self.store.active_warns(guild_id, target_id, settings.warn_expiry_days))
        rule = next((entry for entry in settings.thresholds if entry.count == count), None)
        if rule is None:
            return Outcome(case, dm=dm, warns=count)
        blocker = await self._threshold_blocker(guild_id, moderator_id, target_id, rule)
        if blocker is not None:
            return Outcome(case, dm=dm, warns=count, threshold_rule=rule, threshold_skipped=blocker)
        automatic_reason = self.catalog.text(self.guild_locale(guild_id), "thresholds.reason", count=count, case=case.number)
        try:
            triggered = await self._apply_threshold(guild_id, target_id, rule, automatic_reason, case.number)
        except (NexError, RcordApiError) as error:
            self._log.warning("threshold %s on guild %s failed: %s", rule.render(), guild_id, error)
            return Outcome(case, dm=dm, warns=count, threshold_rule=rule, threshold_skipped="thresholds.failed")
        return Outcome(case, dm=dm, warns=count, threshold=triggered, threshold_rule=rule)

    async def _threshold_blocker(self, guild_id: str, moderator_id: str, target_id: str, rule: Threshold) -> str | None:
        bits = KIND_PERMISSIONS[rule.action]
        if not await self.access.has(guild_id, moderator_id, bits, moderator_roles=True):
            return "thresholds.moderator_lacks"
        if await self.access.bot_missing(guild_id, bits):
            return "thresholds.bot_lacks"
        if rule.action == "timeout" and await self.access.is_admin(guild_id, target_id):
            return "hierarchy.target_admin"
        return None

    async def _apply_threshold(self, guild_id: str, target_id: str, rule: Threshold, reason: str, warn_case: int) -> Outcome:
        bot_id = self.guilds.bot_id
        if rule.action == "timeout":
            return await self.timeout(guild_id, bot_id, target_id, rule.duration or TIMEOUT_MIN, reason, automatic=True, related=warn_case)
        if rule.action == "kick":
            return await self.kick(guild_id, bot_id, target_id, reason, automatic=True, related=warn_case)
        return await self.ban(guild_id, bot_id, target_id, reason, seconds=rule.duration, automatic=True, related=warn_case)

    async def unwarn(self, guild_id: str, moderator_id: str, number: int, reason: str | None) -> Outcome:
        case = self.store.case(guild_id, number)
        if case is None:
            raise NotFound("cases.not_found", number=number)
        if case.kind != "warn":
            raise InvalidArgument("unwarn.not_a_warn", number=number)
        if not case.active or not self.store.deactivate_warn(guild_id, number):
            raise InvalidArgument("unwarn.inactive", number=number)
        return Outcome(await self._record(guild_id, "unwarn", case.target_id, moderator_id, clean_reason(reason), related=number))

    async def clearwarns(self, guild_id: str, moderator_id: str, target_id: str, reason: str | None) -> tuple[int, Outcome]:
        cleared = self.store.deactivate_warns(guild_id, target_id)
        if cleared == 0:
            raise InvalidArgument("clearwarns.none", member=f"<@{target_id}>")
        return cleared, Outcome(await self._record(guild_id, "clearwarns", target_id, moderator_id, clean_reason(reason)))

    async def note(self, guild_id: str, moderator_id: str, target_id: str, text: str) -> Outcome:
        cleaned = clean_reason(text)
        if cleaned is None:
            raise InvalidArgument("note.empty")
        return Outcome(await self._record(guild_id, "note", target_id, moderator_id, cleaned))

    async def timeout(
        self,
        guild_id: str,
        moderator_id: str,
        target_id: str,
        seconds: int,
        reason: str | None,
        *,
        automatic: bool = False,
        related: int | None = None,
    ) -> Outcome:
        if not TIMEOUT_MIN <= seconds <= TIMEOUT_MAX:
            raise InvalidArgument("timeout.range")
        cleaned = clean_reason(reason)
        await self.access.check_target(guild_id, moderator_id, target_id)
        await self.access.check_timeout_target(guild_id, target_id)
        await self.guilds.timeout(guild_id, target_id, seconds, cleaned)
        dm = await self._dm(self.store.settings(guild_id), "timeout", target_id, moderator_id, cleaned, seconds)
        case = await self._record(guild_id, "timeout", target_id, moderator_id, cleaned, duration=seconds, automatic=automatic, dm=dm, related=related)
        return Outcome(case, dm=dm)

    async def untimeout(self, guild_id: str, moderator_id: str, target_id: str, reason: str | None) -> Outcome:
        cleaned = clean_reason(reason)
        member = await self.access.check_target(guild_id, moderator_id, target_id)
        if member is None or member.timed_out_until is None or member.timed_out_until <= int(self._clock()):
            raise InvalidArgument("untimeout.not_timed_out", member=f"<@{target_id}>")
        await self.guilds.untimeout(guild_id, target_id, cleaned)
        return Outcome(await self._record(guild_id, "untimeout", target_id, moderator_id, cleaned))

    async def kick(
        self,
        guild_id: str,
        moderator_id: str,
        target_id: str,
        reason: str | None,
        *,
        automatic: bool = False,
        related: int | None = None,
    ) -> Outcome:
        cleaned = clean_reason(reason)
        await self.access.check_target(guild_id, moderator_id, target_id)
        dm = await self._dm(self.store.settings(guild_id), "kick", target_id, moderator_id, cleaned, None)
        await self.guilds.kick(guild_id, target_id, cleaned)
        case = await self._record(guild_id, "kick", target_id, moderator_id, cleaned, automatic=automatic, dm=dm, related=related)
        return Outcome(case, dm=dm)

    async def ban(
        self,
        guild_id: str,
        moderator_id: str,
        target_id: str,
        reason: str | None,
        *,
        seconds: int | None = None,
        delete_seconds: int = 0,
        automatic: bool = False,
        related: int | None = None,
    ) -> Outcome:
        if seconds is not None and not BAN_MIN <= seconds <= BAN_MAX:
            raise InvalidArgument("ban.range")
        if not 0 <= delete_seconds <= SOFTBAN_PURGE_SECONDS:
            raise InvalidArgument("ban.purge_range")
        cleaned = clean_reason(reason)
        member = await self.access.check_target(guild_id, moderator_id, target_id, require_member=False)
        dm: DmStatus | None = None
        if member is not None:
            dm = await self._dm(self.store.settings(guild_id), "ban", target_id, moderator_id, cleaned, seconds)
        await self.guilds.ban(guild_id, target_id, cleaned, delete_seconds)
        case = await self._record(guild_id, "ban", target_id, moderator_id, cleaned, duration=seconds, automatic=automatic, dm=dm, related=related)
        if seconds is None:
            self.store.remove_temp_ban(guild_id, target_id)
        else:
            self.store.add_temp_ban(guild_id, target_id, int(self._clock()) + seconds, case.number)
        return Outcome(case, dm=dm)

    async def unban(self, guild_id: str, moderator_id: str, target_id: str, reason: str | None) -> Outcome:
        cleaned = clean_reason(reason)
        try:
            await self.guilds.unban(guild_id, target_id, cleaned)
        except NotFoundError as error:
            self.store.remove_temp_ban(guild_id, target_id)
            raise NotFound("unban.not_banned", member=f"<@{target_id}>") from error
        pending = self.store.temp_ban(guild_id, target_id)
        self.store.remove_temp_ban(guild_id, target_id)
        related = None if pending is None else pending.case_number
        return Outcome(await self._record(guild_id, "unban", target_id, moderator_id, cleaned, related=related))

    async def softban(self, guild_id: str, moderator_id: str, target_id: str, reason: str | None, *, delete_seconds: int = SOFTBAN_DEFAULT_PURGE) -> Outcome:
        if not 0 <= delete_seconds <= SOFTBAN_PURGE_SECONDS:
            raise InvalidArgument("ban.purge_range")
        cleaned = clean_reason(reason)
        member = await self.access.check_target(guild_id, moderator_id, target_id, require_member=False)
        dm: DmStatus | None = None
        if member is not None:
            dm = await self._dm(self.store.settings(guild_id), "softban", target_id, moderator_id, cleaned, None)
        await self.guilds.ban(guild_id, target_id, cleaned, delete_seconds)
        try:
            await self.guilds.unban(guild_id, target_id, cleaned)
        except RcordApiError as error:
            self._log.warning("softban of %s on guild %s left the ban in place: %s", target_id, guild_id, error)
            await self._record(guild_id, "ban", target_id, moderator_id, cleaned, dm=dm)
            raise InvalidArgument("softban.unban_failed", member=f"<@{target_id}>") from error
        self.store.remove_temp_ban(guild_id, target_id)
        return Outcome(await self._record(guild_id, "softban", target_id, moderator_id, cleaned, dm=dm))

    async def expire_temp_bans(self) -> list[Case]:
        lifted: list[Case] = []
        for due in self.store.due_temp_bans():
            reason = self.catalog.text(self.guild_locale(due.guild_id), "tempban.expired_reason", case=due.case_number)
            try:
                await self.guilds.unban(due.guild_id, due.user_id, reason)
            except NotFoundError:
                self.store.remove_temp_ban(due.guild_id, due.user_id)
                continue
            except RcordApiError as error:
                wait = min(RETRY_MAX_SECONDS, 60 * 2 ** min(due.attempts, 6))
                self.store.defer_temp_ban(due.guild_id, due.user_id, wait)
                self._log.warning("automatic unban of %s on guild %s failed, retrying in %d s: %s", due.user_id, due.guild_id, wait, error)
                continue
            self.store.remove_temp_ban(due.guild_id, due.user_id)
            lifted.append(await self._record(due.guild_id, "unban", due.user_id, self.guilds.bot_id, reason, automatic=True, related=due.case_number))
        return lifted
