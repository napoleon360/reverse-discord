from __future__ import annotations

from collections.abc import Callable
from dataclasses import dataclass
from typing import Final

from rcord_bot import ActionRowBuilder, EmbedBuilder, Permissions, RcordApiError, TextInputBuilder

from ..core.bank import Bank, readable
from ..core.casino import (
    COIN_SIDES,
    HORSES,
    NUMBER_PAYOUT,
    RACE_PAYOUT,
    ROULETTE_BETS,
    SLOT_SYMBOLS,
    Blackjack,
    Race,
    coin_flip,
    hand_value,
    parse_roulette_bet,
    plan_race,
    race_track,
    roulette_color,
    roulette_multiplier,
    roulette_spin,
    slot_multiplier,
    slot_spin,
)
from ..core.casino_store import CasinoStore, Game, Result, Stale, Stats
from ..core.commands import Args, Command, Context, Param
from ..core.economy import AMOUNT_MAX, money, parse_amount
from ..core.economy_store import EcoSettings
from ..core.errors import InvalidArgument, NotFound
from ..core.host import Host
from ..core.levels import group_number
from ..core.mentions import AllowedMentions
from ..ui import (
    CATEGORY_EMOJIS,
    Field,
    Panel,
    back_button,
    button,
    buttons,
    card,
    category_color,
    lines,
    modal,
    public_id,
    text_field,
)

NAME = "casino"
PUBLIC_PERMISSIONS = Permissions.VIEW_CHANNEL | Permissions.SEND_MESSAGES
EMOJI = CATEGORY_EMOJIS["casino"]
BLACKJACK_SECONDS: Final = 300
ROULETTE_SECONDS: Final = 120
DUEL_SECONDS: Final = 120
RACE_SECONDS: Final = 90
RACE_DELAY_MIN: Final = 1.2
RACE_DELAY_MAX: Final = 1.5
RACES_MAX: Final = 2
SWEEP_EVERY: Final = 10.0
SWEEP_BUDGET: Final = 20
HIDDEN: Final = "\U0001F0A0"
GAMES: Final[tuple[str, ...]] = ("blackjack", "roulette", "machine", "pile-ou-face", "course")
GAME_EMOJIS: Final[dict[str, str]] = {"blackjack": "\U0001F0CF", "roulette": "\U0001F3A1", "machine": "\U0001F3B0", "pile-ou-face": "\U0001FA99", "course": "\U0001F3C7"}
COLOR_EMOJIS: Final[dict[str, str]] = {"rouge": "\U0001F534", "noir": "⚫", "vert": "\U0001F7E2"}
ROULETTE_BUTTONS: Final[tuple[tuple[str, str], ...]] = (("rouge", "danger"), ("noir", "secondary"), ("pair", "primary"), ("impair", "primary"), ("manque", "secondary"), ("passe", "secondary"))


@dataclass(frozen=True)
class Voice:
    t: Callable[..., str]
    locale: str


def cards_text(cards: list[str]) -> str:
    return " ".join(f"`{card}`" for card in cards)


def parse_stake(raw: str, wallet: int, highest: int) -> int:
    try:
        stake = parse_amount(raw, min(max(0, wallet), highest))
    except InvalidArgument as error:
        raise InvalidArgument("casino.stake_invalid") from error
    if stake < 1:
        raise InvalidArgument("casino.stake_invalid")
    return stake


class CasinoCog:
    def __init__(self, host: Host) -> None:
        self.host = host
        self.services = host.services
        self.bank: Bank = host.economy()
        self.casino: CasinoStore = self.bank.casino
        self.outbox = host.services.outbox
        self.clock = host.services.clock
        self.log = host.services.log.getChild("casino")
        self.racing: set[str] = set()

    def now(self) -> int:
        return int(self.clock())

    def voice(self, ctx: Context) -> Voice:
        return Voice(ctx.t, ctx.locale)

    def guild_voice(self, guild_id: str) -> Voice:
        locale = self.services.store.settings(guild_id).locale
        catalog = self.services.catalog

        def say(key: str, **values: object) -> str:
            return catalog.text(locale, key, **values)

        return Voice(say, locale)

    def coins(self, voice: Voice, amount: int, settings: EcoSettings) -> str:
        return money(amount, voice.locale, settings.currency)

    def casino_card(self, voice: Voice, title: str, description: str | None = None, fields: list[Field] | None = None) -> EmbedBuilder:
        return card(title, color=category_color("casino"), description=description, fields=fields or [], footer=voice.t("casino.footer"))

    def require(self, ctx: Context) -> EcoSettings:
        settings = self.bank.require(ctx.guild_id)
        if not settings.casino_enabled:
            raise InvalidArgument("casino.disabled")
        return settings

    async def ready(self, ctx: Context) -> EcoSettings:
        settings = self.require(ctx)
        member = await self.services.access.guilds.member(ctx.guild_id, ctx.author_id)
        if member is None or member.bot:
            raise InvalidArgument("economy.no_bots")
        await ctx.require_bot(PUBLIC_PERMISSIONS, ctx.channel_id)
        return settings

    def result_line(self, voice: Voice, payout: int, stake: int, settings: EcoSettings) -> str:
        if payout > stake:
            return voice.t("casino.won", amount=self.coins(voice, payout - stake, settings))
        if payout == stake:
            return voice.t("casino.push", amount=self.coins(voice, stake, settings))
        return voice.t("casino.lost", amount=self.coins(voice, stake - payout, settings))

    async def publish(self, ctx: Context, embed: EmbedBuilder, rows: list[ActionRowBuilder] | None = None, allowed: AllowedMentions | None = None, content: str = "") -> str | None:
        sent = await ctx.answer(content, embeds=[embed], components=rows or [], allowed=allowed or AllowedMentions.nobody())
        return sent.get("id") or None

    def hub_panel(self, ctx: Context, settings: EcoSettings) -> Panel:
        voice = self.voice(ctx)
        paytable = " · ".join(f"{symbol}×3 = ×{payout}" for symbol, _, payout in SLOT_SYMBOLS)
        fields = [
            Field(f"{GAME_EMOJIS['blackjack']} {ctx.t('casino.games.blackjack')}", ctx.t("casino.rules.blackjack")),
            Field(f"{GAME_EMOJIS['roulette']} {ctx.t('casino.games.roulette')}", ctx.t("casino.rules.roulette", number=NUMBER_PAYOUT)),
            Field(f"{GAME_EMOJIS['machine']} {ctx.t('casino.games.machine')}", lines(paytable, ctx.t("casino.rules.machine"))),
            Field(f"{GAME_EMOJIS['pile-ou-face']} {ctx.t('casino.games.pile-ou-face')}", ctx.t("casino.rules.pile-ou-face")),
            Field(f"{GAME_EMOJIS['course']} {ctx.t('casino.games.course')}", ctx.t("casino.rules.course", payout=RACE_PAYOUT, horses=len(HORSES))),
        ]
        description = ctx.t("casino.hub_intro", low=self.coins(voice, settings.bet_min, settings), high=self.coins(voice, settings.bet_max, settings))
        embed = self.casino_card(voice, f"{EMOJI} {ctx.t('casino.hub_title')}", description, fields)
        games = buttons(*(button("primary", ctx.pid("cmenu", "form", game), ctx.t(f"casino.games.{game}"), emoji=GAME_EMOJIS[game]) for game in GAMES))
        more = buttons(button("secondary", ctx.pid("cmenu", "stats"), ctx.t("casino.my_stats"), emoji="\U0001F4CA"))
        return Panel([embed]).with_rows(games, more)

    async def slash_menu(self, ctx: Context, args: Args) -> None:
        await ctx.show(self.hub_panel(ctx, self.require(ctx)))

    async def route_menu_home(self, ctx: Context, parts: list[str]) -> None:
        await ctx.replace(self.hub_panel(ctx, self.require(ctx)))

    async def route_menu_stats(self, ctx: Context, parts: list[str]) -> None:
        self.require(ctx)
        embed = self.stats_embed(ctx, ctx.author_id, self.casino.stats(ctx.guild_id, ctx.author_id))
        await ctx.replace(Panel([embed]).with_rows(buttons(back_button(ctx.t, ctx.pid("cmenu", "home")))))

    async def route_menu_form(self, ctx: Context, parts: list[str]) -> None:
        settings = self.require(ctx)
        game = parts[0] if parts and parts[0] in GAMES else "blackjack"
        stake = text_field("mise", ctx.t("casino.stake_label"), placeholder=ctx.t("casino.stake_hint", low=group_number(settings.bet_min, ctx.locale), high=group_number(settings.bet_max, ctx.locale)), max_length=16)
        extra: list[TextInputBuilder] = []
        if game == "roulette":
            extra.append(text_field("pari", ctx.t("casino.bet_label"), placeholder=ctx.t("casino.bet_hint"), max_length=10))
        elif game == "pile-ou-face":
            extra.append(text_field("cote", ctx.t("casino.side_label"), placeholder="pile / face", max_length=5))
        elif game == "course":
            extra.append(text_field("cheval", ctx.t("casino.horse_label"), placeholder=f"1 – {len(HORSES)}", max_length=1))
        await ctx.modal(modal(ctx.pid("cmenu", "play", game), ctx.t(f"casino.games.{game}"), stake, *extra))

    def field(self, ctx: Context, name: str) -> str:
        return "" if ctx.interaction is None else (ctx.interaction.field(name) or "")

    async def route_menu_play(self, ctx: Context, parts: list[str]) -> None:
        settings = self.require(ctx)
        game = parts[0] if parts and parts[0] in GAMES else "blackjack"
        stake = parse_stake(self.field(ctx, "mise"), self.bank.economy.account(ctx.guild_id, ctx.author_id).wallet, settings.bet_max)
        if game == "blackjack":
            await self.start_blackjack(ctx, stake)
        elif game == "roulette":
            await self.start_roulette(ctx, stake, self.field(ctx, "pari") or None)
        elif game == "machine":
            await self.play_machine(ctx, stake)
        elif game == "pile-ou-face":
            await self.play_coin(ctx, stake, self.field(ctx, "cote").strip().lower() or "pile")
        else:
            horse = self.field(ctx, "cheval").strip()
            if not horse.isdigit() or not 1 <= int(horse) <= len(HORSES):
                raise InvalidArgument("casino.horse_invalid", maximum=len(HORSES))
            await self.run_race(ctx, stake, int(horse))

    def blackjack_embed(self, voice: Voice, settings: EcoSettings, user_id: str, bj: Blackjack, stake: int, payout: int | None, note: str | None = None) -> EmbedBuilder:
        dealer = cards_text(bj.dealer) + f" ({hand_value(bj.dealer)})" if bj.done else f"`{bj.dealer[0]}` `{HIDDEN}`"
        fields: list[Field] = []
        if bj.is_split:
            for index, hand in enumerate(bj.hands):
                key = "casino.bj_hand_active" if payout is None and index == bj.active else "casino.bj_hand"
                fields.append(Field(voice.t(key, number=index + 1), f"{cards_text(hand)} ({hand_value(hand)})", True))
        else:
            fields.append(Field(voice.t("casino.your_hand"), f"{cards_text(bj.player)} ({hand_value(bj.player)})", True))
        fields.append(Field(voice.t("casino.dealer_hand"), dealer, True))
        fields.append(Field(voice.t("casino.stake"), self.coins(voice, stake, settings), True))
        if payout is None and bj.is_split:
            description = voice.t("casino.bj_turn_hand", player=f"<@{user_id}>", number=bj.active + 1, count=len(bj.hands))
        elif payout is None:
            description = voice.t("casino.bj_turn", player=f"<@{user_id}>")
        elif bj.is_split:
            verdicts = [voice.t("casino.bj_hand_outcome", number=index + 1, outcome=voice.t(f"casino.bj_outcomes.{bj.outcome_of(index)}")) for index in range(len(bj.hands))]
            description = lines(note, *verdicts, self.result_line(voice, payout, stake, settings))
        else:
            description = lines(note, voice.t(f"casino.bj_outcomes.{bj.outcome()}"), self.result_line(voice, payout, stake, settings))
        return self.casino_card(voice, f"{GAME_EMOJIS['blackjack']} {voice.t('casino.games.blackjack')}", description, fields)

    def blackjack_rows(self, ctx: Context, game: Game, bj: Blackjack, settings: EcoSettings) -> list[ActionRowBuilder]:
        wallet = self.bank.economy.account(ctx.guild_id, game.user_id).wallet
        row = buttons(
            button("primary", ctx.pid("bj", "hit", game.game_id, game.version), ctx.t("casino.hit")),
            button("secondary", ctx.pid("bj", "stand", game.game_id, game.version), ctx.t("casino.stand")),
            button("success", ctx.pid("bj", "double", game.game_id, game.version), ctx.t("casino.double"), disabled=not bj.can_double() or wallet < game.stake),
            button("success", ctx.pid("bj", "split", game.game_id, game.version), ctx.t("casino.split"), disabled=not bj.can_split() or wallet < game.stake),
        )
        return [] if row is None else [row]

    async def start_blackjack(self, ctx: Context, stake: int) -> None:
        settings = await self.ready(ctx)
        voice = self.voice(ctx)
        bj = Blackjack.deal(self.host.randomness)
        now = self.now()
        if bj.done:
            with readable(ctx, settings):
                _, instant = self.casino.instant(ctx.guild_id, ctx.author_id, stake, "blackjack", lambda: (bj.payout(stake), bj), now)
            await self.publish(ctx, self.blackjack_embed(voice, settings, ctx.author_id, bj, stake, instant.payout))
            return
        with readable(ctx, settings):
            game, _ = self.casino.open(ctx.guild_id, ctx.author_id, "blackjack", stake, bj.to_state(), ctx.channel_id, now, now + BLACKJACK_SECONDS)
        message_id = await self.publish(ctx, self.blackjack_embed(voice, settings, ctx.author_id, bj, stake, None), self.blackjack_rows(ctx, game, bj, settings))
        if message_id is not None:
            self.casino.attach(ctx.guild_id, game.game_id, message_id)

    def live_game(self, ctx: Context, parts: list[str], kind: str) -> Game:
        if len(parts) < 2 or not parts[1].isdigit():
            raise Stale()
        game = self.casino.live(ctx.guild_id, parts[0], int(parts[1]))
        if game.kind != kind:
            raise Stale()
        return game

    async def route_blackjack(self, ctx: Context, parts: list[str], action: str) -> None:
        settings = self.require(ctx)
        game = self.live_game(ctx, parts, "blackjack")
        if game.user_id != ctx.author_id:
            raise InvalidArgument("casino.not_your_game")
        bj = Blackjack.from_state(game.state)
        now = self.now()
        with readable(ctx, settings), self.bank.economy.db.transaction():
            if action == "hit":
                bj.hit()
                current = self.casino.advance(game, bj.to_state(), now, now + BLACKJACK_SECONDS)
            elif action == "double":
                bj.double()
                current = self.casino.advance(game, bj.to_state(), now, now + BLACKJACK_SECONDS, extra=game.stake)
            elif action == "split":
                bj.split()
                current = self.casino.advance(game, bj.to_state(), now, now + BLACKJACK_SECONDS, extra=game.stake)
            else:
                bj.stand()
                current = self.casino.advance(game, bj.to_state(), now, now + BLACKJACK_SECONDS)
            payout = None
            if bj.done:
                payout = bj.payout(current.stake)
                self.casino.settle(current, [Result(current.user_id, current.pot, payout)], now)
        embed = self.blackjack_embed(self.voice(ctx), settings, game.user_id, bj, current.pot, payout)
        rows = [] if bj.done else self.blackjack_rows(ctx, current, bj, settings)
        await ctx.update("", embeds=[embed], components=rows)

    async def route_hit(self, ctx: Context, parts: list[str]) -> None:
        await self.route_blackjack(ctx, parts, "hit")

    async def route_stand(self, ctx: Context, parts: list[str]) -> None:
        await self.route_blackjack(ctx, parts, "stand")

    async def route_double(self, ctx: Context, parts: list[str]) -> None:
        await self.route_blackjack(ctx, parts, "double")

    async def route_split(self, ctx: Context, parts: list[str]) -> None:
        await self.route_blackjack(ctx, parts, "split")

    async def slash_blackjack(self, ctx: Context, args: Args) -> None:
        await self.start_blackjack(ctx, args.integer("mise") or 0)

    def roulette_embed(self, voice: Voice, settings: EcoSettings, user_id: str, stake: int, bet: str | None, number: int | None, payout: int | None, note: str | None = None) -> EmbedBuilder:
        fields = [Field(voice.t("casino.stake"), self.coins(voice, stake, settings), True)]
        if bet is not None:
            fields.append(Field(voice.t("casino.bet"), voice.t(f"casino.bets.{bet}") if not bet.isdigit() else voice.t("casino.bet_number", number=bet), True))
        if note is not None:
            description = note
        elif number is None or payout is None:
            description = voice.t("casino.roulette_pick", player=f"<@{user_id}>")
        else:
            color = roulette_color(number)
            description = lines(voice.t("casino.roulette_landed", emoji=COLOR_EMOJIS[color], number=number, color=voice.t(f"casino.colors.{color}")), self.result_line(voice, payout, stake, settings))
        return self.casino_card(voice, f"{GAME_EMOJIS['roulette']} {voice.t('casino.games.roulette')}", description, fields)

    async def start_roulette(self, ctx: Context, stake: int, raw_bet: str | None) -> None:
        settings = await self.ready(ctx)
        voice = self.voice(ctx)
        now = self.now()
        if raw_bet:
            bet = parse_roulette_bet(raw_bet)
            rng = self.host.randomness

            def play() -> tuple[int, int]:
                number = roulette_spin(rng)
                return stake * roulette_multiplier(bet, number), number

            with readable(ctx, settings):
                number, instant = self.casino.instant(ctx.guild_id, ctx.author_id, stake, "roulette", play, now)
            await self.publish(ctx, self.roulette_embed(voice, settings, ctx.author_id, stake, bet, number, instant.payout))
            return
        with readable(ctx, settings):
            game, _ = self.casino.open(ctx.guild_id, ctx.author_id, "roulette", stake, {}, ctx.channel_id, now, now + ROULETTE_SECONDS)
        message_id = await self.publish(ctx, self.roulette_embed(voice, settings, ctx.author_id, stake, None, None, None), self.roulette_rows(ctx, game))
        if message_id is not None:
            self.casino.attach(ctx.guild_id, game.game_id, message_id)

    def roulette_rows(self, ctx: Context, game: Game) -> list[ActionRowBuilder]:
        first = buttons(*(button("danger" if style == "danger" else "secondary" if style == "secondary" else "primary", ctx.pid("rl", "bet", game.game_id, game.version, bet), ctx.t(f"casino.bets.{bet}")) for bet, style in ROULETTE_BUTTONS[:4]))
        second = buttons(
            *(button("secondary", ctx.pid("rl", "bet", game.game_id, game.version, bet), ctx.t(f"casino.bets.{bet}")) for bet, _ in ROULETTE_BUTTONS[4:]),
            button("success", ctx.pid("rl", "numform", game.game_id, game.version), ctx.t("casino.bet_number_button")),
        )
        return [row for row in (first, second) if row is not None]

    async def resolve_roulette(self, ctx: Context, game: Game, bet: str) -> None:
        settings = self.require(ctx)
        if game.user_id != ctx.author_id:
            raise InvalidArgument("casino.not_your_game")
        number = roulette_spin(self.host.randomness)
        payout = game.stake * roulette_multiplier(bet, number)
        self.casino.settle(game, [Result(game.user_id, game.stake, payout)], self.now())
        await ctx.update("", embeds=[self.roulette_embed(self.voice(ctx), settings, game.user_id, game.stake, bet, number, payout)], components=[])

    async def route_roulette_bet(self, ctx: Context, parts: list[str]) -> None:
        game = self.live_game(ctx, parts, "roulette")
        bet = parts[2] if len(parts) > 2 and parts[2] in ROULETTE_BETS else ""
        if not bet:
            raise Stale()
        await self.resolve_roulette(ctx, game, bet)

    async def route_roulette_form(self, ctx: Context, parts: list[str]) -> None:
        game = self.live_game(ctx, parts, "roulette")
        field = text_field("numero", ctx.t("casino.number_label"), placeholder="0 – 36", max_length=2)
        await ctx.modal(modal(ctx.pid("rl", "num", game.game_id, game.version), ctx.t("casino.games.roulette"), field))

    async def route_roulette_number(self, ctx: Context, parts: list[str]) -> None:
        game = self.live_game(ctx, parts, "roulette")
        bet = parse_roulette_bet(self.field(ctx, "numero"))
        if not bet.isdigit():
            raise InvalidArgument("casino.roulette_bet_invalid", bet=bet)
        await self.resolve_roulette(ctx, game, bet)

    async def slash_roulette(self, ctx: Context, args: Args) -> None:
        await self.start_roulette(ctx, args.integer("mise") or 0, args.text("pari"))

    async def play_machine(self, ctx: Context, stake: int) -> None:
        settings = await self.ready(ctx)
        voice = self.voice(ctx)
        rng = self.host.randomness

        def play() -> tuple[int, tuple[str, str, str]]:
            reels = slot_spin(rng)
            return stake * slot_multiplier(reels), reels

        with readable(ctx, settings):
            reels, instant = self.casino.instant(ctx.guild_id, ctx.author_id, stake, "machine", play, self.now())
        multiplier = slot_multiplier(reels)
        description = lines(f"**[ {' | '.join(reels)} ]**", voice.t("casino.slot_multiplier", multiplier=multiplier) if multiplier else None, self.result_line(voice, instant.payout, stake, settings))
        paytable = " · ".join(f"{symbol}×3 ×{payout}" for symbol, _, payout in SLOT_SYMBOLS)
        fields = [Field(voice.t("casino.stake"), self.coins(voice, stake, settings), True), Field(voice.t("casino.paytable"), lines(paytable, voice.t("casino.rules.machine")))]
        await self.publish(ctx, self.casino_card(voice, f"{GAME_EMOJIS['machine']} {voice.t('casino.games.machine')}", description, fields))

    async def slash_machine(self, ctx: Context, args: Args) -> None:
        await self.play_machine(ctx, args.integer("mise") or 0)

    async def play_coin(self, ctx: Context, stake: int, side: str) -> None:
        if side not in COIN_SIDES:
            raise InvalidArgument("casino.side_invalid")
        settings = await self.ready(ctx)
        voice = self.voice(ctx)
        rng = self.host.randomness

        def play() -> tuple[int, str]:
            landed = coin_flip(rng)
            return (stake * 2 if landed == side else 0), landed

        with readable(ctx, settings):
            landed, instant = self.casino.instant(ctx.guild_id, ctx.author_id, stake, "coin", play, self.now())
        description = lines(voice.t("casino.coin_landed", side=voice.t(f"casino.sides.{landed}")), self.result_line(voice, instant.payout, stake, settings))
        fields = [Field(voice.t("casino.stake"), self.coins(voice, stake, settings), True), Field(voice.t("casino.your_side"), voice.t(f"casino.sides.{side}"), True)]
        await self.publish(ctx, self.casino_card(voice, f"{GAME_EMOJIS['pile-ou-face']} {voice.t('casino.games.pile-ou-face')}", description, fields))

    def duel_embed(self, voice: Voice, settings: EcoSettings, game: Game, status: str, winner: str | None = None) -> EmbedBuilder:
        opponent = game.opponent_id or ""
        fields = [Field(voice.t("casino.stake"), voice.t("casino.duel_stake", amount=self.coins(voice, game.stake, settings), pot=self.coins(voice, game.stake * 2, settings)), True)]
        if status == "pending":
            description = voice.t("casino.duel_invite", challenger=f"<@{game.user_id}>", opponent=f"<@{opponent}>", time=f"<t:{game.expires_at}:R>")
        elif status == "done" and winner is not None:
            landed = "pile" if winner == game.user_id else "face"
            description = lines(voice.t("casino.coin_landed", side=voice.t(f"casino.sides.{landed}")), voice.t("casino.duel_won", winner=f"<@{winner}>", pot=self.coins(voice, game.stake * 2, settings)))
        else:
            description = voice.t(f"casino.duel_{status}", challenger=f"<@{game.user_id}>", opponent=f"<@{opponent}>")
        return self.casino_card(voice, f"⚔️ {voice.t('casino.duel_title')}", description, fields)

    async def start_duel(self, ctx: Context, stake: int, opponent: str) -> None:
        if opponent == ctx.author_id:
            raise InvalidArgument("casino.duel_self")
        settings = await self.ready(ctx)
        member = await self.services.access.guilds.member(ctx.guild_id, opponent)
        if member is None:
            raise NotFound("economy.member_unknown")
        if member.bot:
            raise InvalidArgument("economy.no_bots")
        voice = self.voice(ctx)
        now = self.now()
        with readable(ctx, settings):
            game, _ = self.casino.open(ctx.guild_id, ctx.author_id, "duel", stake, {}, ctx.channel_id, now, now + DUEL_SECONDS, opponent_id=opponent)
        row = buttons(
            button("success", public_id("duel", "accept", game.game_id, game.version), ctx.t("casino.duel_accept")),
            button("danger", public_id("duel", "refuse", game.game_id, game.version), ctx.t("casino.duel_refuse")),
            button("secondary", public_id("duel", "cancel", game.game_id, game.version), ctx.t("casino.duel_cancel")),
        )
        message_id = await self.publish(ctx, self.duel_embed(voice, settings, game, "pending"), [] if row is None else [row], AllowedMentions.only_users(opponent), f"<@{opponent}>")
        if message_id is not None:
            self.casino.attach(ctx.guild_id, game.game_id, message_id)

    def public_game(self, ctx: Context, parts: list[str]) -> Game:
        return self.live_game(ctx, parts, "duel")

    async def route_duel_accept(self, ctx: Context, parts: list[str]) -> None:
        settings = self.require(ctx)
        game = self.public_game(ctx, parts)
        if ctx.author_id != game.opponent_id:
            raise InvalidArgument("casino.duel_not_invited")
        rng = self.host.randomness
        players = (game.user_id, ctx.author_id)
        with readable(ctx, settings):
            winner, _ = self.casino.duel(game, ctx.author_id, lambda: rng.choice(players), self.now())
        await ctx.update("", embeds=[self.duel_embed(self.voice(ctx), settings, game, "done", winner)], components=[])

    async def route_duel_close(self, ctx: Context, parts: list[str], status: str) -> None:
        settings = self.bank.settings(ctx.guild_id)
        game = self.public_game(ctx, parts)
        allowed = game.opponent_id if status == "refused" else game.user_id
        if ctx.author_id != allowed:
            raise InvalidArgument("casino.duel_not_invited" if status == "refused" else "casino.not_your_game")
        if self.casino.refund(game, self.now()) is None:
            raise Stale()
        await ctx.update("", embeds=[self.duel_embed(self.voice(ctx), settings, game, status)], components=[])

    async def route_duel_refuse(self, ctx: Context, parts: list[str]) -> None:
        await self.route_duel_close(ctx, parts, "refused")

    async def route_duel_cancel(self, ctx: Context, parts: list[str]) -> None:
        await self.route_duel_close(ctx, parts, "cancelled")

    async def slash_coin(self, ctx: Context, args: Args) -> None:
        stake = args.integer("mise") or 0
        opponent = args.member("adversaire")
        if opponent is not None:
            await self.start_duel(ctx, stake, opponent)
            return
        await self.play_coin(ctx, stake, args.text("cote") or "pile")

    def race_embed(self, voice: Voice, settings: EcoSettings, user_id: str, stake: int, horse: int, positions: tuple[int, ...], race: Race | None) -> EmbedBuilder:
        track = "\n".join(race_track(positions))
        fields = [Field(voice.t("casino.stake"), self.coins(voice, stake, settings), True), Field(voice.t("casino.your_horse"), f"{horse} {HORSES[horse - 1]}", True)]
        if race is None:
            description = lines(voice.t("casino.race_running", player=f"<@{user_id}>"), track)
        else:
            payout = stake * RACE_PAYOUT if race.winner == horse - 1 else 0
            winner = f"{race.winner + 1} {HORSES[race.winner]}"
            description = lines(track, voice.t("casino.race_winner", horse=winner), self.result_line(voice, payout, stake, settings))
        return self.casino_card(voice, f"{GAME_EMOJIS['course']} {voice.t('casino.games.course')}", description, fields)

    async def run_race(self, ctx: Context, stake: int, horse: int) -> None:
        settings = await self.ready(ctx)
        if ctx.channel_id in self.racing:
            raise InvalidArgument("casino.race_busy")
        if len(self.racing) >= RACES_MAX:
            raise InvalidArgument("casino.race_full")
        voice = self.voice(ctx)
        rng = self.host.randomness
        race = plan_race(rng)
        now = self.now()
        state: dict[str, object] = {"horse": horse, "winner": race.winner}
        with readable(ctx, settings):
            game, _ = self.casino.open(ctx.guild_id, ctx.author_id, "race", stake, state, ctx.channel_id, now, now + RACE_SECONDS)
        self.racing.add(ctx.channel_id)
        try:
            start = tuple(0 for _ in HORSES)
            message_id = await self.publish(ctx, self.race_embed(voice, settings, ctx.author_id, stake, horse, start, None))
            if message_id is not None:
                self.casino.attach(ctx.guild_id, game.game_id, message_id)
            interaction = ctx.interaction
            for index, frame in enumerate(race.frames):
                await self.host.sleep(rng.uniform(RACE_DELAY_MIN, RACE_DELAY_MAX))
                last = index == len(race.frames) - 1
                if last:
                    self.settle_race(game, race.winner, horse)
                if interaction is None:
                    continue
                try:
                    await self.outbox.edit_original(interaction, "", embeds=[self.race_embed(voice, settings, ctx.author_id, stake, horse, frame, race if last else None)], allowed=AllowedMentions.nobody())
                except RcordApiError as error:
                    self.log.info("race frame %d in channel %s not shown: %s", index + 1, ctx.channel_id, error)
        finally:
            self.racing.discard(ctx.channel_id)

    def settle_race(self, game: Game, winner: int, horse: int) -> int:
        payout = game.stake * RACE_PAYOUT if winner == horse - 1 else 0
        self.casino.settle(game, [Result(game.user_id, game.stake, payout)], self.now())
        return payout

    async def slash_race(self, ctx: Context, args: Args) -> None:
        await self.run_race(ctx, args.integer("mise") or 0, args.integer("cheval") or 1)

    def stats_embed(self, ctx: Context, user_id: str, stats: Stats) -> EmbedBuilder:
        settings = self.bank.settings(ctx.guild_id)
        voice = self.voice(ctx)
        ratio = f"{stats.ratio // 100},{stats.ratio % 100:02d} %" if ctx.locale == "fr" else f"{stats.ratio // 100}.{stats.ratio % 100:02d} %"
        net = stats.net
        net_text = ("+" if net > 0 else "-" if net < 0 else "") + self.coins(voice, abs(net), settings)
        fields = [
            Field(ctx.t("casino.stats_played"), group_number(stats.played, ctx.locale), True),
            Field(ctx.t("casino.stats_won"), group_number(stats.won, ctx.locale), True),
            Field(ctx.t("casino.stats_ratio"), ratio, True),
            Field(ctx.t("casino.stats_wagered"), self.coins(voice, stats.wagered, settings), True),
            Field(ctx.t("casino.stats_net"), net_text, True),
            Field(ctx.t("casino.stats_biggest"), self.coins(voice, stats.biggest, settings), True),
        ]
        return self.casino_card(voice, f"\U0001F4CA {ctx.t('casino.stats_title')}", ctx.t("casino.stats_of", member=f"<@{user_id}>"), fields)

    async def slash_stats(self, ctx: Context, args: Args) -> None:
        self.bank.require(ctx.guild_id)
        target = args.member("membre") or ctx.author_id
        await ctx.show(Panel([self.stats_embed(ctx, target, self.casino.stats(ctx.guild_id, target))]))

    async def sweep(self) -> None:
        now = self.now()
        for game in self.casino.due(now, SWEEP_BUDGET):
            if game.kind == "race" and game.channel_id in self.racing:
                continue
            try:
                embed = self.expire(game, now)
            except Stale:
                continue
            if embed is None or game.message_id is None:
                continue
            try:
                await self.outbox.edit(game.channel_id, game.message_id, "", embeds=[embed], components=[], allowed=AllowedMentions.nobody())
            except RcordApiError as error:
                self.log.info("expired %s game %s could not be edited: %s", game.kind, game.game_id, error)

    def expire(self, game: Game, now: int) -> EmbedBuilder | None:
        settings = self.bank.settings(game.guild_id)
        voice = self.guild_voice(game.guild_id)
        if game.kind == "blackjack":
            bj = Blackjack.from_state(game.state)
            bj.abandon()
            payout = bj.payout(game.stake)
            self.casino.settle(game, [Result(game.user_id, game.pot, payout)], now)
            return self.blackjack_embed(voice, settings, game.user_id, bj, game.pot, payout, voice.t("casino.bj_expired"))
        if game.kind == "race":
            horse = game.state.get("horse")
            winner = game.state.get("winner")
            if not isinstance(horse, int) or not isinstance(winner, int):
                self.casino.refund(game, now)
                return None
            self.settle_race(game, winner, horse)
            return None
        if self.casino.refund(game, now) is None:
            return None
        if game.kind == "duel":
            return self.duel_embed(voice, settings, game, "expired")
        return self.roulette_embed(voice, settings, game.user_id, game.stake, None, None, None, voice.t("casino.roulette_expired", amount=self.coins(voice, game.stake, settings)))


def setup(host: Host) -> None:
    cog = CasinoCog(host)
    registry = host.registry
    stake = Param("mise", "integer", required=True, min_value=1, max_value=AMOUNT_MAX)
    registry.add(Command(("casino", "menu"), cog.slash_menu, cooldown=3.0))
    registry.add(Command(("casino", "blackjack"), cog.slash_blackjack, (stake,), cooldown=3.0))
    registry.add(Command(("casino", "roulette"), cog.slash_roulette, (stake, Param("pari", "word", max_length=10)), cooldown=3.0))
    registry.add(Command(("casino", "machine"), cog.slash_machine, (stake,), cooldown=3.0))
    registry.add(Command(("casino", "pile-ou-face"), cog.slash_coin, (stake, Param("cote", "word", choices=COIN_SIDES), Param("adversaire", "member")), cooldown=3.0))
    registry.add(Command(("casino", "course"), cog.slash_race, (stake, Param("cheval", "integer", required=True, min_value=1, max_value=len(HORSES))), cooldown=10.0))
    registry.add(Command(("casino", "stats"), cog.slash_stats, (Param("membre", "member"),), cooldown=3.0))
    registry.route("cmenu:home", cog.route_menu_home)
    registry.route("cmenu:stats", cog.route_menu_stats)
    registry.route("cmenu:form", cog.route_menu_form, answer="modal")
    registry.route("cmenu:play", cog.route_menu_play, answer="reply")
    registry.route("bj:hit", cog.route_hit)
    registry.route("bj:stand", cog.route_stand)
    registry.route("bj:double", cog.route_double)
    registry.route("bj:split", cog.route_split)
    registry.route("rl:bet", cog.route_roulette_bet)
    registry.route("rl:numform", cog.route_roulette_form, answer="modal")
    registry.route("rl:num", cog.route_roulette_number)
    registry.public_route("duel:accept", cog.route_duel_accept, answer="update")
    registry.public_route("duel:refuse", cog.route_duel_refuse, answer="update")
    registry.public_route("duel:cancel", cog.route_duel_cancel, answer="update")
    host.events.every("casino games", SWEEP_EVERY, cog.sweep)
