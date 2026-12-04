from __future__ import annotations

import random
from dataclasses import dataclass, field
from typing import Final, cast

from .errors import InvalidArgument

RANKS: Final = ("A", "2", "3", "4", "5", "6", "7", "8", "9", "10", "J", "Q", "K")
SUITS: Final = ("♠", "♥", "♦", "♣")
DECKS: Final = 2
DEALER_STAND: Final = 17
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
    player: list[str] = field(default_factory=lambda: [])
    dealer: list[str] = field(default_factory=lambda: [])
    doubled: bool = False
    done: bool = False

    @classmethod
    def deal(cls, rng: random.Random) -> Blackjack:
        game = cls(new_deck(rng))
        game.player = [game.draw(), game.draw()]
        game.dealer = [game.draw(), game.draw()]
        if is_blackjack(game.player) or is_blackjack(game.dealer):
            game.done = True
        return game

    def draw(self) -> str:
        return self.deck.pop()

    def hit(self) -> None:
        if self.done:
            raise InvalidArgument("casino.game_over")
        self.player.append(self.draw())
        if hand_value(self.player) >= 21:
            self.stand()

    def can_double(self) -> bool:
        return not self.done and len(self.player) == 2 and not self.doubled

    def double(self) -> None:
        if not self.can_double():
            raise InvalidArgument("casino.double_refused")
        self.doubled = True
        self.player.append(self.draw())
        self.stand()

    def stand(self) -> None:
        if hand_value(self.player) <= 21:
            while hand_value(self.dealer) < DEALER_STAND:
                self.dealer.append(self.draw())
        self.done = True

    def outcome(self) -> str:
        player, dealer = hand_value(self.player), hand_value(self.dealer)
        if is_blackjack(self.player) and not is_blackjack(self.dealer):
            return "blackjack"
        if player > 21:
            return "bust"
        if is_blackjack(self.dealer) and not is_blackjack(self.player):
            return "lose"
        if dealer > 21 or player > dealer:
            return "win"
        if player == dealer:
            return "push"
        return "lose"

    def payout(self, stake: int) -> int:
        result = self.outcome()
        if result == "blackjack":
            return stake * 5 // 2
        if result == "win":
            return stake * 2
        if result == "push":
            return stake
        return 0

    def to_state(self) -> dict[str, object]:
        return {"deck": self.deck, "player": self.player, "dealer": self.dealer, "doubled": self.doubled, "done": self.done}

    @classmethod
    def from_state(cls, state: dict[str, object]) -> Blackjack:
        return cls(_cards(state.get("deck")), _cards(state.get("player")), _cards(state.get("dealer")), bool(state.get("doubled")), bool(state.get("done")))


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
