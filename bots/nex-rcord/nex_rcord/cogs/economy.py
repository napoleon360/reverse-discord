from __future__ import annotations

from typing import Final

from rcord_bot import ActionRowBuilder, ButtonBuilder, Permissions, TextInputBuilder

from ..core.bank import Bank, coins, post, readable
from ..core.commands import Args, Command, Context, Param
from ..core.economy import (
    AMOUNT_MAX,
    DAY,
    JOB_LEVEL_MAX,
    JOBS,
    LEVEL_BONUS_PCT,
    Job,
    account_age_days,
    known_job,
    parse_amount,
    salary_range,
    works_to_next,
)
from ..core.economy_store import Account, EcoSettings, Entry
from ..core.errors import InvalidArgument, NotFound
from ..core.host import Host
from ..core.levels import group_number
from ..core.parsers import compact_dur, fmt_dur, parse_dur
from ..core.sections import ConfigSection
from ..core.shop_store import STOCK_MAX, Item
from ..ui import (
    CATEGORY_EMOJIS,
    Choice,
    Field,
    Panel,
    back_button,
    button,
    buttons,
    card,
    category_color,
    clip,
    confirm,
    lines,
    menu,
    modal,
    notice,
    pager,
    paginate,
    text_field,
)

NAME = "economy"
MANAGE_GUILD = Permissions.MANAGE_GUILD
EMOJI = CATEGORY_EMOJIS["economy"]
PAGE_SIZE: Final = 10
BOARD_SIZE: Final = 10
ITEMS_PER_MENU: Final = 25
HISTORY_EVERY: Final = 3_600.0
MEDALS: Final = ("\U0001F947", "\U0001F948", "\U0001F949")
ON: Final = chr(0x2705)
OFF: Final = chr(0x26D4)
JAIL: Final = "\U0001F6A8"
ADMIN_PAGES: Final[tuple[str, ...]] = ("resume", "general", "revenus", "virements", "casino", "boutique", "bourse")
PAGE_EMOJIS: Final[dict[str, str]] = {
    "resume": "\U0001F4CB",
    "general": "⚙️",
    "revenus": "\U0001F4BC",
    "virements": "\U0001F4B8",
    "casino": "\U0001F3B0",
    "boutique": "\U0001F6CD️",
    "bourse": "\U0001F4C8",
}
DELAYS: Final = frozenset({"work_cooldown", "crime_cooldown", "rob_cooldown"})
RANGES: Final[dict[str, tuple[int, int]]] = {
    "start_balance": (0, 1_000_000_000),
    "daily_amount": (1, 1_000_000_000),
    "streak_pct": (0, 100),
    "work_pct": (10, 1_000),
    "work_cooldown": (30, 604_800),
    "crime_min": (1, 1_000_000_000),
    "crime_max": (1, 1_000_000_000),
    "crime_fail_pct": (5, 95),
    "crime_cooldown": (30, 604_800),
    "fine_pct": (1, 90),
    "jail_minutes": (0, 1_440),
    "rob_success_pct": (5, 95),
    "rob_max_pct": (1, 90),
    "rob_cooldown": (30, 604_800),
    "pay_tax_pct": (0, 50),
    "pay_limit": (0, AMOUNT_MAX),
    "pay_min_age_days": (0, 365),
    "bet_min": (1, AMOUNT_MAX),
    "bet_max": (1, AMOUNT_MAX),
}
FORMS: Final[dict[str, tuple[str, ...]]] = {
    "general": ("currency", "start_balance"),
    "daily": ("daily_amount", "streak_pct", "work_pct", "work_cooldown"),
    "crime": ("crime_min", "crime_max", "crime_fail_pct", "crime_cooldown", "fine_pct"),
    "rob": ("rob_success_pct", "rob_max_pct", "rob_cooldown", "jail_minutes"),
    "transfer": ("pay_tax_pct", "pay_limit", "pay_min_age_days"),
    "casino": ("bet_min", "bet_max"),
}
FORM_PAGES: Final[dict[str, str]] = {"general": "general", "daily": "revenus", "crime": "revenus", "rob": "revenus", "transfer": "virements", "casino": "casino"}
TOGGLES: Final[dict[str, str]] = {"enabled": "general", "casino_enabled": "casino", "market_enabled": "bourse"}
CURRENCY_MAX: Final = 16
KIND_EMOJIS: Final[dict[str, str]] = {
    "item": "\U0001F4E6",
    "role": "\U0001F3F7️",
    "temp_role": "⏳",
    "xp": "✨",
    "money": "\U0001F4B0",
    "jail": "\U0001F511",
}


def first_int(parts: list[str], default: int = 1) -> int:
    return int(parts[0]) if parts and parts[0].isdigit() else default


def signed(ctx: Context, amount: int, settings: EcoSettings) -> str:
    sign = "+" if amount > 0 else ("-" if amount < 0 else "")
    return f"{sign}{coins(ctx, abs(amount), settings)}"


def job_label(ctx: Context, job: Job) -> str:
    return f"{job.emoji} {ctx.t(f'economy.jobs.{job.key}')}"


class EconomyCog:
    def __init__(self, host: Host) -> None:
        self.host = host
        self.services = host.services
        self.bank: Bank = host.economy()
        self.economy = self.bank.economy
        self.access = host.services.access
        self.guilds = self.access.guilds
        self.clock = host.services.clock
        self.log = host.services.log.getChild("economy")

    def now(self) -> int:
        return int(self.clock())

    async def _require(self, ctx: Context) -> None:
        await ctx.require(MANAGE_GUILD)

    def _state(self, ctx: Context, enabled: bool) -> str:
        return f"{ON} {ctx.t('config.enabled')}" if enabled else f"{OFF} {ctx.t('config.disabled')}"

    def _field(self, ctx: Context, name: str) -> str:
        return "" if ctx.interaction is None else (ctx.interaction.field(name) or "")

    def _picked(self, ctx: Context) -> list[str]:
        return [] if ctx.interaction is None else list(ctx.interaction.values)

    async def human(self, ctx: Context, user_id: str) -> str:
        member = await self.guilds.member(ctx.guild_id, user_id)
        if member is None:
            raise NotFound("economy.member_unknown")
        if member.bot:
            raise InvalidArgument("economy.no_bots")
        return member.name

    def wealth(self, guild_id: str) -> list[tuple[str, int]]:
        worth = self.bank.market.worth(guild_id)
        totals = {account.user_id: account.total for account in self.economy.accounts(guild_id)}
        for user_id, value in worth.items():
            totals[user_id] = totals.get(user_id, 0) + value
        return sorted(totals.items(), key=lambda entry: (-entry[1], entry[0]))

    def rank_of(self, ranking: list[tuple[str, int]], user_id: str) -> int | None:
        return next((index + 1 for index, (user, _) in enumerate(ranking) if user == user_id), None)

    def job_line(self, ctx: Context, account: Account) -> str:
        if account.job is None:
            return ctx.t("economy.job_none_short")
        job = known_job(account.job)
        left = works_to_next(account.job_count)
        progress = ctx.t("economy.job_max") if left is None else ctx.t("economy.job_next", works=left)
        return ctx.t("economy.job_line", job=job_label(ctx, job), level=account.job_level, maximum=JOB_LEVEL_MAX, progress=progress)

    def profile_panel(self, ctx: Context, user_id: str, name: str, note: str | None = None) -> Panel:
        settings = self.bank.require(ctx.guild_id)
        now = self.now()
        account = self.economy.open_account(ctx.guild_id, user_id, now) if user_id == ctx.author_id else self.economy.account(ctx.guild_id, user_id)
        ranking = self.wealth(ctx.guild_id)
        rank = self.rank_of(ranking, user_id)
        stocks = self.bank.market.worth(ctx.guild_id).get(user_id, 0)
        fields = [
            Field(ctx.t("economy.field_wallet"), coins(ctx, account.wallet, settings), True),
            Field(ctx.t("economy.field_bank"), coins(ctx, account.bank, settings), True),
            Field(ctx.t("economy.field_stocks"), coins(ctx, stocks, settings), True),
            Field(ctx.t("economy.field_wealth"), coins(ctx, account.total + stocks, settings), True),
            Field(ctx.t("economy.field_rank"), ctx.t("economy.rank_value", rank=rank, count=len(ranking)) if rank else ctx.t("economy.rank_none"), True),
            Field(ctx.t("economy.field_job"), self.job_line(ctx, account)),
        ]
        if account.jailed_until > now:
            fields.append(Field(f"{JAIL} {ctx.t('economy.field_jail')}", ctx.t("economy.jail_until", time=f"<t:{account.jailed_until}:R>")))
        if user_id == ctx.author_id:
            ready = account.daily_at + DAY
            fields.append(Field(ctx.t("economy.field_daily"), ctx.t("economy.daily_ready") if ready <= now else ctx.t("economy.daily_later", time=f"<t:{ready}:R>"), True))
        embed = card(ctx.t("economy.profile_title", member=name), color=category_color("economy"), fields=fields)
        embeds = [embed] if not note else [notice("success", ctx.t("economy.done"), note), embed]
        if user_id != ctx.author_id:
            return Panel(embeds)
        money_row = buttons(
            button("success", ctx.pid("ecop", "all", "dep"), ctx.t("economy.deposit_all"), disabled=account.wallet == 0),
            button("secondary", ctx.pid("ecop", "form", "dep"), ctx.t("economy.deposit_some"), disabled=account.wallet == 0),
            button("primary", ctx.pid("ecop", "all", "wd"), ctx.t("economy.withdraw_all"), disabled=account.bank == 0),
            button("secondary", ctx.pid("ecop", "form", "wd"), ctx.t("economy.withdraw_some"), disabled=account.bank == 0),
        )
        more = buttons(
            button("secondary", ctx.pid("ecoj", "home"), ctx.t("economy.button_job"), emoji="\U0001F4BC"),
            button("secondary", ctx.pid("ecoh", "page", 1), ctx.t("economy.button_history"), emoji="\U0001F9FE"),
            button("secondary", ctx.pid("ecop", "home"), ctx.t("economy.refresh")),
        )
        return Panel(embeds).with_rows(money_row, more)

    async def slash_profile(self, ctx: Context, args: Args) -> None:
        self.bank.require(ctx.guild_id)
        target = args.member("membre") or ctx.author_id
        name = await self.human(ctx, target)
        await ctx.show(self.profile_panel(ctx, target, name))

    async def route_profile(self, ctx: Context, parts: list[str]) -> None:
        name = await self.human(ctx, ctx.author_id)
        await ctx.replace(self.profile_panel(ctx, ctx.author_id, name))

    def bank_move(self, ctx: Context, action: str, raw: str | None) -> str:
        settings = self.bank.require(ctx.guild_id)
        now = self.now()
        with readable(ctx, settings):
            account = self.economy.open_account(ctx.guild_id, ctx.author_id, now)
            available = account.wallet if action == "dep" else account.bank
            amount = None if raw is None else parse_amount(raw, available)
            if amount == 0:
                raise InvalidArgument("economy.nothing_to_deposit" if action == "dep" else "economy.nothing_to_withdraw")
            if action == "dep":
                moved, _ = self.economy.deposit(ctx.guild_id, ctx.author_id, amount, now)
                return ctx.t("economy.deposited", amount=coins(ctx, moved, settings))
            moved, _ = self.economy.withdraw(ctx.guild_id, ctx.author_id, amount, now)
            return ctx.t("economy.withdrawn", amount=coins(ctx, moved, settings))

    async def route_all(self, ctx: Context, parts: list[str]) -> None:
        action = "wd" if parts and parts[0] == "wd" else "dep"
        note = self.bank_move(ctx, action, None)
        await ctx.replace(self.profile_panel(ctx, ctx.author_id, await self.human(ctx, ctx.author_id), note))

    async def route_form(self, ctx: Context, parts: list[str]) -> None:
        action = "wd" if parts and parts[0] == "wd" else "dep"
        title = ctx.t("economy.deposit_title" if action == "dep" else "economy.withdraw_title")
        field = text_field("montant", ctx.t("economy.amount_label"), placeholder=ctx.t("economy.amount_placeholder"), max_length=20)
        await ctx.modal(modal(ctx.pid("ecop", "save", action), title, field))

    async def route_save(self, ctx: Context, parts: list[str]) -> None:
        action = "wd" if parts and parts[0] == "wd" else "dep"
        note = self.bank_move(ctx, action, self._field(ctx, "montant"))
        await ctx.replace(self.profile_panel(ctx, ctx.author_id, await self.human(ctx, ctx.author_id), note))

    async def slash_deposit(self, ctx: Context, args: Args) -> None:
        await ctx.show(Panel([notice("success", ctx.t("economy.done"), self.bank_move(ctx, "dep", args.text("montant") or "tout"))]))

    async def slash_withdraw(self, ctx: Context, args: Args) -> None:
        await ctx.show(Panel([notice("success", ctx.t("economy.done"), self.bank_move(ctx, "wd", args.text("montant") or "tout"))]))

    async def slash_daily(self, ctx: Context, args: Args) -> None:
        settings = self.bank.require(ctx.guild_id)
        await self.human(ctx, ctx.author_id)
        with readable(ctx, settings):
            daily = self.economy.daily(ctx.guild_id, ctx.author_id, self.now())
        body = lines(
            ctx.t("economy.daily_got", amount=coins(ctx, daily.amount, settings)),
            ctx.t("economy.daily_streak", days=daily.streak, bonus=coins(ctx, daily.bonus, settings)) if daily.bonus else None,
            ctx.t("economy.daily_next"),
        )
        embed = card(f"\U0001F381 {ctx.t('economy.daily_title')}", color=category_color("economy"), description=body, fields=[Field(ctx.t("economy.field_wallet"), coins(ctx, daily.account.wallet, settings), True)])
        await post(ctx, Panel([embed]))

    async def slash_work(self, ctx: Context, args: Args) -> None:
        settings = self.bank.require(ctx.guild_id)
        await self.human(ctx, ctx.author_id)
        with readable(ctx, settings):
            work = self.economy.work(ctx.guild_id, ctx.author_id, self.now(), self.host.randomness)
        job = known_job(work.outcome.job)
        outcome = work.outcome
        event = None
        if outcome.event != "normal":
            event = ctx.t(f"economy.events.{outcome.event}", amount=coins(ctx, abs(outcome.extra), settings))
        promotion = ctx.t("economy.promoted", level=work.account.job_level, bonus=LEVEL_BONUS_PCT * (work.account.job_level - 1)) if work.promoted else None
        body = lines(ctx.t("economy.work_paid", job=job_label(ctx, job), amount=coins(ctx, work.paid, settings)), event, promotion)
        fields = [Field(ctx.t("economy.field_job"), self.job_line(ctx, work.account)), Field(ctx.t("economy.field_wallet"), coins(ctx, work.account.wallet, settings), True)]
        embed = card(f"\U0001F4BC {ctx.t('economy.work_title')}", color=category_color("economy"), description=body, fields=fields, footer=ctx.t("economy.work_footer", time=fmt_dur(settings.work_cooldown, ctx.locale)))
        await post(ctx, Panel([embed]))

    async def slash_crime(self, ctx: Context, args: Args) -> None:
        settings = self.bank.require(ctx.guild_id)
        await self.human(ctx, ctx.author_id)
        with readable(ctx, settings):
            crime = self.economy.crime(ctx.guild_id, ctx.author_id, self.now(), self.host.randomness)
        if crime.success:
            body = ctx.t("economy.crime_won", amount=coins(ctx, crime.amount, settings))
        else:
            body = lines(ctx.t("economy.crime_lost", amount=coins(ctx, crime.amount, settings)), self.jail_line(ctx, settings))
        embed = card(f"\U0001F977 {ctx.t('economy.crime_title')}", color=category_color("economy"), description=body, fields=[Field(ctx.t("economy.field_wallet"), coins(ctx, crime.account.wallet, settings), True)])
        await post(ctx, Panel([embed]))

    def jail_line(self, ctx: Context, settings: EcoSettings) -> str | None:
        if not settings.jail_minutes:
            return None
        return f"{JAIL} " + ctx.t("economy.jailed_for", time=fmt_dur(settings.jail_minutes * 60, ctx.locale))

    async def slash_rob(self, ctx: Context, args: Args) -> None:
        settings = self.bank.require(ctx.guild_id)
        victim = args.member("membre") or ""
        if victim == ctx.author_id:
            raise InvalidArgument("economy.rob_self")
        await self.human(ctx, ctx.author_id)
        await self.human(ctx, victim)
        with readable(ctx, settings):
            robbery = self.economy.rob(ctx.guild_id, ctx.author_id, victim, self.now(), self.host.randomness)
        if robbery.success:
            body = ctx.t("economy.rob_won", amount=coins(ctx, robbery.amount, settings), member=f"<@{victim}>")
        else:
            body = lines(ctx.t("economy.rob_lost", amount=coins(ctx, robbery.amount, settings), member=f"<@{victim}>"), self.jail_line(ctx, settings))
        embed = card(f"\U0001F575️ {ctx.t('economy.rob_title')}", color=category_color("economy"), description=body, fields=[Field(ctx.t("economy.field_wallet"), coins(ctx, robbery.account.wallet, settings), True)])
        await post(ctx, Panel([embed]))

    async def slash_pay(self, ctx: Context, args: Args) -> None:
        settings = self.bank.require(ctx.guild_id)
        recipient = args.member("membre") or ""
        if recipient == ctx.author_id:
            raise InvalidArgument("economy.pay_self")
        await self.human(ctx, ctx.author_id)
        await self.human(ctx, recipient)
        now = self.now()
        if settings.pay_min_age_days and not await ctx.is_admin():
            age = account_age_days(ctx.author_id, now)
            if age is not None and age < settings.pay_min_age_days:
                raise InvalidArgument("economy.pay_too_young", days=settings.pay_min_age_days)
        with readable(ctx, settings):
            account = self.economy.open_account(ctx.guild_id, ctx.author_id, now)
            amount = parse_amount(args.text("montant") or "", account.wallet)
            payment = self.economy.pay(ctx.guild_id, ctx.author_id, recipient, amount, now)
        body = lines(
            ctx.t("economy.paid", amount=coins(ctx, payment.received, settings), member=f"<@{recipient}>"),
            ctx.t("economy.paid_tax", tax=coins(ctx, payment.tax, settings), percent=settings.pay_tax_pct) if payment.tax else None,
        )
        embed = card(f"\U0001F4B8 {ctx.t('economy.pay_title')}", color=category_color("economy"), description=body, fields=[Field(ctx.t("economy.field_wallet"), coins(ctx, payment.sender.wallet, settings), True)])
        await post(ctx, Panel([embed]))

    def entry_line(self, ctx: Context, entry: Entry, settings: EcoSettings) -> str:
        other = f" · <@{entry.other_id}>" if entry.other_id else ""
        return f"`{signed(ctx, entry.amount, settings)}` {ctx.t(f'economy.kinds.{entry.kind}')}{other} · <t:{entry.created_at}:R>"

    def history_panel(self, ctx: Context, wanted: int) -> Panel:
        settings = self.bank.require(ctx.guild_id)
        _, total = self.economy.history(ctx.guild_id, ctx.author_id, 0, 1)
        page = paginate(total, wanted, PAGE_SIZE)
        entries, _ = self.economy.history(ctx.guild_id, ctx.author_id, page.offset, PAGE_SIZE)
        body = "\n".join(self.entry_line(ctx, entry, settings) for entry in entries) or ctx.t("economy.history_empty")
        embed = card(f"\U0001F9FE {ctx.t('economy.history_title')}", color=category_color("economy"), description=body, footer=ctx.t("economy.history_footer", count=total))
        row = pager(ctx.t, page, target=lambda number: ctx.pid("ecoh", "page", number), indicator=ctx.pid("ecoh", "at", page.number))
        return Panel([embed]).with_rows(row)

    async def slash_history(self, ctx: Context, args: Args) -> None:
        await ctx.show(self.history_panel(ctx, args.integer("page") or 1))

    async def route_history(self, ctx: Context, parts: list[str]) -> None:
        await ctx.replace(self.history_panel(ctx, first_int(parts)))

    def board_panel(self, ctx: Context, wanted: int) -> Panel:
        settings = self.bank.require(ctx.guild_id)
        ranking = self.wealth(ctx.guild_id)
        page = paginate(len(ranking), wanted, BOARD_SIZE)
        rows: list[str] = []
        for index, (user_id, value) in enumerate(ranking[page.offset : page.offset + page.size], start=page.offset + 1):
            badge = MEDALS[index - 1] if index <= len(MEDALS) else f"`#{index}`"
            rows.append(f"{badge} <@{user_id}> · **{coins(ctx, value, settings)}**")
        mine = self.rank_of(ranking, ctx.author_id)
        footer = ctx.t("economy.board_you", rank=mine, count=len(ranking)) if mine else ctx.t("economy.rank_none")
        embed = card(f"\U0001F3C6 {ctx.t('economy.board_title')}", color=category_color("economy"), description="\n".join(rows) or ctx.t("economy.board_empty"), footer=footer)
        row = pager(ctx.t, page, target=lambda number: ctx.pid("ecob", "page", number), indicator=ctx.pid("ecob", "at", page.number))
        return Panel([embed]).with_rows(row)

    async def slash_board(self, ctx: Context, args: Args) -> None:
        await ctx.show(self.board_panel(ctx, args.integer("page") or 1))

    async def route_board(self, ctx: Context, parts: list[str]) -> None:
        await ctx.replace(self.board_panel(ctx, first_int(parts)))

    def job_home(self, ctx: Context, note: str | None = None) -> Panel:
        settings = self.bank.require(ctx.guild_id)
        account = self.economy.open_account(ctx.guild_id, ctx.author_id, self.now())
        choices: list[Choice] = []
        for job in JOBS:
            low, high = salary_range(job, 1, settings.work_pct)
            choices.append(
                Choice(
                    ctx.t(f"economy.jobs.{job.key}"),
                    job.key,
                    description=ctx.t("economy.job_choice", low=group_number(low, ctx.locale), high=group_number(high, ctx.locale)),
                    emoji=job.emoji,
                    default=job.key == account.job,
                )
            )
        embed = card(f"\U0001F4BC {ctx.t('economy.jobs_title')}", color=category_color("economy"), description=ctx.t("economy.jobs_intro", works=10, bonus=LEVEL_BONUS_PCT, maximum=JOB_LEVEL_MAX), fields=[Field(ctx.t("economy.field_job"), self.job_line(ctx, account))])
        embeds = [embed] if not note else [notice("success", ctx.t("economy.done"), note), embed]
        return Panel(embeds, [menu(ctx.pid("ecoj", "pick"), ctx.t("economy.job_pick"), choices)])

    async def slash_job(self, ctx: Context, args: Args) -> None:
        await self.human(ctx, ctx.author_id)
        await ctx.show(self.job_home(ctx))

    async def route_job_home(self, ctx: Context, parts: list[str]) -> None:
        await ctx.replace(self.job_home(ctx))

    async def route_job_pick(self, ctx: Context, parts: list[str]) -> None:
        picked = self._picked(ctx)
        settings = self.bank.require(ctx.guild_id)
        job = known_job(picked[0] if picked else "")
        account = self.economy.open_account(ctx.guild_id, ctx.author_id, self.now())
        low, high = salary_range(job, 1, settings.work_pct)
        top_low, top_high = salary_range(job, JOB_LEVEL_MAX, settings.work_pct)
        fields = [
            Field(ctx.t("economy.preview_start"), f"{coins(ctx, low, settings)} – {coins(ctx, high, settings)}", True),
            Field(ctx.t("economy.preview_top", level=JOB_LEVEL_MAX), f"{coins(ctx, top_low, settings)} – {coins(ctx, top_high, settings)}", True),
        ]
        warning = None
        if account.job is not None and account.job != job.key and account.job_count > 0:
            warning = ctx.t("economy.preview_reset", job=job_label(ctx, known_job(account.job)), level=account.job_level)
        description = lines(ctx.t(f"economy.job_blurb.{job.key}"), warning)
        embed = card(job_label(ctx, job), color=category_color("economy"), description=description, fields=fields)
        same = account.job == job.key
        row = buttons(
            button("success", ctx.pid("ecoj", "take", job.key), ctx.t("economy.job_current" if same else "economy.job_take"), disabled=same),
            back_button(ctx.t, ctx.pid("ecoj", "home")),
        )
        await ctx.replace(Panel([embed]).with_rows(row))

    async def route_job_take(self, ctx: Context, parts: list[str]) -> None:
        job = known_job(parts[0] if parts else "")
        self.bank.require(ctx.guild_id)
        self.economy.choose_job(ctx.guild_id, ctx.author_id, job.key, self.now())
        await ctx.replace(self.job_home(ctx, ctx.t("economy.job_taken", job=job_label(ctx, job))))

    def setting_value(self, ctx: Context, settings: EcoSettings, column: str) -> str:
        value = getattr(settings, column)
        if isinstance(value, bool):
            return self._state(ctx, value)
        if column in DELAYS and isinstance(value, int):
            return fmt_dur(value, ctx.locale)
        if column.endswith("_pct") and isinstance(value, int):
            return f"{value} %"
        if column in {"start_balance", "daily_amount", "crime_min", "crime_max", "pay_limit", "bet_min", "bet_max"} and isinstance(value, int):
            return ctx.t("economy.unlimited") if column == "pay_limit" and value == 0 else coins(ctx, value, settings)
        return str(value)

    def setting_fields(self, ctx: Context, settings: EcoSettings, columns: tuple[str, ...]) -> list[Field]:
        return [Field(ctx.t(f"economy.fields.{column}"), self.setting_value(ctx, settings, column), True) for column in columns]

    def nav(self, ctx: Context, current: str) -> ActionRowBuilder:
        choices = [Choice(ctx.t(f"economy.pages.{page}"), page, emoji=PAGE_EMOJIS[page], default=page == current) for page in ADMIN_PAGES]
        return menu(ctx.pid("ecoa", "nav"), ctx.t("economy.pick_page"), choices)

    def summary(self, ctx: Context) -> str:
        settings = self.economy.settings(ctx.guild_id)
        if not settings.enabled:
            return ctx.t("config.disabled")
        items = len(self.bank.shop.items(ctx.guild_id))
        return ctx.t("economy.summary", currency=settings.currency, items=items, casino=ctx.t("config.enabled" if settings.casino_enabled else "config.disabled"))

    async def admin_panel(self, ctx: Context, page: str, note: str | None = None, shop_page: int = 1) -> Panel:
        settings = self.economy.settings(ctx.guild_id)
        color = category_color("economy")
        title = f"{PAGE_EMOJIS[page]} {ctx.t('economy.admin_title')} · {ctx.t(f'economy.pages.{page}')}"
        rows: list[ButtonBuilder | None] = []
        extra: ActionRowBuilder | None = None
        if page == "resume":
            fields = [
                Field(ctx.t("economy.pages.general"), lines(self._state(ctx, settings.enabled), ctx.t("economy.summary_currency", currency=settings.currency)), True),
                Field(ctx.t("economy.pages.revenus"), ctx.t("economy.summary_income", daily=coins(ctx, settings.daily_amount, settings), work=fmt_dur(settings.work_cooldown, ctx.locale)), True),
                Field(ctx.t("economy.pages.virements"), ctx.t("economy.summary_transfer", tax=settings.pay_tax_pct, limit=self.setting_value(ctx, settings, "pay_limit")), True),
                Field(ctx.t("economy.pages.casino"), lines(self._state(ctx, settings.casino_enabled), f"{coins(ctx, settings.bet_min, settings)} – {coins(ctx, settings.bet_max, settings)}"), True),
                Field(ctx.t("economy.pages.boutique"), ctx.t("economy.summary_shop", count=len(self.bank.shop.items(ctx.guild_id, enabled_only=False))), True),
                Field(ctx.t("economy.pages.bourse"), self._state(ctx, settings.market_enabled), True),
            ]
            embed = card(title, color=color, description=ctx.t("economy.admin_intro"), fields=fields)
            if not settings.enabled:
                rows.append(button("success", ctx.pid("ecoa", "toggle", "enabled"), ctx.t("economy.enable")))
        elif page == "general":
            fields = [Field(ctx.t("economy.fields.enabled"), self._state(ctx, settings.enabled), True), *self.setting_fields(ctx, settings, FORMS["general"])]
            embed = card(title, color=color, description=ctx.t("economy.general_intro"), fields=fields)
            rows.append(button("danger" if settings.enabled else "success", ctx.pid("ecoa", "toggle", "enabled"), ctx.t("economy.disable" if settings.enabled else "economy.enable")))
            rows.append(button("secondary", ctx.pid("ecoa", "form", "general"), ctx.t("economy.edit")))
        elif page == "revenus":
            fields = self.setting_fields(ctx, settings, FORMS["daily"] + FORMS["crime"] + FORMS["rob"])
            embed = card(title, color=color, description=ctx.t("economy.income_intro"), fields=fields)
            rows.append(button("secondary", ctx.pid("ecoa", "form", "daily"), ctx.t("economy.forms.daily")))
            rows.append(button("secondary", ctx.pid("ecoa", "form", "crime"), ctx.t("economy.forms.crime")))
            rows.append(button("secondary", ctx.pid("ecoa", "form", "rob"), ctx.t("economy.forms.rob")))
        elif page == "virements":
            embed = card(title, color=color, description=ctx.t("economy.transfer_intro"), fields=self.setting_fields(ctx, settings, FORMS["transfer"]))
            rows.append(button("secondary", ctx.pid("ecoa", "form", "transfer"), ctx.t("economy.edit")))
        elif page == "casino":
            fields = [Field(ctx.t("economy.fields.casino_enabled"), self._state(ctx, settings.casino_enabled), True), *self.setting_fields(ctx, settings, FORMS["casino"])]
            embed = card(title, color=color, description=ctx.t("economy.casino_intro"), fields=fields)
            rows.append(button("danger" if settings.casino_enabled else "success", ctx.pid("ecoa", "toggle", "casino_enabled"), ctx.t("economy.disable" if settings.casino_enabled else "economy.enable")))
            rows.append(button("secondary", ctx.pid("ecoa", "form", "casino"), ctx.t("economy.edit")))
        elif page == "boutique":
            items = self.bank.shop.items(ctx.guild_id, enabled_only=False)
            listing = paginate(len(items), shop_page, ITEMS_PER_MENU)
            shown = items[listing.offset : listing.offset + listing.size]
            body = "\n".join(self.item_line(ctx, item, settings) for item in shown) or ctx.t("economy.shop_admin_empty")
            embed = card(title, color=color, description=lines(ctx.t("economy.shop_admin_intro"), "", body))
            if shown:
                choices = [Choice(clip(f"#{item.number} {item.name}", 100), str(item.number), emoji=KIND_EMOJIS[item.kind]) for item in shown]
                extra = menu(ctx.pid("ecoa", "item"), ctx.t("economy.pick_item"), choices)
            if listing.count > 1:
                rows.append(button("secondary", ctx.pid("ecoa", "shop", listing.number - 1), ctx.t("kit.previous"), disabled=listing.first))
                rows.append(button("secondary", ctx.pid("ecoa", "shop", listing.number + 1), ctx.t("kit.next"), disabled=listing.last))
        else:
            event = ctx.t(f"market.events.{settings.market_event}") if settings.market_event else ctx.t("economy.market_no_event")
            fields = [
                Field(ctx.t("economy.fields.market_enabled"), self._state(ctx, settings.market_enabled), True),
                Field(ctx.t("economy.market_last_event"), event, True),
                Field(ctx.t("economy.market_next"), f"<t:{settings.market_tick_at + 1_800}:R>" if self.bank.market.ready(ctx.guild_id) else ctx.t("economy.market_waiting"), True),
            ]
            embed = card(title, color=color, description=ctx.t("economy.market_intro"), fields=fields)
            rows.append(button("danger" if settings.market_enabled else "success", ctx.pid("ecoa", "toggle", "market_enabled"), ctx.t("economy.disable" if settings.market_enabled else "economy.enable")))
        embeds = [embed] if not note else [notice("success", ctx.t("config.saved"), note), embed]
        rows.append(back_button(ctx.t, ctx.pid("cfg", "home"), ctx.t("economy.back_config")))
        return Panel(embeds).with_rows(self.nav(ctx, page), extra, buttons(*rows))

    def item_line(self, ctx: Context, item: Item, settings: EcoSettings) -> str:
        stock = ctx.t("shop.stock_unlimited") if item.stock is None else ctx.t("shop.stock_left", count=item.stock)
        state = "" if item.enabled else f" · {OFF}"
        return f"{KIND_EMOJIS[item.kind]} `#{item.number}` **{item.name}** · {coins(ctx, item.price, settings)} · {stock}{state}"

    async def section_panel(self, ctx: Context, note: str | None = None) -> Panel:
        return await self.admin_panel(ctx, "resume", note)

    async def slash_admin(self, ctx: Context, args: Args) -> None:
        await ctx.show(await self.admin_panel(ctx, "resume"))

    async def route_nav(self, ctx: Context, parts: list[str]) -> None:
        await self._require(ctx)
        picked = self._picked(ctx)
        page = picked[0] if picked and picked[0] in ADMIN_PAGES else "resume"
        await ctx.replace(await self.admin_panel(ctx, page))

    async def route_toggle(self, ctx: Context, parts: list[str]) -> None:
        await self._require(ctx)
        column = parts[0] if parts and parts[0] in TOGGLES else "enabled"
        current = bool(getattr(self.economy.settings(ctx.guild_id), column))
        self.economy.update(ctx.guild_id, **{column: not current})
        note = ctx.t(f"economy.toggled.{column}_{'off' if current else 'on'}")
        await ctx.replace(await self.admin_panel(ctx, TOGGLES[column], note))

    async def route_admin_form(self, ctx: Context, parts: list[str]) -> None:
        await self._require(ctx)
        form = parts[0] if parts and parts[0] in FORMS else "general"
        settings = self.economy.settings(ctx.guild_id)
        fields: list[TextInputBuilder] = []
        for column in FORMS[form]:
            value = getattr(settings, column)
            shown = compact_dur(value) if column in DELAYS and isinstance(value, int) else str(value)
            placeholder = None if column == "currency" else ctx.t("economy.range_hint", low=group_number(RANGES[column][0], ctx.locale), high=group_number(RANGES[column][1], ctx.locale))
            if column in DELAYS:
                placeholder = ctx.t("economy.delay_hint")
            fields.append(text_field(column, ctx.t(f"economy.fields.{column}"), placeholder=placeholder, max_length=CURRENCY_MAX if column == "currency" else 20, value=shown))
        await ctx.modal(modal(ctx.pid("ecoa", "save", form), ctx.t(f"economy.forms.{form}"), *fields))

    def read_setting(self, ctx: Context, column: str, raw: str) -> object:
        text = raw.strip()
        if column == "currency":
            if not 1 <= len(text) <= CURRENCY_MAX:
                raise InvalidArgument("economy.currency_invalid", maximum=CURRENCY_MAX)
            return text
        low, high = RANGES[column]
        value = parse_dur(text) if column in DELAYS else (int(text.replace(" ", "")) if text.replace(" ", "").isdigit() else None)
        if value is None or not low <= value <= high:
            shown_low = fmt_dur(low, ctx.locale) if column in DELAYS else group_number(low, ctx.locale)
            shown_high = fmt_dur(high, ctx.locale) if column in DELAYS else group_number(high, ctx.locale)
            raise InvalidArgument("economy.setting_range", name=ctx.t(f"economy.fields.{column}"), low=shown_low, high=shown_high)
        return value

    async def route_admin_save(self, ctx: Context, parts: list[str]) -> None:
        await self._require(ctx)
        form = parts[0] if parts and parts[0] in FORMS else "general"
        values = {column: self.read_setting(ctx, column, self._field(ctx, column)) for column in FORMS[form]}
        settings = self.economy.settings(ctx.guild_id)
        for low, high in (("crime_min", "crime_max"), ("bet_min", "bet_max")):
            first = values.get(low, getattr(settings, low))
            second = values.get(high, getattr(settings, high))
            if isinstance(first, int) and isinstance(second, int) and first > second:
                raise InvalidArgument("economy.range_order", low=ctx.t(f"economy.fields.{low}"), high=ctx.t(f"economy.fields.{high}"))
        self.economy.update(ctx.guild_id, **values)
        await ctx.replace(await self.admin_panel(ctx, FORM_PAGES[form], ctx.t("economy.settings_saved")))

    async def route_shop_page(self, ctx: Context, parts: list[str]) -> None:
        await self._require(ctx)
        await ctx.replace(await self.admin_panel(ctx, "boutique", shop_page=first_int(parts)))

    def item_panel(self, ctx: Context, item: Item, note: str | None = None) -> Panel:
        settings = self.economy.settings(ctx.guild_id)
        fields = [
            Field(ctx.t("shop.field_kind"), f"{KIND_EMOJIS[item.kind]} {ctx.t(f'shop.kinds.{item.kind}')}", True),
            Field(ctx.t("shop.field_price"), coins(ctx, item.price, settings), True),
            Field(ctx.t("shop.field_stock"), ctx.t("shop.stock_unlimited") if item.stock is None else group_number(item.stock, ctx.locale), True),
            Field(ctx.t("shop.field_category"), item.category, True),
            Field(ctx.t("shop.field_sold"), group_number(item.sold, ctx.locale), True),
            Field(ctx.t("shop.field_state"), self._state(ctx, item.enabled), True),
        ]
        if item.role_id:
            fields.append(Field(ctx.t("shop.field_role"), f"<@&{item.role_id}>", True))
        if item.duration_secs:
            fields.append(Field(ctx.t("shop.field_duration"), fmt_dur(item.duration_secs, ctx.locale), True))
        if item.value_min is not None and item.value_max is not None:
            fields.append(Field(ctx.t("shop.field_value"), f"{group_number(item.value_min, ctx.locale)} – {group_number(item.value_max, ctx.locale)}", True))
        embed = card(f"`#{item.number}` {item.name}", color=category_color("economy"), description=item.description, fields=fields)
        row = buttons(
            button("danger" if item.enabled else "success", ctx.pid("ecoa", "itemtoggle", item.number), ctx.t("shop.item_disable" if item.enabled else "shop.item_enable")),
            button("secondary", ctx.pid("ecoa", "itemform", item.number), ctx.t("shop.item_edit")),
            button("danger", ctx.pid("ecoa", "itemdel", item.number), ctx.t("shop.item_delete")),
            back_button(ctx.t, ctx.pid("ecoa", "shop", 1)),
        )
        embeds = [embed] if not note else [notice("success", ctx.t("config.saved"), note), embed]
        return Panel(embeds).with_rows(row)

    def owned_item(self, ctx: Context, parts: list[str]) -> Item:
        item = self.bank.shop.item(ctx.guild_id, first_int(parts, 0))
        if item is None:
            raise InvalidArgument("shop.item_unknown", item=f"#{first_int(parts, 0)}")
        return item

    async def route_item(self, ctx: Context, parts: list[str]) -> None:
        await self._require(ctx)
        picked = self._picked(ctx)
        await ctx.replace(self.item_panel(ctx, self.owned_item(ctx, picked[:1])))

    async def route_item_toggle(self, ctx: Context, parts: list[str]) -> None:
        await self._require(ctx)
        item = self.owned_item(ctx, parts)
        changed = self.bank.shop.set_enabled(ctx.guild_id, item.number, not item.enabled, self.now())
        await ctx.replace(self.item_panel(ctx, changed, ctx.t("shop.item_enabled" if changed.enabled else "shop.item_disabled")))

    async def route_item_form(self, ctx: Context, parts: list[str]) -> None:
        await self._require(ctx)
        item = self.owned_item(ctx, parts)
        fields = (
            text_field("prix", ctx.t("shop.field_price"), max_length=16, value=str(item.price)),
            text_field("stock", ctx.t("shop.field_stock"), placeholder=ctx.t("shop.stock_hint"), max_length=8, value="" if item.stock is None else str(item.stock), required=False),
        )
        await ctx.modal(modal(ctx.pid("ecoa", "itemsave", item.number), ctx.t("shop.item_edit_title"), *fields))

    async def route_item_save(self, ctx: Context, parts: list[str]) -> None:
        await self._require(ctx)
        item = self.owned_item(ctx, parts)
        price_text = self._field(ctx, "prix").strip().replace(" ", "")
        stock_text = self._field(ctx, "stock").strip().replace(" ", "")
        if not price_text.isdigit() or not 1 <= int(price_text) <= AMOUNT_MAX:
            raise InvalidArgument("shop.price_invalid", maximum=group_number(AMOUNT_MAX, ctx.locale))
        if stock_text and (not stock_text.isdigit() or int(stock_text) > STOCK_MAX):
            raise InvalidArgument("shop.stock_invalid", maximum=group_number(STOCK_MAX, ctx.locale))
        now = self.now()
        with self.bank.economy.db.transaction():
            self.bank.shop.reprice(ctx.guild_id, item.number, int(price_text), now)
            changed = self.bank.shop.restock(ctx.guild_id, item.number, int(stock_text) if stock_text else None, now)
        await ctx.replace(self.item_panel(ctx, changed, ctx.t("shop.item_saved")))

    async def route_item_delete(self, ctx: Context, parts: list[str]) -> None:
        await self._require(ctx)
        item = self.owned_item(ctx, parts)
        panel = confirm(
            ctx.t,
            ctx.t("shop.delete_title", item=item.name),
            ctx.t("shop.delete_consequence"),
            confirm_id=ctx.pid("ecoa", "itemdrop", item.number),
            cancel_id=ctx.pid("ecoa", "itemview", item.number),
            confirm_label=ctx.t("shop.item_delete"),
        )
        await ctx.replace(panel)

    async def route_item_view(self, ctx: Context, parts: list[str]) -> None:
        await self._require(ctx)
        await ctx.replace(self.item_panel(ctx, self.owned_item(ctx, parts)))

    async def route_item_drop(self, ctx: Context, parts: list[str]) -> None:
        await self._require(ctx)
        item = self.owned_item(ctx, parts)
        self.bank.shop.remove(ctx.guild_id, item.number)
        await ctx.replace(await self.admin_panel(ctx, "boutique", ctx.t("shop.item_deleted", item=item.name)))

    async def prune(self) -> None:
        removed = self.economy.prune_history(self.now())
        if removed:
            self.log.info("removed %s old economy transactions", removed)


def setup(host: Host) -> None:
    cog = EconomyCog(host)
    registry = host.registry
    member = Param("membre", "member", required=True)
    amount = Param("montant", "text", required=True, max_length=20)
    page = Param("page", "integer", min_value=1, max_value=10_000)
    registry.add(Command(("eco", "profil"), cog.slash_profile, (Param("membre", "member"),), cooldown=3.0))
    registry.add(Command(("eco", "daily"), cog.slash_daily, cooldown=5.0))
    registry.add(Command(("eco", "work"), cog.slash_work, cooldown=5.0))
    registry.add(Command(("eco", "metier"), cog.slash_job, cooldown=3.0))
    registry.add(Command(("eco", "crime"), cog.slash_crime, cooldown=5.0))
    registry.add(Command(("eco", "rob"), cog.slash_rob, (member,), cooldown=5.0))
    registry.add(Command(("eco", "pay"), cog.slash_pay, (member, amount), cooldown=5.0))
    registry.add(Command(("eco", "deposer"), cog.slash_deposit, (Param("montant", "text", max_length=20),), cooldown=3.0))
    registry.add(Command(("eco", "retirer"), cog.slash_withdraw, (Param("montant", "text", max_length=20),), cooldown=3.0))
    registry.add(Command(("eco", "historique"), cog.slash_history, (page,), cooldown=3.0))
    registry.add(Command(("eco", "classement"), cog.slash_board, (page,), cooldown=5.0))
    registry.add(Command(("eco", "admin"), cog.slash_admin, permissions=(MANAGE_GUILD,), cooldown=3.0))
    registry.route("ecop:home", cog.route_profile)
    registry.route("ecop:all", cog.route_all)
    registry.route("ecop:form", cog.route_form, answer="modal")
    registry.route("ecop:save", cog.route_save)
    registry.route("ecoh:page", cog.route_history)
    registry.route("ecob:page", cog.route_board)
    registry.route("ecoj:home", cog.route_job_home)
    registry.route("ecoj:pick", cog.route_job_pick)
    registry.route("ecoj:take", cog.route_job_take)
    registry.route("ecoa:nav", cog.route_nav)
    registry.route("ecoa:toggle", cog.route_toggle)
    registry.route("ecoa:form", cog.route_admin_form, answer="modal")
    registry.route("ecoa:save", cog.route_admin_save)
    registry.route("ecoa:shop", cog.route_shop_page)
    registry.route("ecoa:item", cog.route_item)
    registry.route("ecoa:itemview", cog.route_item_view)
    registry.route("ecoa:itemtoggle", cog.route_item_toggle)
    registry.route("ecoa:itemform", cog.route_item_form, answer="modal")
    registry.route("ecoa:itemsave", cog.route_item_save)
    registry.route("ecoa:itemdel", cog.route_item_delete)
    registry.route("ecoa:itemdrop", cog.route_item_drop)
    host.events.every("economy history", HISTORY_EVERY, cog.prune)
    host.sections.add(ConfigSection("economie", EMOJI, "economy", cog.section_panel, cog.summary))
