from __future__ import annotations

from rcord_bot import EmbedBuilder, NotFoundError, Permissions
from rcord_bot.models import CommandChoice

from ..core.commands import Args, Command, Context, Param
from ..core.errors import InvalidArgument, NexError, NotFound
from ..core.guilds import audit_reason
from ..core.host import Host
from ..core.i18n import format_date
from ..core.parsers import SLOWMODE_MAX, TIMEOUT_DEFAULT, fmt_dur, member_id, parse_dur, truncate
from ..core.sanctions import Outcome
from ..core.store import Case, ChannelLock
from ..ui import (
    Choice,
    Field,
    Panel,
    back_button,
    button,
    buttons,
    card,
    category_color,
    confirm,
    kind_color,
    lines,
    menu,
    modal,
    pager,
    paginate,
    success,
    text_field,
    tone_color,
)

NAME = "moderation"
MODERATE = Permissions.MODERATE_MEMBERS
SEND = Permissions.SEND_MESSAGES
VIEW = Permissions.VIEW_CHANNEL
HISTORY_PAGE = 5
CLEAR_MAX = 100
BULK_MAX = 100
SLOWMODE_OFF = frozenset({"0", "off", "aucun", "non", "none", "no"})
CHOICE_NAME_MAX = 100


class ModerationCog:
    def __init__(self, host: Host) -> None:
        self.host = host
        self.services = host.services
        self.store = host.services.store
        self.sanctions = host.services.sanctions
        self.access = host.services.access

    def _name(self, guild_id: str, user_id: str) -> str:
        cached = self.host.bot.cache.get_member(guild_id, user_id)
        if cached is None:
            return user_id
        return cached.get("nick") or cached["user"].get("display_name") or cached["user"]["username"]

    def _dm_line(self, ctx: Context, outcome: Outcome) -> str | None:
        if outcome.dm == "sent":
            return ctx.t("moderation.dm_sent")
        if outcome.dm == "failed":
            return ctx.t("moderation.dm_failed")
        return None

    def _threshold_line(self, ctx: Context, outcome: Outcome) -> str | None:
        rule = outcome.threshold_rule
        if rule is None:
            return None
        if outcome.threshold is not None:
            triggered = outcome.threshold.case
            duration = "" if triggered.duration_secs is None else " " + ctx.t("moderation.for_duration", duration=fmt_dur(triggered.duration_secs, ctx.locale))
            return ctx.t("thresholds.applied", count=rule.count, action=ctx.t(f"actions.{rule.action}"), duration=duration, case=triggered.number)
        return ctx.t("thresholds.skipped", count=rule.count, action=ctx.t(f"actions.{rule.action}"), reason=ctx.t(outcome.threshold_skipped or "thresholds.failed"))

    def _done(self, ctx: Context, outcome: Outcome, summary: str, extra: list[Field] | None = None) -> Panel:
        case = outcome.case
        fields = [Field(ctx.t("cases.reason"), case.reason or ctx.t("cases.no_reason_shown"))]
        if case.duration_secs is not None:
            fields.append(Field(ctx.t("cases.duration"), fmt_dur(case.duration_secs, ctx.locale), True))
        dm = self._dm_line(ctx, outcome)
        if dm:
            fields.append(Field(ctx.t("cases.dm"), dm, True))
        fields.extend(extra or [])
        title = ctx.t("cases.title", number=case.number, action=ctx.t(f"actions.{case.kind}"))
        embed = card(title, color=kind_color(case.kind), description=summary, fields=fields)
        row = buttons(button("secondary", ctx.pid("case", "show", case.number), ctx.t("moderation.open_case")))
        return Panel([embed]).with_rows(row)

    async def _reply(self, ctx: Context, panel: Panel) -> None:
        await ctx.show(panel)

    def _threshold_field(self, ctx: Context, outcome: Outcome) -> list[Field]:
        line = self._threshold_line(ctx, outcome)
        if line is None:
            return []
        follow = None if outcome.threshold is None else self._dm_line(ctx, outcome.threshold)
        return [Field(ctx.t("moderation.threshold_field"), lines(line, follow))]

    async def warn(self, ctx: Context, args: Args) -> None:
        reason = args.text("raison")
        targets = args.members("membres")
        done: list[tuple[str, Outcome]] = []
        failed: list[tuple[str, NexError]] = []
        for target in targets:
            try:
                outcome = await self.sanctions.warn(ctx.guild_id, ctx.author_id, target, reason)
            except NexError as error:
                failed.append((target, error))
                continue
            done.append((target, outcome))
        if len(targets) == 1 and done:
            target, outcome = done[0]
            summary = ctx.t("moderation.warned", member=f"<@{target}>", count=outcome.warns)
            await self._reply(ctx, self._done(ctx, outcome, summary, self._threshold_field(ctx, outcome)))
            return
        if len(targets) == 1 and failed:
            raise failed[0][1]
        report = [ctx.t("moderation.warned_line", member=f"<@{target}>", case=outcome.case.number, count=outcome.warns) for target, outcome in done]
        report += [ctx.t("moderation.failed_line", member=f"<@{target}>", reason=ctx.t(error.key, **error.values)) for target, error in failed]
        thresholds = [field for _, outcome in done for field in self._threshold_field(ctx, outcome)]
        fields = [Field(ctx.t("cases.reason"), reason or ctx.t("cases.no_reason_shown")), *thresholds[:5]]
        tone = "warning" if failed else "success"
        embed = card(ctx.t("moderation.warned_many", done=len(done), total=len(targets)), color=tone_color(tone), description="\n".join(report), fields=fields)
        await self._reply(ctx, Panel([embed]))

    async def unwarn(self, ctx: Context, args: Args) -> None:
        number = args.integer("cas")
        if number is None:
            raise InvalidArgument("errors.out_of_range", name="cas", low=1, high="")
        outcome = await self.sanctions.unwarn(ctx.guild_id, ctx.author_id, number, args.text("raison"))
        await self._reply(ctx, self._done(ctx, outcome, ctx.t("moderation.unwarned", number=number, member=f"<@{outcome.case.target_id}>")))

    async def complete_warns(self, ctx: Context, option: str, typed: str) -> list[CommandChoice]:
        settings = self.store.settings(ctx.guild_id)
        needle = typed.strip().lstrip("#").lower()
        choices: list[CommandChoice] = []
        for case in self.store.recent_active_warns(ctx.guild_id, settings.warn_expiry_days, 100):
            name = self._name(ctx.guild_id, case.target_id)
            label = truncate(f"#{case.number} · {name} · {case.reason or ctx.t('cases.no_reason')}", CHOICE_NAME_MAX)
            if needle and needle not in str(case.number) and needle not in name.lower():
                continue
            choices.append({"name": label, "value": case.number})
            if len(choices) >= 25:
                break
        return choices

    async def clearwarns(self, ctx: Context, args: Args) -> None:
        target = args.member("membre") or ""
        cleared, outcome = await self.sanctions.clearwarns(ctx.guild_id, ctx.author_id, target, args.text("raison"))
        await self._reply(ctx, self._done(ctx, outcome, ctx.t("moderation.warns_cleared", count=cleared, member=f"<@{target}>")))

    async def timeout(self, ctx: Context, args: Args) -> None:
        target = args.member("membre") or ""
        seconds = args.duration("duree") or TIMEOUT_DEFAULT
        outcome = await self.sanctions.timeout(ctx.guild_id, ctx.author_id, target, seconds, args.text("raison"))
        await self._reply(ctx, self._done(ctx, outcome, ctx.t("moderation.timed_out", member=f"<@{target}>", duration=fmt_dur(seconds, ctx.locale))))

    async def untimeout(self, ctx: Context, args: Args) -> None:
        target = args.member("membre") or ""
        outcome = await self.sanctions.untimeout(ctx.guild_id, ctx.author_id, target, args.text("raison"))
        await self._reply(ctx, self._done(ctx, outcome, ctx.t("moderation.untimed_out", member=f"<@{target}>")))

    async def kick(self, ctx: Context, args: Args) -> None:
        target = args.member("membre") or ""
        outcome = await self.sanctions.kick(ctx.guild_id, ctx.author_id, target, args.text("raison"))
        await self._reply(ctx, self._done(ctx, outcome, ctx.t("moderation.kicked", member=f"<@{target}>")))

    async def ban(self, ctx: Context, args: Args) -> None:
        target = args.member("membre") or ""
        seconds = args.duration("duree")
        outcome = await self.sanctions.ban(ctx.guild_id, ctx.author_id, target, args.text("raison"), seconds=seconds)
        if seconds is None:
            line = ctx.t("moderation.banned", member=f"<@{target}>")
        else:
            until = format_date(outcome.case.created_at + seconds, ctx.locale)
            line = ctx.t("moderation.banned_temp", member=f"<@{target}>", duration=fmt_dur(seconds, ctx.locale), until=until)
        await self._reply(ctx, self._done(ctx, outcome, line))

    async def unban(self, ctx: Context, args: Args) -> None:
        raw = (args.text("membre") or "").strip()
        target = member_id(raw)
        if target is None:
            raise InvalidArgument("unban.bad_member", value=raw)
        outcome = await self.sanctions.unban(ctx.guild_id, ctx.author_id, target, args.text("raison"))
        await self._reply(ctx, self._done(ctx, outcome, ctx.t("moderation.unbanned", member=f"<@{target}>")))

    async def complete_bans(self, ctx: Context, option: str, typed: str) -> list[CommandChoice]:
        needle = typed.strip().lower()
        choices: list[CommandChoice] = []
        for ban in await self.access.guilds.bans(ctx.guild_id):
            if needle and needle not in ban.name.lower() and needle not in ban.user_id:
                continue
            choices.append({"name": truncate(f"{ban.name} ({ban.user_id})", CHOICE_NAME_MAX), "value": ban.user_id})
            if len(choices) >= 25:
                break
        return choices

    async def softban(self, ctx: Context, args: Args) -> None:
        target = args.member("membre") or ""
        outcome = await self.sanctions.softban(ctx.guild_id, ctx.author_id, target, args.text("raison"))
        await self._reply(ctx, self._done(ctx, outcome, ctx.t("moderation.softbanned", member=f"<@{target}>")))

    async def note(self, ctx: Context, args: Args) -> None:
        target = args.member("membre") or ""
        outcome = await self.sanctions.note(ctx.guild_id, ctx.author_id, target, args.text("texte") or "")
        await self._reply(ctx, self._done(ctx, outcome, ctx.t("moderation.noted", member=f"<@{target}>")))

    def case_panel(self, ctx: Context, case: Case, back: str | None = None) -> Panel:
        embed = self.sanctions.case_embed(case, ctx.locale)
        row = buttons(
            button("primary", ctx.pid("case", "edit", case.number), ctx.t("moderation.edit_reason")),
            button("secondary", ctx.pid("hist", "page", case.target_id, 1), ctx.t("moderation.open_history")),
            button("danger", ctx.pid("case", "delete", case.number), ctx.t("moderation.delete_case")),
            None if back is None else back_button(ctx.t, back),
        )
        return Panel([embed]).with_rows(row)

    def _found(self, ctx: Context, number: int) -> Case:
        found = self.store.case(ctx.guild_id, number)
        if found is None:
            raise NotFound("cases.not_found", number=number)
        return found

    async def case(self, ctx: Context, args: Args) -> None:
        await ctx.show(self.case_panel(ctx, self._found(ctx, args.integer("numero") or 0)))

    async def _moderator(self, ctx: Context) -> None:
        await ctx.require(MODERATE, moderator_roles=True)

    def _case_number(self, parts: list[str]) -> int:
        if not parts or not parts[0].isdigit():
            raise InvalidArgument("errors.stale_button")
        return int(parts[0])

    async def case_show(self, ctx: Context, parts: list[str]) -> None:
        await self._moderator(ctx)
        await ctx.replace(self.case_panel(ctx, self._found(ctx, self._case_number(parts))))

    async def case_pick(self, ctx: Context, parts: list[str]) -> None:
        await self._moderator(ctx)
        values = [] if ctx.interaction is None else ctx.interaction.values
        number = self._case_number(values)
        back = ctx.pid("hist", "page", parts[0], parts[1]) if len(parts) == 2 and parts[0].isdigit() and parts[1].isdigit() else None
        await ctx.replace(self.case_panel(ctx, self._found(ctx, number), back))

    async def case_edit(self, ctx: Context, parts: list[str]) -> None:
        await self._moderator(ctx)
        found = self._found(ctx, self._case_number(parts))
        field = text_field("raison", ctx.t("moderation.reason_label"), placeholder=ctx.t("moderation.reason_placeholder"), max_length=500, paragraph=True, required=False, value=found.reason)
        await ctx.modal(modal(ctx.pid("case", "reason", found.number), ctx.t("moderation.edit_title", number=found.number), field))

    async def case_reason(self, ctx: Context, parts: list[str]) -> None:
        await self._moderator(ctx)
        number = self._case_number(parts)
        interaction = ctx.interaction
        if interaction is None:
            return
        reason = (interaction.field("raison") or "").strip() or None
        updated = self.store.update_case_reason(ctx.guild_id, number, reason)
        if updated is None:
            raise NotFound("cases.not_found", number=number)
        await ctx.replace(self.case_panel(ctx, updated))
        guild_locale = self.sanctions.guild_locale(ctx.guild_id)
        log = self.sanctions.case_embed(updated, guild_locale).set_footer(self.services.catalog.text(guild_locale, "moderation.log_reason_edited", moderator=self._name(ctx.guild_id, ctx.author_id)))
        await self.sanctions.log_embed(ctx.guild_id, log)

    async def case_delete(self, ctx: Context, parts: list[str]) -> None:
        await self._moderator(ctx)
        found = self._found(ctx, self._case_number(parts))
        title = ctx.t("moderation.delete_title", number=found.number)
        fields = [Field(ctx.t("cases.member"), f"<@{found.target_id}>", True), Field(ctx.t("cases.reason"), found.reason or ctx.t("cases.no_reason_shown"), True)]
        panel = confirm(ctx.t, title, ctx.t("moderation.delete_prompt"), confirm_id=ctx.pid("case", "confirm", found.number), cancel_id=ctx.pid("case", "show", found.number), confirm_label=ctx.t("moderation.delete_confirm"), fields=fields)
        await ctx.replace(panel)

    async def case_confirm(self, ctx: Context, parts: list[str]) -> None:
        await self._moderator(ctx)
        number = self._case_number(parts)
        found = self._found(ctx, number)
        if not self.store.delete_case(ctx.guild_id, number):
            raise NotFound("cases.not_found", number=number)
        done = success(ctx.t("moderation.case_deleted_title", number=number), ctx.t("moderation.case_deleted"))
        await ctx.replace(done.with_rows(buttons(button("secondary", ctx.pid("hist", "page", found.target_id, 1), ctx.t("moderation.open_history")))))
        guild_locale = self.sanctions.guild_locale(ctx.guild_id)
        text = self.services.catalog.text
        log = card(
            text(guild_locale, "moderation.log_case_deleted", number=number),
            color=tone_color("neutral"),
            fields=[Field(text(guild_locale, "cases.member"), f"<@{found.target_id}>", True), Field(text(guild_locale, "cases.moderator"), f"<@{ctx.author_id}>", True)],
            timestamp_ms=int(self.services.clock() * 1000),
        )
        await self.sanctions.log_embed(ctx.guild_id, log)

    def history_panel(self, ctx: Context, target: str, page_number: int, moderator: bool) -> Panel:
        total = self.store.count_cases_for(ctx.guild_id, target, include_notes=moderator)
        page = paginate(total, page_number, HISTORY_PAGE)
        cases = self.store.cases_for(ctx.guild_id, target, offset=page.offset, limit=HISTORY_PAGE, include_notes=moderator)
        settings = self.store.settings(ctx.guild_id)
        active = len(self.store.active_warns(ctx.guild_id, target, settings.warn_expiry_days))
        summary = ctx.t("moderation.history_summary", member=f"<@{target}>", active=active, total=total) if total else ctx.t("moderation.history_empty", member=f"<@{target}>")
        fields: list[Field] = []
        for case in cases:
            state = ""
            if case.kind == "warn":
                state = " \u00b7 " + ctx.t("cases.active" if case.active else "cases.inactive")
            head = ctx.t("moderation.history_head", number=case.number, action=ctx.t(f"actions.{case.kind}"), state=state)
            details = [truncate(case.reason or ctx.t("cases.no_reason_shown"), 300)]
            meta = format_date(case.created_at, ctx.locale)
            if case.duration_secs is not None:
                meta += " \u00b7 " + fmt_dur(case.duration_secs, ctx.locale)
            if moderator:
                meta += " \u00b7 " + ctx.t("cases.by", moderator=f"<@{case.moderator_id}>")
            details.append(meta)
            fields.append(Field(head, "\n".join(details)))
        embed = card(ctx.t("moderation.history_title", member=self._name(ctx.guild_id, target)), color=category_color("moderation"), description=summary, fields=fields)
        panel = Panel([embed])
        if moderator and cases:
            choices = [Choice(ctx.t("moderation.history_option", number=case.number, action=ctx.t(f"actions.{case.kind}")), str(case.number), description=truncate(case.reason or ctx.t("cases.no_reason_shown"), 100)) for case in cases]
            panel = panel.with_rows(menu(ctx.pid("case", "pick", target, page.number), ctx.t("moderation.pick_case"), choices))
        navigation = pager(ctx.t, page, target=lambda number: ctx.pid("hist", "page", target, number), indicator=ctx.pid("hist", "pages", target))
        return panel.with_rows(navigation)

    async def _history_access(self, ctx: Context, target: str) -> bool:
        moderator = await self.access.has_any(ctx.guild_id, ctx.author_id, (MODERATE, Permissions.MANAGE_MESSAGES), moderator_roles=True)
        if target != ctx.author_id and not moderator:
            await ctx.require(MODERATE, Permissions.MANAGE_MESSAGES, moderator_roles=True)
        return moderator

    async def show_history(self, ctx: Context, target: str, page: int = 1) -> None:
        moderator = await self._history_access(ctx, target)
        await ctx.show(self.history_panel(ctx, target, page, moderator))

    async def history(self, ctx: Context, args: Args) -> None:
        await self.show_history(ctx, args.member("membre") or ctx.author_id, args.integer("page") or 1)

    async def history_page(self, ctx: Context, parts: list[str]) -> None:
        if len(parts) != 2 or not parts[1].lstrip("-").isdigit() or not parts[0].isdigit():
            raise InvalidArgument("errors.stale_button")
        target = parts[0]
        moderator = await self._history_access(ctx, target)
        await ctx.replace(self.history_panel(ctx, target, int(parts[1]), moderator))

    async def _guild_text_channel(self, ctx: Context, channel: str | None) -> str:
        target = channel or ctx.channel_id
        try:
            found = await self.host.bot.cache.channel(target)
        except NotFoundError as error:
            raise InvalidArgument("config.channel_foreign") from error
        if found["guild_id"] != ctx.guild_id:
            raise InvalidArgument("config.channel_foreign")
        if found["kind"] != "text":
            raise InvalidArgument("config.channel_not_text")
        return target

    async def _log_action(self, ctx: Context, action: str, channel: str, extra: list[tuple[str, str]] | None = None) -> None:
        locale = self.sanctions.guild_locale(ctx.guild_id)
        text = self.services.catalog.text
        fields = [Field(text(locale, "menus.channel"), f"<#{channel}>", True), Field(text(locale, "cases.moderator"), f"<@{ctx.author_id}>", True)]
        fields += [Field(text(locale, key), value, True) for key, value in extra or []]
        embed: EmbedBuilder = card(text(locale, f"moderation.log_titles.{action}"), color=tone_color("neutral"), fields=fields, timestamp_ms=int(self.services.clock() * 1000))
        await self.sanctions.log_embed(ctx.guild_id, embed)

    async def clear(self, ctx: Context, args: Args) -> None:
        count = args.integer("nombre") or 0
        author_filter = args.member("membre")
        channel = ctx.channel_id
        await ctx.require_bot(Permissions.MANAGE_MESSAGES | VIEW, channel)
        await ctx.defer(ephemeral=True)
        fetched = await self.host.bot.api.messages(channel, limit=CLEAR_MAX)
        chosen = [entry["id"] for entry in fetched if author_filter is None or entry["author_id"] == author_filter][:count]
        targets = list(chosen)
        reason = audit_reason(ctx.services.catalog.text(self.sanctions.guild_locale(ctx.guild_id), "moderation.clear_reason", moderator=self._name(ctx.guild_id, ctx.author_id)))
        for batch in deletion_batches(targets):
            if len(batch) >= 2:
                await self.host.bot.bulk_delete(channel, batch, reason=reason)
            else:
                await self.host.bot.api.delete_message(channel, batch[0], reason=reason)
        await self._log_action(ctx, "clear", channel, [("moderation.log_count", str(len(chosen)))])
        await ctx.show(success(ctx.t("moderation.cleared_title"), ctx.t("moderation.cleared", count=len(chosen), channel=f"<#{channel}>")))

    async def lock(self, ctx: Context, args: Args) -> None:
        target = await self._guild_text_channel(ctx, args.channel("salon"))
        await ctx.require_bot(Permissions.MANAGE_ROLES | VIEW | SEND, target)
        if self.store.lock_of(target) is not None:
            raise InvalidArgument("lock.already", channel=f"<#{target}>")
        overwrites = await self.host.bot.permission_overwrites(target)
        current = next((entry for entry in overwrites if entry["id"] == ctx.guild_id and entry["type"] == "role"), None)
        allow = 0 if current is None else current["allow"]
        deny = 0 if current is None else current["deny"]
        if deny & SEND:
            raise InvalidArgument("lock.already", channel=f"<#{target}>")
        reason = args.text("raison")
        locale = self.sanctions.guild_locale(ctx.guild_id)
        notice_text = self.services.catalog.text(locale, "lock.notice_reason" if reason else "lock.notice", reason=reason or "")
        notice = await self.services.outbox.send(target, notice_text)
        try:
            await self.host.bot.set_permissions(target, ctx.guild_id, allow=allow & ~SEND, deny=deny | SEND, type="role", reason=audit_reason(reason))
        except Exception:
            await self.host.bot.api.delete_message(target, notice["id"])
            raise
        self.store.save_lock(ChannelLock(target, ctx.guild_id, current is not None, allow, deny, ctx.author_id, self.store.now()))
        await self._log_action(ctx, "lock", target, [("cases.reason", reason or self.services.catalog.text(locale, "cases.no_reason_shown"))])
        await ctx.show(success(ctx.t("moderation.locked_title"), ctx.t("moderation.locked", channel=f"<#{target}>")))

    async def unlock(self, ctx: Context, args: Args) -> None:
        target = await self._guild_text_channel(ctx, args.channel("salon"))
        await ctx.require_bot(Permissions.MANAGE_ROLES | VIEW, target)
        overwrites = await self.host.bot.permission_overwrites(target)
        current = next((entry for entry in overwrites if entry["id"] == ctx.guild_id and entry["type"] == "role"), None)
        allow = 0 if current is None else current["allow"]
        deny = 0 if current is None else current["deny"]
        saved = self.store.lock_of(target)
        if saved is None and not deny & SEND:
            raise InvalidArgument("unlock.not_locked", channel=f"<#{target}>")
        previous_allow = 0 if saved is None else saved.previous_allow & SEND
        previous_deny = 0 if saved is None else saved.previous_deny & SEND
        new_allow = (allow & ~SEND) | previous_allow
        new_deny = (deny & ~SEND) | previous_deny
        reason = audit_reason(args.text("raison"))
        if new_allow == 0 and new_deny == 0 and (saved is None or not saved.had_overwrite):
            await self.host.bot.remove_permissions(target, ctx.guild_id, type="role", reason=reason)
        else:
            await self.host.bot.set_permissions(target, ctx.guild_id, allow=new_allow, deny=new_deny, type="role", reason=reason)
        self.store.remove_lock(target)
        locale = self.sanctions.guild_locale(ctx.guild_id)
        await self.services.outbox.send(target, self.services.catalog.text(locale, "unlock.notice"))
        await self._log_action(ctx, "unlock", target)
        await ctx.show(success(ctx.t("moderation.unlocked_title"), ctx.t("moderation.unlocked", channel=f"<#{target}>")))

    async def slowmode(self, ctx: Context, args: Args) -> None:
        raw = (args.text("duree") or "").strip()
        seconds = 0 if raw.lower() in SLOWMODE_OFF else parse_dur(raw)
        if seconds is None:
            raise InvalidArgument("errors.bad_duration", value=raw)
        if seconds > SLOWMODE_MAX:
            raise InvalidArgument("slowmode.range", maximum=fmt_dur(SLOWMODE_MAX, ctx.locale))
        target = await self._guild_text_channel(ctx, args.channel("salon"))
        await ctx.require_bot(Permissions.MANAGE_CHANNELS)
        await self.host.bot.edit_channel(target, slowmode_secs=seconds, reason=audit_reason(args.text("raison")))
        shown = fmt_dur(seconds, ctx.locale)
        await self._log_action(ctx, "slowmode", target, [("cases.duration", fmt_dur(seconds, self.sanctions.guild_locale(ctx.guild_id)))])
        await ctx.show(success(ctx.t("moderation.slowmode_title"), ctx.t("moderation.slowmode_off" if seconds == 0 else "moderation.slowmode_set", channel=f"<#{target}>", duration=shown)))


def deletion_batches(ids: list[str]) -> list[list[str]]:
    unique = list(dict.fromkeys(ids))
    return [unique[start : start + BULK_MAX] for start in range(0, len(unique), BULK_MAX)]


def setup(host: Host) -> None:
    cog = ModerationCog(host)
    registry = host.registry
    moderate = (MODERATE,)
    member = Param("membre", "member", required=True)
    reason = Param("raison", "text", max_length=500)
    registry.add(Command(("mod", "warn"), cog.warn, (Param("membres", "members", required=True), reason), moderate, True, cooldown=3.0))
    registry.add(Command(("mod", "unwarn"), cog.unwarn, (Param("cas", "integer", required=True, autocomplete=True, min_value=1), reason), moderate, True, completer=cog.complete_warns))
    registry.add(Command(("mod", "clearwarns"), cog.clearwarns, (member, reason), moderate, True, cooldown=5.0))
    registry.add(Command(("mod", "timeout"), cog.timeout, (member, Param("duree", "duration"), reason), moderate, True, bot_permissions=MODERATE))
    registry.add(Command(("mod", "untimeout"), cog.untimeout, (member, reason), moderate, True, bot_permissions=MODERATE))
    registry.add(Command(("mod", "kick"), cog.kick, (member, reason), (Permissions.KICK_MEMBERS,), True, bot_permissions=Permissions.KICK_MEMBERS, cooldown=5.0))
    registry.add(Command(("mod", "ban"), cog.ban, (member, Param("duree", "duration"), reason), (Permissions.BAN_MEMBERS,), True, bot_permissions=Permissions.BAN_MEMBERS, cooldown=5.0))
    registry.add(
        Command(
            ("mod", "unban"),
            cog.unban,
            (Param("membre", "word", required=True, autocomplete=True), reason),
            (Permissions.BAN_MEMBERS,),
            True,
            bot_permissions=Permissions.BAN_MEMBERS,
            cooldown=5.0,
            completer=cog.complete_bans,
        )
    )
    registry.add(Command(("mod", "softban"), cog.softban, (member, reason), (Permissions.BAN_MEMBERS,), True, bot_permissions=Permissions.BAN_MEMBERS, cooldown=5.0))
    registry.add(Command(("mod", "note"), cog.note, (member, Param("texte", "text", required=True, max_length=500)), moderate, True))
    registry.add(Command(("mod", "case"), cog.case, (Param("numero", "integer", required=True, min_value=1),), moderate, True))
    registry.add(Command(("mod", "history"), cog.history, (Param("membre", "member"), Param("page", "integer", min_value=1, max_value=1000))))
    registry.add(Command(("mod", "clear"), cog.clear, (Param("nombre", "integer", required=True, min_value=1, max_value=CLEAR_MAX), Param("membre", "member")), (Permissions.MANAGE_MESSAGES,), True, cooldown=10.0))
    registry.add(Command(("mod", "lock"), cog.lock, (Param("salon", "channel"), reason), (Permissions.MANAGE_CHANNELS,), True, cooldown=10.0))
    registry.add(Command(("mod", "unlock"), cog.unlock, (Param("salon", "channel"), reason), (Permissions.MANAGE_CHANNELS,), True, cooldown=10.0))
    registry.add(Command(("mod", "slowmode"), cog.slowmode, (Param("duree", "word", required=True), Param("salon", "channel"), reason), (Permissions.MANAGE_CHANNELS,), True, cooldown=5.0))
    registry.route("case:show", cog.case_show)
    registry.route("case:pick", cog.case_pick)
    registry.route("case:edit", cog.case_edit, answer="modal")
    registry.route("case:reason", cog.case_reason)
    registry.route("case:delete", cog.case_delete)
    registry.route("case:confirm", cog.case_confirm)
    registry.route("hist:page", cog.history_page)
