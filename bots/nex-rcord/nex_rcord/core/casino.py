from __future__ import annotations

import random
from dataclasses import dataclass, field
from typing import Final, cast

from .errors import InvalidArgument

RANKS: Final = ("A", "2", "3", "4", "5", "6", "7", "8", "9", "10", "J", "Q", "K")
SUITS: Final = ("♠", "♥", "♦", "♣")
DECKS: Final = 2
DEALER_STAND: Final = 17
HANDS_MAX: Final = 2
RED_NUMBERS: Final = frozenset({1, 3, 5, 7, 9, 12, 14, 16, 18, 19, 21, 23, 25, 27, 30, 32, 34, 36})
ROULETTE_BETS: Final[dict[str, int]] = {"rouge": 2, "noir": 2, "pair": 2, "impair": 2, "manque": 2, "passe": 2}
NUMBER_PAYOUT: Final = 36
SLOT_SYMBOLS: Final[tuple[tuple[str, int, int], ...]] = (
    ("\U0001F352", 30, 5),
    ("\U0001F34B", 25, 10),
    ("\U0001F514", 18, 15),
    ("⭐", 12, 25),
    ("\U0001F48E", 8, 50),
    ("7️⃣", 4, 100),
)
CHERRY: Final = SLOT_SYMBOLS[0][0]
CHERRY_PAIR: Final = 2
COIN_SIDES: Final = ("pile", "face")
HORSES: Final = ("\U0001F40E", "\U0001F984", "\U0001F993", "\U0001F98C", "\U0001F42A", "\U0001F999")
RACE_LENGTH: Final = 20
RACE_STEPS: Final = 5
RACE_PAYOUT: Final = 5
FINISH: Final = "\U0001F3C1"
TRACK: Final = "·"


def card_value(card: str) -> int:
    rank = card[:-1]
    if rank == "A":
        return 11
    if rank in {"J", "Q", "K"}:
        return 10
    return int(rank)


def hand_value(cards: list[str]) -> int:
    total = sum(card_value(card) for card in cards)
    aces = sum(1 for card in cards if card.startswith("A"))
    while total > 21 and aces:
        total -= 10
        aces -= 1
    return total


def is_blackjack(cards: list[str]) -> bool:
    return len(cards) == 2 and hand_value(cards) == 21


def new_deck(rng: random.Random) -> list[str]:
    deck = [rank + suit for _ in range(DECKS) for suit in SUITS for rank in RANKS]
    rng.shuffle(deck)
    return deck


@dataclass
class Blackjack:
    deck: list[str]
    hands: list[list[str]] = field(default_factory=lambda: [[]])
    dealer: list[str] = field(default_factory=lambda: [])
    doubled: list[bool] = field(default_factory=lambda: [False])
    active: int = 0
    done: bool = False

    @classmethod
    def deal(cls, rng: random.Random) -> Blackjack:
        game = cls(new_deck(rng))
        game.hands = [[game.draw(), game.draw()]]
        game.dealer = [game.draw(), game.draw()]
        if is_blackjack(game.player) or is_blackjack(game.dealer):
            game.done = True
        return game

    @property
    def player(self) -> list[str]:
        return self.hands[self.active]

    @property
    def is_split(self) -> bool:
        return len(self.hands) > 1

    def draw(self) -> str:
        return self.deck.pop()

    def hit(self) -> None:
        if self.done:
            raise InvalidArgument("casino.game_over")
        self.player.append(self.draw())
        if hand_value(self.player) >= 21:
            self.stand()

    def can_double(self) -> bool:
        return not self.done and len(self.player) == 2 and not self.doubled[self.active]

    def double(self) -> None:
        if not self.can_double():
            raise InvalidArgument("casino.double_refused")
        self.doubled[self.active] = True
        self.player.append(self.draw())
        self.stand()

    def can_split(self) -> bool:
        return not self.done and not self.is_split and len(self.player) == 2 and card_value(self.player[0]) == card_value(self.player[1])

    def split(self) -> None:
        if not self.can_split():
            raise InvalidArgument("casino.split_refused")
        first, second = self.player
        self.hands = [[first, self.draw()], [second, self.draw()]]
        self.doubled = [False, False]
        self.active = 0
        if first.startswith("A"):
            self.finish()
        elif hand_value(self.player) >= 21:
            self.stand()

    def stand(self) -> None:
        while self.active < len(self.hands) - 1:
            self.active += 1
            if hand_value(self.player) < 21:
                return
        self.finish()

    def finish(self) -> None:
        if any(hand_value(hand) <= 21 for hand in self.hands):
            while hand_value(self.dealer) < DEALER_STAND:
                self.dealer.append(self.draw())
        self.done = True

    def abandon(self) -> None:
        if not self.done:
            self.finish()

    def stakes(self, stake: int) -> list[int]:
        return [stake * 2 if doubled else stake for doubled in self.doubled]

    def outcome_of(self, index: int) -> str:
        hand = self.hands[index]
        player, dealer = hand_value(hand), hand_value(self.dealer)
        natural = not self.is_split and is_blackjack(hand)
        if natural and not is_blackjack(self.dealer):
            return "blackjack"
        if player > 21:
            return "bust"
        if is_blackjack(self.dealer) and not natural:
            return "lose"
        if dealer > 21 or player > dealer:
            return "win"
        if player == dealer:
            return "push"
        return "lose"

    def outcome(self) -> str:
        return self.outcome_of(0)

    def payout_of(self, index: int, stake: int) -> int:
        result = self.outcome_of(index)
        wagered = self.stakes(stake)[index]
        if result == "blackjack":
            return wagered * 5 // 2
        if result == "win":
            return wagered * 2
        if result == "push":
            return wagered
        return 0

    def payout(self, stake: int) -> int:
        return sum(self.payout_of(index, stake) for index in range(len(self.hands)))

    def to_state(self) -> dict[str, object]:
        return {"deck": self.deck, "hands": self.hands, "dealer": self.dealer, "doubled": self.doubled, "active": self.active, "done": self.done}

    @classmethod
    def from_state(cls, state: dict[str, object]) -> Blackjack:
        raw_hands = state.get("hands")
        if isinstance(raw_hands, list) and raw_hands:
            hands = [_cards(entry) for entry in cast("list[object]", raw_hands)][:HANDS_MAX]
            raw_doubled = state.get("doubled")
            flags = [bool(entry) for entry in cast("list[object]", raw_doubled)] if isinstance(raw_doubled, list) else []
            doubled = [index < len(flags) and flags[index] for index in range(len(hands))]
        else:
            hands = [_cards(state.get("player"))]
            doubled = [state.get("doubled") is True]
        raw_active = state.get("active")
        active = raw_active if isinstance(raw_active, int) and not isinstance(raw_active, bool) and 0 <= raw_active < len(hands) else 0
        return cls(_cards(state.get("deck")), hands, _cards(state.get("dealer")), doubled, active, bool(state.get("done")))


def _cards(value: object) -> list[str]:
    if not isinstance(value, list):
        return []
    return [str(entry) for entry in cast("list[object]", value)]


def roulette_spin(rng: random.Random) -> int:
    return rng.randrange(37)


def roulette_color(number: int) -> str:
    if number == 0:
        return "vert"
    return "rouge" if number in RED_NUMBERS else "noir"


def parse_roulette_bet(raw: str) -> str:
    text = raw.strip().lower()
    if text in ROULETTE_BETS:
        return text
    if text.isdigit() and 0 <= int(text) <= 36:
        return str(int(text))
    raise InvalidArgument("casino.roulette_bet_invalid", bet=raw.strip()[:20])


def roulette_multiplier(bet: str, number: int) -> int:
    if bet.isdigit():
        return NUMBER_PAYOUT if int(bet) == number else 0
    if number == 0:
        return 0
    wins = {
        "rouge": number in RED_NUMBERS,
        "noir": number not in RED_NUMBERS,
        "pair": number % 2 == 0,
        "impair": number % 2 == 1,
        "manque": number <= 18,
        "passe": number >= 19,
    }
    return ROULETTE_BETS[bet] if wins[bet] else 0


def slot_spin(rng: random.Random) -> tuple[str, str, str]:
    symbols = [symbol for symbol, _, _ in SLOT_SYMBOLS]
    weights = [weight for _, weight, _ in SLOT_SYMBOLS]
    first, second, third = rng.choices(symbols, weights=weights, k=3)
    return first, second, third


def slot_multiplier(reels: tuple[str, str, str]) -> int:
    first, second, third = reels
    if first == second == third:
        return next(payout for symbol, _, payout in SLOT_SYMBOLS if symbol == first)
    if reels.count(CHERRY) == 2:
        return CHERRY_PAIR
    return 0


def slot_expectation() -> float:
    total = sum(weight for _, weight, _ in SLOT_SYMBOLS)
    chances = {symbol: weight / total for symbol, weight, _ in SLOT_SYMBOLS}
    triples = sum(chances[symbol] ** 3 * payout for symbol, _, payout in SLOT_SYMBOLS)
    cherry = chances[CHERRY]
    pair = 3 * cherry**2 * (1 - cherry)
    return triples + pair * CHERRY_PAIR


def coin_flip(rng: random.Random) -> str:
    return rng.choice(COIN_SIDES)


@dataclass(frozen=True)
class Race:
    winner: int
    frames: tuple[tuple[int, ...], ...]


def plan_race(rng: random.Random, horses: int = len(HORSES), steps: int = RACE_STEPS) -> Race:
    winner = rng.randrange(horses)
    finals = [rng.randint(RACE_LENGTH - 7, RACE_LENGTH - 1) for _ in range(horses)]
    finals[winner] = RACE_LENGTH
    frames: list[tuple[int, ...]] = []
    for step in range(1, steps + 1):
        frame: list[int] = []
        for horse in range(horses):
            target = finals[horse] * step // steps
            jitter = 0 if step == steps else rng.randint(-2, 2)
            frame.append(max(0, min(RACE_LENGTH - 1 if step < steps else RACE_LENGTH, target + jitter)))
        frames.append(tuple(frame))
    return Race(winner, tuple(frames))


def race_track(positions: tuple[int, ...]) -> list[str]:
    rows: list[str] = []
    for horse, position in enumerate(positions):
        rows.append(f"`{horse + 1}` {FINISH}{TRACK * (RACE_LENGTH - position)}{HORSES[horse]}{TRACK * position}")
    return rows
