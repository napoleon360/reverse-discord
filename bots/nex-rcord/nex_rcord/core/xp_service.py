from __future__ import annotations

import logging
from collections.abc import Sequence
from dataclasses import dataclass

from rcord_bot import EmbedBuilder, Permissions, RcordApiError

from ..ui import Field, card, category_color
from .assign import assignable_role
from .commands import Services
from .errors import InvalidArgument
from .levels import Reward, announcement, group_number, progress, progress_bar, reward_diff
from .mentions import AllowedMentions
from .outbox import CONTENT_MAX
from .permissions import GRANT_ROLES
from .xp_store import Change, XpSettings, XpStore

ANNOUNCE_PERMISSIONS = Permissions.VIEW_CHANNEL | Permissions.SEND_MESSAGES
REWARD_REASON = "Nex : récompense de niveau"


@dataclass(frozen=True)
class Blocked:
    role_id: str
    key: str
    values: dict[str, object]


@dataclass
class SyncReport:
    added: int = 0
    removed: int = 0
    failed: int = 0
    finished: bool = True


class LevelsService:
    def __init__(self, services: Services, log: logging.Logger) -> None:
        self.services = services
        self.xp = XpStore(services.store)
        self.access = services.access
        self.guilds = services.access.guilds
        self.outbox = services.outbox
        self.catalog = services.catalog
        self.sanctions = services.sanctions
        self.clock = services.clock
        self.log = log

    def locale(self, guild_id: str) -> str:
        return self.sanctions.guild_locale(guild_id)

    async def grant_xp(
        self,
        guild_id: str,
        user_id: str,
        amount: int,
        *,
        channel_id: str | None = None,
        messages: int = 0,
        voice_seconds: int = 0,
        period: bool = True,
        announce: bool = True,
    ) -> Change:
        change = self.xp.grant(guild_id, user_id, amount, messages=messages, voice_seconds=voice_seconds, now=self.clock(), period=period)
        await self.settle(change, channel_id, announce=announce)
        return change

    async def settle(self, change: Change, channel_id: str | None = None, *, announce: bool = True) -> None:
        if change.level_changed:
            await self.sync_member(change.guild_id, change.user_id, change.new_level)
        if announce and change.leveled_up:
            await self.announce(change, channel_id)

    async def blocked_rewards(self, guild_id: str, rewards: Sequence[Reward]) -> list[Blocked]:
        blocked: list[Blocked] = []
        for reward in rewards:
            try:
                await assignable_role(self.access, guild_id, reward.role_id)
            except InvalidArgument as problem:
                blocked.append(Blocked(reward.role_id, problem.key, dict(problem.values)))
        return blocked

    async def sync_member(self, guild_id: str, user_id: str, level: int) -> SyncReport:
        report = SyncReport()
        rewards = self.xp.rewards(guild_id)
        if not rewards or await self.access.bot_missing(guild_id, GRANT_ROLES):
            return report
        member = await self.guilds.member(guild_id, user_id)
        if member is None or member.bot:
            return report
        skipped = frozenset(entry.role_id for entry in await self.blocked_rewards(guild_id, rewards))
        diff = reward_diff(level, member.role_ids, rewards, self.xp.settings(guild_id).reward_mode, skipped)
        await self._apply_diff(guild_id, user_id, diff.add, diff.remove, report)
        return report

    async def _apply_diff(self, guild_id: str, user_id: str, add: Sequence[str], remove: Sequence[str], report: SyncReport) -> None:
        for role_id in add:
            try:
                await self.guilds.add_role(guild_id, user_id, role_id, REWARD_REASON)
                report.added += 1
            except RcordApiError as error:
                report.failed += 1
                self.log.warning("level reward %s not granted to %s in %s: %s", role_id, user_id, guild_id, error)
        for role_id in remove:
            try:
                await self.guilds.remove_role(guild_id, user_id, role_id, REWARD_REASON)
                report.removed += 1
            except RcordApiError as error:
                report.failed += 1
                self.log.warning("level reward %s not removed from %s in %s: %s", role_id, user_id, guild_id, error)

    async def resync_guild(self, guild_id: str, budget: int) -> SyncReport:
        report = SyncReport()
        rewards = self.xp.rewards(guild_id)
        settings = self.xp.settings(guild_id)
        if not rewards:
            self.xp.update(guild_id, rewards_dirty=False)
            return report
        if await self.access.bot_missing(guild_id, GRANT_ROLES):
            report.finished = False
            return report
        skipped = frozenset(entry.role_id for entry in await self.blocked_rewards(guild_id, rewards))
        managed = {reward.role_id for reward in rewards}
        levels = self.xp.levels(guild_id)
        holders = await self.guilds.member_role_map(guild_id)
        calls = 0
        for user_id, held in sorted(holders.items()):
            level = levels.get(user_id, 0)
            if level == 0 and not managed.intersection(held):
                continue
            diff = reward_diff(level, held, rewards, settings.reward_mode, skipped)
            if diff.empty:
                continue
            if calls + len(diff.add) + len(diff.remove) > budget and calls > 0:
                report.finished = False
                return report
            calls += len(diff.add) + len(diff.remove)
            await self._apply_diff(guild_id, user_id, diff.add, diff.remove, report)
        self.xp.update(guild_id, rewards_dirty=False)
        return report

    def announce_text(self, settings: XpSettings, locale: str, change: Change, *, mention: str, name: str, server: str) -> str:
        template = settings.announce_text or self.catalog.text(locale, "levels.announce_default")
        state = progress(settings.curve, change.new_total)
        remaining = 0 if state.top else state.needed - state.into
        return announcement(
            template,
            user=mention,
            username=name,
            level=change.new_level,
            old_level=change.old_level,
            server=server,
            xp=group_number(change.new_total, locale),
            next_xp=group_number(remaining, locale),
            limit=CONTENT_MAX,
        )

    def announce_embed(self, settings: XpSettings, locale: str, change: Change, text: str) -> EmbedBuilder:
        state = progress(settings.curve, change.new_total)
        percent = int(state.ratio * 100)
        bar = f"{progress_bar(state.ratio)} {percent} %"
        return card(
            self.catalog.text(locale, "levels.announce_title", level=change.new_level),
            color=category_color("levels"),
            description=text,
            fields=[Field(self.catalog.text(locale, "levels.announce_progress"), bar)],
        )

    async def announce(self, change: Change, channel_id: str | None) -> bool:
        guild_id = change.guild_id
        settings = self.xp.settings(guild_id)
        if settings.announce_mode == "off":
            return False
        locale = self.locale(guild_id)
        member = await self.guilds.member(guild_id, change.user_id)
        name = change.user_id if member is None else member.name
        server = await self.guilds.guild_name(guild_id)
        if settings.announce_mode == "dm":
            plain = self.announce_text(settings, locale, change, mention=name, name=name, server=server)
            return await self.outbox.dm(change.user_id, plain)
        target = settings.announce_channel_id if settings.announce_mode == "channel" else channel_id or settings.announce_channel_id
        if target is None:
            return False
        if await self.access.bot_missing(guild_id, ANNOUNCE_PERMISSIONS, target):
            self.log.info("level announcement for %s skipped: Nex cannot write in %s", change.user_id, target)
            return False
        text = self.announce_text(settings, locale, change, mention=f"<@{change.user_id}>", name=name, server=server)
        allowed = AllowedMentions.only_users(change.user_id)
        try:
            if settings.announce_style == "embed":
                await self.outbox.send(target, f"<@{change.user_id}>", embeds=[self.announce_embed(settings, locale, change, text)], allowed=allowed)
            else:
                await self.outbox.send(target, text, allowed=allowed)
        except RcordApiError as error:
            self.log.warning("level announcement for %s failed in %s: %s", change.user_id, target, error)
            return False
        return True
