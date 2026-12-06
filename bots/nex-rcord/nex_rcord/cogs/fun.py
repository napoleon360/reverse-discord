from __future__ import annotations

import secrets
from dataclasses import dataclass, field
from typing import Final

from rcord_bot import NotFoundError, Permissions, RcordApiError
from rcord_bot.builders import EmbedBuilder

from ..core.commands import Args, Command, Context, Param
from ..core.community import Refresher
from ..core.companion import COINS_MAX, TEAMS_MAX, TEAMS_MIN, roll_formula, split_teams
from ..core.errors import InvalidArgument, MissingPermissions
from ..core.fun_store import DURATION_DEFAULT, QUESTION_MAX, Poll, PollStore, split_answers
from ..core.host import Host
from ..core.mentions import AllowedMentions
from ..ui import Panel, button, buttons, card, category_color, clip, lines, notice, public_id

NAME = "fun"
EMOJI: Final = "🎲"
BALL_ANSWERS: Final = 12
CHOICES_MIN: Final = 2
CHOICES_MAX: Final = 25
CHOICES_TEXT_MAX: Final = 500
BALL_QUESTION_MAX: Final = 200
DICE_FACES_MAX: Final = 100
DICE_MAX: Final = 10
FORMULA_MAX: Final = 120
NUMBER_LIMIT: Final = 1_000_000_000
POLL_ANSWERS_TEXT_MAX: Final = 1000
POLL_BITS: Final = Permissions.VIEW_CHANNEL | Permissions.SEND_MESSAGES
POLL_GAP: Final = 3.0
POLL_EDITS: Final = 5
POLL_SWEEP: Final = 5.0
POLL_CLOSE_BATCH: Final = 10
POLL_TITLE_MAX: Final = 240
TEAM_SIZE_MAX: Final = 50
BAR_WIDTH: Final = 10
DUEL_SECONDS: Final = 120.0
DUELS_MAX: Final = 200
MOVES: Final[tuple[str, ...]] = ("pierre", "feuille", "ciseaux")
MOVE_EMOJIS: Final[dict[str, str]] = {"pierre": "✊", "feuille": "✋", "ciseaux": "✌️"}
BEATS: Final[dict[str, str]] = {"pierre": "ciseaux", "feuille": "pierre", "ciseaux": "feuille"}
MANAGE_MESSAGES: Final = Permissions.MANAGE_MESSAGES


def outcome(first: str, second: str) -> int:
    if first == second:
        return 0
    return 1 if BEATS[first] == second else -1


def bar(count: int, total: int) -> str:
    filled = 0 if total == 0 else round(BAR_WIDTH * count / total)
    return "█" * filled + "░" * (BAR_WIDTH - filled)


def split_choices(raw: str) -> list[str]:
    separator = "|" if "|" in raw else ","
    found = [" ".join(part.split()) for part in raw.split(separator)]
    return [entry for entry in found if entry]


@dataclass
class Duel:
    key: str
    guild_id: str
    channel_id: str
    challenger: str
    opponent: str
    message_id: str | None = None
    playing: bool = False
    phase: int = 0
    moves: dict[str, str] = field(default_factory=lambda: {})


class FunCog:
    def __init__(self, host: Host) -> None:
        self.host = host
        self.services = host.services
        self.polls = PollStore(host.services.store)
        self.access = host.services.access
        self.outbox = host.services.outbox
        self.catalog = host.services.catalog
        self.clock = host.services.clock
        self.rng = host.randomness
        self.refresher = Refresher(self.clock, POLL_GAP, POLL_EDITS)
        self.duels: dict[str, Duel] = {}
        self.log = host.services.log.getChild("fun")

    def guild_t(self, guild_id: str, key: str, **values: object) -> str:
        return self.catalog.text(self.services.store.settings(guild_id).locale, key, **values)

    def fun_card(self, title: str, description: str | None = None) -> EmbedBuilder:
        return card(title, color=category_color("fun"), description=description)

    async def slash_ball(self, ctx: Context, args: Args) -> None:
        question = " ".join((args.text("question") or "").split())
        await self.host.screen_text(ctx.guild_id, ctx.author_id, ctx.channel_id, question)
        index = self.rng.randrange(BALL_ANSWERS)
        embed = self.fun_card(f"🎱 {ctx.t('fun.ball_title')}", lines(f"**{ctx.t('fun.ball_question')}** {question}", f"**{ctx.t('fun.ball_answer')}** {ctx.t(f'fun.ball.{index}')}"))
        await ctx.answer("", embeds=[embed], allowed=AllowedMentions.nobody())

    async def slash_choose(self, ctx: Context, args: Args) -> None:
        raw = args.text("options") or ""
        choices = split_choices(raw)
        if not CHOICES_MIN <= len(choices) <= CHOICES_MAX:
            raise InvalidArgument("fun.choose_count", low=CHOICES_MIN, high=CHOICES_MAX)
        await self.host.screen_text(ctx.guild_id, ctx.author_id, ctx.channel_id, raw)
        picked = self.rng.choice(choices)
        embed = self.fun_card(f"🤔 {ctx.t('fun.choose_title')}", ctx.t("fun.choose_text", count=len(choices), choice=clip(picked, 200)))
        await ctx.answer("", embeds=[embed], allowed=AllowedMentions.nobody())

    async def slash_coin(self, ctx: Context, args: Args) -> None:
        count = args.integer("nombre") or 1
        sides = [self.rng.choice(("heads", "tails")) for _ in range(count)]
        if count == 1:
            await ctx.answer("", embeds=[self.fun_card(f"🪙 {ctx.t('fun.coin_title')}", ctx.t(f"fun.coin.{sides[0]}"))])
            return
        heads = sides.count("heads")
        sequence = "".join("🟡" if side == "heads" else "⚪" for side in sides)
        text = lines(ctx.t("fun.coin_many", count=count, heads=heads, tails=count - heads), sequence)
        await ctx.answer("", embeds=[self.fun_card(f"🪙 {ctx.t('fun.coin_title')}", text)])

    async def slash_dice(self, ctx: Context, args: Args) -> None:
        formula = args.text("formule")
        if formula:
            rolled = roll_formula(formula, self.rng)
            details: list[str] = []
            for term in rolled.terms:
                shown = ", ".join(str(value) if kept else f"~~{value}~~" for value, kept in zip(term.rolls, term.kept, strict=True))
                details.append(f"{'−' if term.sign < 0 else ''}{term.count}d{term.faces} : {shown}")
            if rolled.modifier:
                details.append(ctx.t("fun.dice_modifier", value=f"{rolled.modifier:+d}"))
            mode = None if rolled.mode == "normal" else ctx.t(f"fun.dice_modes.{rolled.mode}")
            text = lines(f"`{rolled.spec}`", mode, "\n".join(details), ctx.t("fun.dice_total", total=rolled.total))
            await ctx.answer("", embeds=[self.fun_card(f"🎲 {ctx.t('fun.dice_title')}", text)])
            return
        faces = args.integer("faces") or 6
        count = args.integer("nombre") or 1
        rolls = [self.rng.randint(1, faces) for _ in range(count)]
        text = ctx.t("fun.dice_text", count=count, faces=faces, rolls=", ".join(str(value) for value in rolls), total=sum(rolls))
        await ctx.answer("", embeds=[self.fun_card(f"🎲 {ctx.t('fun.dice_title')}", text)])

    async def voice_names(self, ctx: Context) -> list[str]:
        if ctx.in_dm or not ctx.guild_id:
            raise InvalidArgument("fun.teams_names_needed")
        present = await self.access.guilds.voice_members(ctx.guild_id)
        channel = next((member.channel_id for member in present if member.user_id == ctx.author_id), None)
        if channel is None:
            raise InvalidArgument("fun.teams_no_voice")
        return [f"<@{member.user_id}>" for member in present if member.channel_id == channel and not member.bot]

    async def slash_teams(self, ctx: Context, args: Args) -> None:
        raw = args.text("noms")
        names = split_choices(raw) if raw else await self.voice_names(ctx)
        if raw:
            await self.host.screen_text(ctx.guild_id, ctx.author_id, ctx.channel_id, raw)
        size = args.integer("taille")
        count = args.integer("nombre")
        if size is not None and count is not None:
            raise InvalidArgument("fun.teams_size_or_count")
        if size is not None:
            count = max(TEAMS_MIN, -(-len(names) // size))
            if count > TEAMS_MAX:
                raise InvalidArgument("fun.teams_size_small", players=len(names), maximum=TEAMS_MAX, minimum=-(-len(names) // TEAMS_MAX))
        teams = split_teams(names, count or TEAMS_MIN, self.rng)
        body = "\n".join(f"**{ctx.t('fun.team_label', number=index)}** · {', '.join(team)}" for index, team in enumerate(teams, start=1))
        source = ctx.t("fun.teams_from_list") if raw else ctx.t("fun.teams_from_voice")
        await ctx.answer("", embeds=[self.fun_card(f"👥 {ctx.t('fun.teams_title')}", lines(source, body))], allowed=AllowedMentions.nobody())

    async def slash_number(self, ctx: Context, args: Args) -> None:
        low = args.integer("min")
        high = args.integer("max")
        first = 1 if low is None else low
        second = 100 if high is None else high
        low_bound, high_bound = min(first, second), max(first, second)
        value = self.rng.randint(low_bound, high_bound)
        await ctx.answer("", embeds=[self.fun_card(f"🔢 {ctx.t('fun.number_title')}", ctx.t("fun.number_text", low=low_bound, high=high_bound, value=value))])

    async def slash_hug(self, ctx: Context, args: Args) -> None:
        target = args.member("membre") or ctx.author_id
        if target == ctx.author_id:
            embed = self.fun_card(f"🤗 {ctx.t('fun.hug_title')}", ctx.t("fun.hug_self", author=f"<@{ctx.author_id}>"))
            await ctx.answer("", embeds=[embed], allowed=AllowedMentions.nobody())
            return
        embed = self.fun_card(f"🤗 {ctx.t('fun.hug_title')}", ctx.t("fun.hug_text", author=f"<@{ctx.author_id}>", target=f"<@{target}>"))
        await ctx.answer(f"<@{target}>", embeds=[embed], allowed=AllowedMentions.only_users(target))

    def poll_panel(self, poll: Poll) -> Panel:
        def t(key: str, **values: object) -> str:
            return self.guild_t(poll.guild_id, key, **values)

        counts = self.polls.counts(poll)
        total = sum(counts)
        voters = self.polls.voters(poll.poll_id) if poll.multiple else total
        rows: list[str] = []
        for index, answer in enumerate(poll.answers):
            share = 0 if voters == 0 else round(100 * counts[index] / voters)
            rows.append(f"**{index + 1}.** {answer}\n`{bar(counts[index], voters)}` {t('fun.poll_share', percent=share, count=counts[index])}")
        state = t("fun.poll_ends", time=f"<t:{poll.ends_at}:R>") if poll.open else t("fun.poll_ended")
        meta = t("fun.poll_meta_multiple", author=f"<@{poll.author_id}>", voters=voters, total=total) if poll.multiple else t("fun.poll_meta", author=f"<@{poll.author_id}>", total=total)
        short = len(poll.question) <= POLL_TITLE_MAX
        description = lines(None if short else f"**{poll.question}**", None if short else "", "\n\n".join(rows), "", meta, state)
        if not poll.open:
            footer = t("fun.poll_footer_closed")
        else:
            footer = t("fun.poll_footer_multiple" if poll.multiple else "fun.poll_footer")
        embed = card(f"📊 {poll.question if short else t('fun.poll_title')}", color=category_color("fun"), description=description, footer=footer)
        voters_button = button("secondary", public_id("poll", "voters", poll.poll_id), t("fun.poll_voters"), emoji="👥")
        if not poll.open:
            return Panel([embed]).with_rows(buttons(voters_button))
        vote_buttons = [button("secondary", public_id("poll", "vote", poll.poll_id, index), clip(answer, 70)) for index, answer in enumerate(poll.answers)]
        first = buttons(*vote_buttons[:5])
        second = buttons(*vote_buttons[5:])
        tools = buttons(voters_button, button("danger", public_id("poll", "close", poll.poll_id), t("fun.poll_close"), emoji="🔒"))
        return Panel([embed]).with_rows(first, second, tools)

    async def slash_poll(self, ctx: Context, args: Args) -> None:
        question = args.text("question") or ""
        raw = args.text("reponses") or ""
        answers = split_answers(raw)
        duration = args.duration("duree") or DURATION_DEFAULT
        await self.host.screen_text(ctx.guild_id, ctx.author_id, ctx.channel_id, question, *answers)
        await ctx.require_bot(POLL_BITS, ctx.channel_id)
        poll = self.polls.create(ctx.guild_id, ctx.channel_id, ctx.author_id, question, answers, duration, args.boolean("multiple") is True)
        panel = self.poll_panel(poll)
        try:
            sent = await self.outbox.send(ctx.channel_id, "", embeds=panel.embeds, components=panel.rows, allowed=AllowedMentions.nobody())
        except RcordApiError:
            self.polls.discard(poll.poll_id)
            raise
        self.polls.attach(poll.poll_id, sent["id"])
        await ctx.show(Panel([notice("success", ctx.t("fun.poll_published_title"), ctx.t("fun.poll_published_text", time=f"<t:{poll.ends_at}:R>"))]))

    def _poll(self, ctx: Context, parts: list[str]) -> Poll:
        poll = self.polls.poll(int(parts[0])) if parts and parts[0].isdigit() else None
        if poll is None or poll.guild_id != ctx.guild_id:
            raise InvalidArgument("fun.poll_unknown")
        return poll

    async def click_vote(self, ctx: Context, parts: list[str]) -> None:
        poll = self._poll(ctx, parts)
        choice = int(parts[1]) if len(parts) > 1 and parts[1].isdigit() else -1
        result = self.polls.vote(poll.poll_id, ctx.author_id, choice)
        self.refresher.mark(poll.poll_id)
        answer = clip(poll.answers[choice], 80)
        title = ctx.t(f"fun.vote_{result}")
        if poll.multiple:
            held = [f"**{clip(poll.answers[index], 80)}**" for index in self.polls.choices_of(poll.poll_id, ctx.author_id)]
            body = ctx.t("fun.vote_multiple_text", answers=", ".join(held)) if held else ctx.t("fun.vote_removed_text")
        else:
            body = ctx.t("fun.vote_removed_text") if result == "removed" else ctx.t("fun.vote_text", answer=answer)
        await ctx.answer("", embeds=[notice("info" if result == "removed" else "success", title, body)], ephemeral=True, allowed=AllowedMentions.nobody())

    async def click_voters(self, ctx: Context, parts: list[str]) -> None:
        poll = self._poll(ctx, parts)
        counts = self.polls.counts(poll)
        rows: list[str] = []
        for index, users in enumerate(self.polls.voters_of(poll)):
            names = ", ".join(f"<@{user}>" for user in users) if users else ctx.t("fun.poll_voters_none")
            more = counts[index] - len(users)
            rest = f" {ctx.t('fun.poll_voters_more', count=more)}" if more > 0 else ""
            rows.append(f"**{index + 1}. {clip(poll.answers[index], 80)}** ({counts[index]})\n{names}{rest}")
        embed = card(f"👥 {ctx.t('fun.poll_voters')}", color=category_color("fun"), description="\n\n".join(rows))
        await ctx.answer("", embeds=[embed], ephemeral=True, allowed=AllowedMentions.nobody())

    async def click_close(self, ctx: Context, parts: list[str]) -> None:
        poll = self._poll(ctx, parts)
        if ctx.author_id != poll.author_id and not await self.access.has_any(ctx.guild_id, ctx.author_id, (MANAGE_MESSAGES,)):
            raise MissingPermissions(MANAGE_MESSAGES, for_bot=False)
        closed = self.polls.close(poll.poll_id) or self.polls.poll(poll.poll_id) or poll
        self.refresher.forget(poll.poll_id)
        await ctx.replace(self.poll_panel(closed))

    async def edit_poll(self, poll: Poll) -> None:
        if poll.message_id is None:
            return
        panel = self.poll_panel(poll)
        try:
            await self.outbox.edit(poll.channel_id, poll.message_id, "", embeds=panel.embeds, components=panel.rows, allowed=AllowedMentions.nobody())
        except NotFoundError:
            self.polls.close(poll.poll_id)
        except RcordApiError as error:
            self.log.info("poll %s not refreshed: %s", poll.poll_id, error)

    async def sweep_polls(self) -> None:
        for poll in self.polls.due(int(self.clock()), POLL_CLOSE_BATCH):
            closed = self.polls.close(poll.poll_id)
            self.refresher.forget(poll.poll_id)
            if closed is not None:
                await self.edit_poll(closed)
        for poll_id in self.refresher.ready():
            self.refresher.done(poll_id)
            poll = self.polls.poll(poll_id)
            if poll is not None and poll.open:
                await self.edit_poll(poll)

    def duel_embed(self, duel: Duel, state: str, winner: str | None = None) -> EmbedBuilder:
        def t(key: str, **values: object) -> str:
            return self.guild_t(duel.guild_id, key, **values)

        challenger, opponent = f"<@{duel.challenger}>", f"<@{duel.opponent}>"
        if state == "pending":
            text = t("fun.duel_invite", challenger=challenger, opponent=opponent, time=int(DUEL_SECONDS // 60))
        elif state == "playing":
            played = [t("fun.duel_played", player=f"<@{player}>") for player in (duel.challenger, duel.opponent) if player in duel.moves]
            text = lines(t("fun.duel_choose", challenger=challenger, opponent=opponent), *played)
        elif state == "done":
            first, second = duel.moves[duel.challenger], duel.moves[duel.opponent]
            moves = t("fun.duel_moves", challenger=challenger, first=f"{MOVE_EMOJIS[first]} {t(f'fun.moves.{first}')}", opponent=opponent, second=f"{MOVE_EMOJIS[second]} {t(f'fun.moves.{second}')}")
            verdict = t("fun.duel_draw") if winner is None else t("fun.duel_winner", winner=f"<@{winner}>")
            text = lines(moves, verdict)
        else:
            text = t(f"fun.duel_{state}", challenger=challenger, opponent=opponent)
        return self.fun_card(f"✊✋✌️ {t('fun.duel_title')}", text)

    async def slash_rps(self, ctx: Context, args: Args) -> None:
        opponent = args.member("adversaire")
        move = args.text("coup")
        if opponent is None or opponent == self.access.guilds.bot_id:
            await self.solo(ctx, move)
            return
        if opponent == ctx.author_id:
            raise InvalidArgument("fun.duel_self")
        member = await self.access.guilds.member(ctx.guild_id, opponent)
        if member is None or member.bot:
            raise InvalidArgument("fun.duel_bot")
        if len(self.duels) >= DUELS_MAX:
            raise InvalidArgument("fun.duel_busy")
        duel = Duel(secrets.token_hex(4), ctx.guild_id, ctx.channel_id, ctx.author_id, opponent)
        self.duels[duel.key] = duel
        row = buttons(
            button("success", public_id("pfc", "accept", duel.key), ctx.t("fun.duel_accept")),
            button("danger", public_id("pfc", "refuse", duel.key), ctx.t("fun.duel_refuse")),
        )
        sent = await ctx.answer(f"<@{opponent}>", embeds=[self.duel_embed(duel, "pending")], components=[] if row is None else [row], allowed=AllowedMentions.only_users(opponent))
        duel.message_id = sent.get("id") or None
        self.expire_later(duel)

    async def solo(self, ctx: Context, move: str | None) -> None:
        if move is None:
            row = buttons(*(button("primary", ctx.pid("pfcs", "play", choice), ctx.t(f"fun.moves.{choice}"), emoji=MOVE_EMOJIS[choice]) for choice in MOVES))
            await ctx.answer("", embeds=[self.fun_card(f"✊✋✌️ {ctx.t('fun.solo_title')}", ctx.t("fun.solo_pick"))], components=[] if row is None else [row])
            return
        await ctx.answer("", embeds=[self.solo_result(ctx, move)])

    def solo_result(self, ctx: Context, move: str) -> EmbedBuilder:
        if move not in MOVES:
            raise InvalidArgument("errors.stale_button")
        mine = self.rng.choice(MOVES)
        result = outcome(move, mine)
        verdict = ctx.t("fun.solo_win" if result > 0 else "fun.solo_lose" if result < 0 else "fun.solo_draw")
        text = lines(ctx.t("fun.solo_moves", yours=f"{MOVE_EMOJIS[move]} {ctx.t(f'fun.moves.{move}')}", mine=f"{MOVE_EMOJIS[mine]} {ctx.t(f'fun.moves.{mine}')}"), verdict)
        return self.fun_card(f"✊✋✌️ {ctx.t('fun.solo_title')}", text)

    async def route_solo(self, ctx: Context, parts: list[str]) -> None:
        await ctx.update("", embeds=[self.solo_result(ctx, parts[0] if parts else "")], components=[])

    def expire_later(self, duel: Duel) -> None:
        phase = duel.phase

        async def expire() -> None:
            current = self.duels.get(duel.key)
            if current is None or current.phase != phase:
                return
            self.duels.pop(duel.key, None)
            await self.edit_duel(current, "expired")

        self.host.events.later("rps duel expiry", DUEL_SECONDS, expire)

    async def edit_duel(self, duel: Duel, state: str, winner: str | None = None) -> None:
        if duel.message_id is None:
            return
        try:
            await self.outbox.edit(duel.channel_id, duel.message_id, "", embeds=[self.duel_embed(duel, state, winner)], components=[], allowed=AllowedMentions.nobody())
        except RcordApiError as error:
            self.log.info("duel %s not edited: %s", duel.key, error)

    def _duel(self, parts: list[str]) -> Duel:
        duel = self.duels.get(parts[0]) if parts else None
        if duel is None:
            raise InvalidArgument("fun.duel_expired")
        return duel

    def moves_panel(self, duel: Duel) -> Panel:
        def t(key: str, **values: object) -> str:
            return self.guild_t(duel.guild_id, key, **values)

        row = buttons(*(button("primary", public_id("pfc", "play", duel.key, choice), t(f"fun.moves.{choice}"), emoji=MOVE_EMOJIS[choice]) for choice in MOVES))
        return Panel([self.duel_embed(duel, "playing")]).with_rows(row)

    async def click_accept(self, ctx: Context, parts: list[str]) -> None:
        duel = self.duels.get(parts[0]) if parts else None
        if duel is None:
            await ctx.update("", embeds=[self.fun_card(f"✊✋✌️ {ctx.t('fun.duel_title')}", ctx.t("fun.duel_expired"))], components=[])
            return
        if ctx.author_id != duel.opponent:
            raise InvalidArgument("fun.duel_not_invited")
        if duel.playing:
            raise InvalidArgument("fun.duel_started")
        duel.playing = True
        duel.phase += 1
        self.expire_later(duel)
        await ctx.replace(self.moves_panel(duel))

    async def click_refuse(self, ctx: Context, parts: list[str]) -> None:
        duel = self.duels.get(parts[0]) if parts else None
        if duel is None:
            await ctx.update("", embeds=[self.fun_card(f"✊✋✌️ {ctx.t('fun.duel_title')}", ctx.t("fun.duel_expired"))], components=[])
            return
        if ctx.author_id not in (duel.opponent, duel.challenger):
            raise InvalidArgument("fun.duel_not_invited")
        if duel.playing:
            raise InvalidArgument("fun.duel_started")
        self.duels.pop(duel.key, None)
        await ctx.update("", embeds=[self.duel_embed(duel, "refused" if ctx.author_id == duel.opponent else "cancelled")], components=[])

    async def click_play(self, ctx: Context, parts: list[str]) -> None:
        duel = self._duel(parts)
        move = parts[1] if len(parts) > 1 else ""
        if ctx.author_id not in (duel.challenger, duel.opponent):
            raise InvalidArgument("fun.duel_not_player")
        if not duel.playing or move not in MOVES:
            raise InvalidArgument("errors.stale_button")
        if ctx.author_id in duel.moves:
            raise InvalidArgument("fun.duel_already_played")
        duel.moves[ctx.author_id] = move
        await ctx.answer("", embeds=[notice("success", ctx.t("fun.duel_saved_title"), ctx.t("fun.duel_saved_text", move=f"{MOVE_EMOJIS[move]} {ctx.t(f'fun.moves.{move}')}"))], ephemeral=True)
        if len(duel.moves) < 2:
            if duel.message_id is not None:
                panel = self.moves_panel(duel)
                try:
                    await self.outbox.edit(duel.channel_id, duel.message_id, "", embeds=panel.embeds, components=panel.rows, allowed=AllowedMentions.nobody())
                except RcordApiError as error:
                    self.log.info("duel %s not edited: %s", duel.key, error)
            return
        self.duels.pop(duel.key, None)
        result = outcome(duel.moves[duel.challenger], duel.moves[duel.opponent])
        winner = None if result == 0 else duel.challenger if result > 0 else duel.opponent
        await self.edit_duel(duel, "done", winner)


def setup(host: Host) -> None:
    cog = FunCog(host)
    registry = host.registry
    registry.add(Command(("fun", "8ball"), cog.slash_ball, (Param("question", "text", required=True, max_length=BALL_QUESTION_MAX),), cooldown=3.0, dm=True))
    registry.add(Command(("fun", "choix"), cog.slash_choose, (Param("options", "text", required=True, max_length=CHOICES_TEXT_MAX),), cooldown=3.0, dm=True))
    registry.add(Command(("fun", "piece"), cog.slash_coin, (Param("nombre", "integer", min_value=1, max_value=COINS_MAX),), cooldown=3.0, dm=True))
    registry.add(Command(("fun", "de"), cog.slash_dice, (Param("faces", "integer", min_value=2, max_value=DICE_FACES_MAX), Param("nombre", "integer", min_value=1, max_value=DICE_MAX), Param("formule", "text", max_length=FORMULA_MAX)), cooldown=3.0, dm=True))
    team_params = (
        Param("nombre", "integer", min_value=TEAMS_MIN, max_value=TEAMS_MAX),
        Param("noms", "text", max_length=CHOICES_TEXT_MAX),
        Param("taille", "integer", min_value=1, max_value=TEAM_SIZE_MAX),
    )
    registry.add(Command(("fun", "equipes"), cog.slash_teams, team_params, cooldown=3.0, dm=True))
    registry.add(Command(("team",), cog.slash_teams, team_params, cooldown=3.0, dm=True))
    registry.add(Command(("fun", "nombre"), cog.slash_number, (Param("min", "integer", min_value=-NUMBER_LIMIT, max_value=NUMBER_LIMIT), Param("max", "integer", min_value=-NUMBER_LIMIT, max_value=NUMBER_LIMIT)), cooldown=3.0, dm=True))
    registry.add(Command(("fun", "calin"), cog.slash_hug, (Param("membre", "member", required=True),), cooldown=5.0))
    registry.add(
        Command(
            ("fun", "sondage"),
            cog.slash_poll,
            (
                Param("question", "text", required=True, max_length=QUESTION_MAX),
                Param("reponses", "text", required=True, max_length=POLL_ANSWERS_TEXT_MAX),
                Param("duree", "duration"),
                Param("multiple", "boolean"),
            ),
            cooldown=10.0,
        )
    )
    registry.add(Command(("fun", "pfc"), cog.slash_rps, (Param("adversaire", "member"), Param("coup", "word", choices=MOVES)), cooldown=5.0))
    registry.route("pfcs:play", cog.route_solo, answer="update")
    registry.public_route("poll:vote", cog.click_vote, answer="reply", cooldown=3.0)
    registry.public_route("poll:close", cog.click_close, answer="update", cooldown=3.0)
    registry.public_route("poll:voters", cog.click_voters, answer="reply", cooldown=3.0)
    registry.public_route("pfc:accept", cog.click_accept, answer="update", cooldown=3.0)
    registry.public_route("pfc:refuse", cog.click_refuse, answer="update", cooldown=3.0)
    registry.public_route("pfc:play", cog.click_play, answer="reply", cooldown=3.0)
    host.events.every("fun polls", POLL_SWEEP, cog.sweep_polls)
