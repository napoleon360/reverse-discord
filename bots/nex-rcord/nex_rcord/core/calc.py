from __future__ import annotations

import math
import re
from collections.abc import Callable
from dataclasses import dataclass
from typing import Final, Literal

from .errors import InvalidArgument

CALC_MAX_CHARS: Final = 200
CALC_MAX_DEPTH: Final = 40
FACTORIAL_MAX: Final = 170
SIGNIFICANT: Final = 12
NOISE: Final = 1e-12
LIMIT: Final = 1e300
GROUPS: Final = "   "
TokenKind = Literal["number", "name", "op"]
_NUMBER = re.compile(r"(\d+(?:\.\d*)?|\.\d+)(?:[eE][+-]?\d+)?")
_THOUSANDS = re.compile(r"\d{1,3}(?:[   ]\d{3})+(?!\d)")
_NAME = re.compile(r"[a-zA-Zπτ][a-zA-Z0-9]*")
_ALIASES: Final[dict[str, str]] = {"×": "*", "÷": "/", "−": "-", "·": "*", "**": "^"}


def _round_half_away(value: float) -> float:
    return math.copysign(math.floor(abs(value) + 0.5), value)


def _snap(value: float) -> float:
    return 0.0 if abs(value) < NOISE else value


def _tangent(value: float) -> float:
    if abs(math.cos(value)) < NOISE:
        raise InvalidArgument("companion.calc_undefined", name="tan")
    return _snap(math.tan(value))


UNARY: Final[dict[str, Callable[[float], float]]] = {
    "sqrt": math.sqrt,
    "racine": math.sqrt,
    "cbrt": lambda value: math.copysign(abs(value) ** (1 / 3), value),
    "abs": lambda value: float(abs(value)),
    "round": _round_half_away,
    "arrondi": _round_half_away,
    "floor": lambda value: float(math.floor(value)),
    "ceil": lambda value: float(math.ceil(value)),
    "trunc": lambda value: float(math.trunc(value)),
    "sin": lambda value: _snap(math.sin(value)),
    "cos": lambda value: _snap(math.cos(value)),
    "tan": _tangent,
    "asin": math.asin,
    "acos": math.acos,
    "atan": math.atan,
    "ln": math.log,
    "log": math.log10,
    "log2": math.log2,
    "exp": math.exp,
}
VARIADIC: Final[dict[str, Callable[[list[float]], float]]] = {"min": lambda values: float(min(values)), "max": lambda values: float(max(values))}
CONSTANTS: Final[dict[str, float]] = {"pi": math.pi, "π": math.pi, "e": math.e, "tau": math.tau, "τ": math.tau}


@dataclass(frozen=True)
class Token:
    kind: TokenKind
    text: str
    value: float = 0.0
    operator: str = ""


def tokenize(source: str) -> list[Token]:
    tokens: list[Token] = []
    nesting: list[bool] = []
    index = 0
    while index < len(source):
        character = source[index]
        if character in GROUPS or character.isspace():
            index += 1
            continue
        if source.startswith("**", index):
            tokens.append(Token("op", "**", operator="^"))
            index += 2
            continue
        if character.isdigit() or character == ".":
            grouped = _THOUSANDS.match(source, index)
            found = _NUMBER.match(source, index)
            if found is None:
                raise InvalidArgument("companion.calc_number", text=source[index : index + 12])
            text = found.group(0)
            end = found.end()
            if grouped is not None and grouped.end() > end:
                text = grouped.group(0)
                end = grouped.end()
                tail = _NUMBER.match(source, end)
                if tail is not None and source[end] == ".":
                    text += tail.group(0)
                    end = tail.end()
            in_call = bool(nesting) and nesting[-1]
            if not in_call and end < len(source) - 1 and source[end] == "," and source[end + 1].isdigit():
                fraction = re.match(r"\d+", source[end + 1 :])
                assert fraction is not None
                text += "," + fraction.group(0)
                end += 1 + len(fraction.group(0))
            digits = "".join(char for char in text if char not in GROUPS).replace(",", ".")
            value = float(digits)
            if not math.isfinite(value) or abs(value) > LIMIT:
                raise InvalidArgument("companion.calc_big")
            tokens.append(Token("number", text, value))
            index = end
            continue
        named = _NAME.match(source, index)
        if named is not None:
            tokens.append(Token("name", named.group(0), operator=named.group(0).lower()))
            index = named.end()
            continue
        operator = _ALIASES.get(character, character)
        if operator == "(":
            nesting.append(bool(tokens) and tokens[-1].kind == "name")
        elif operator == ")" and nesting:
            nesting.pop()
        if operator in "+-*/^%()!,;":
            tokens.append(Token("op", character, operator="," if operator == ";" else operator))
            index += 1
            continue
        raise InvalidArgument("companion.calc_char", char=character)
    return tokens


class _Parser:
    def __init__(self, tokens: list[Token]) -> None:
        self.tokens = tokens
        self.position = 0
        self.depth = 0

    def peek(self, offset: int = 0) -> Token | None:
        index = self.position + offset
        return self.tokens[index] if index < len(self.tokens) else None

    def take(self, *operators: str) -> Token | None:
        token = self.peek()
        if token is not None and token.kind == "op" and token.operator in operators:
            self.position += 1
            return token
        return None

    def enter(self) -> None:
        self.depth += 1
        if self.depth > CALC_MAX_DEPTH:
            raise InvalidArgument("companion.calc_depth")

    def unexpected(self) -> InvalidArgument:
        token = self.peek()
        if token is None:
            return InvalidArgument("companion.calc_incomplete")
        return InvalidArgument("companion.calc_unexpected", text=token.text)

    def parse(self) -> float:
        if not self.tokens:
            raise InvalidArgument("companion.calc_empty")
        value = self.expression()
        if self.peek() is not None:
            raise self.unexpected()
        return value

    def expression(self) -> float:
        self.enter()
        value = self.term()
        while True:
            token = self.take("+", "-")
            if token is None:
                break
            right = self.term()
            value = value + right if token.operator == "+" else value - right
        self.depth -= 1
        return value

    def percent_follows(self) -> bool:
        following = self.peek(1)
        return following is None or (following.kind == "op" and following.operator in "+-*/^),")

    def term(self) -> float:
        value = self.unary()
        while True:
            token = self.peek()
            if token is None or token.kind != "op" or token.operator not in "*/%":
                return value
            if token.operator == "%" and self.percent_follows():
                return value
            self.position += 1
            right = self.unary()
            if token.operator in "/%" and right == 0:
                raise InvalidArgument("companion.calc_division_zero")
            value = value * right if token.operator == "*" else value / right if token.operator == "/" else math.fmod(value, right)

    def unary(self) -> float:
        sign = self.take("+", "-")
        if sign is None:
            return self.power()
        self.enter()
        value = self.unary()
        self.depth -= 1
        return -value if sign.operator == "-" else value

    def power(self) -> float:
        base = self.postfix()
        if self.take("^") is None:
            return base
        self.enter()
        exponent = self.unary()
        self.depth -= 1
        if base == 0 and exponent < 0:
            raise InvalidArgument("companion.calc_division_zero")
        if base < 0 and not float(exponent).is_integer():
            raise InvalidArgument("companion.calc_domain", name="^")
        try:
            return float(base**exponent)
        except OverflowError as error:
            raise InvalidArgument("companion.calc_big") from error

    def postfix(self) -> float:
        value = self.primary()
        while True:
            if self.take("!") is not None:
                if value < 0 or not value.is_integer() or value > FACTORIAL_MAX:
                    raise InvalidArgument("companion.calc_factorial", high=FACTORIAL_MAX)
                value = float(math.factorial(int(value)))
                continue
            token = self.peek()
            if token is not None and token.kind == "op" and token.operator == "%" and self.percent_follows():
                self.position += 1
                value /= 100
                continue
            return value

    def arguments(self, name: str) -> list[float]:
        if self.take("(") is None:
            raise InvalidArgument("companion.calc_call", name=name)
        values = [self.expression()]
        while self.take(",") is not None:
            values.append(self.expression())
        if self.take(")") is None:
            raise InvalidArgument("companion.calc_parens")
        return values

    def primary(self) -> float:
        token = self.peek()
        if token is None:
            raise InvalidArgument("companion.calc_incomplete")
        if token.kind == "number":
            self.position += 1
            return token.value
        if token.kind == "name":
            self.position += 1
            name = token.operator
            if name in UNARY:
                values = self.arguments(token.text)
                if len(values) != 1:
                    raise InvalidArgument("companion.calc_arity", name=token.text)
                try:
                    return float(UNARY[name](values[0]))
                except (ValueError, OverflowError) as error:
                    raise InvalidArgument("companion.calc_domain", name=token.text) from error
            if name in VARIADIC:
                return float(VARIADIC[name](self.arguments(token.text)))
            if name in CONSTANTS:
                return CONSTANTS[name]
            raise InvalidArgument("companion.calc_unknown_name", name=token.text)
        if self.take("(") is not None:
            value = self.expression()
            if self.take(")") is None:
                raise InvalidArgument("companion.calc_parens")
            return value
        raise self.unexpected()


def evaluate(source: str) -> float:
    cleaned = source.strip()
    if len(cleaned) > CALC_MAX_CHARS:
        raise InvalidArgument("companion.calc_long", limit=CALC_MAX_CHARS)
    value = _Parser(tokenize(cleaned)).parse()
    if not math.isfinite(value) or abs(value) > LIMIT:
        raise InvalidArgument("companion.calc_big")
    rounded = float(f"{value:.{SIGNIFICANT}g}")
    return 0.0 if rounded == 0 else rounded


def format_number(value: float, locale: str) -> str:
    magnitude = abs(value)
    if magnitude != 0 and (magnitude >= 1e15 or magnitude < 1e-6):
        mantissa, exponent = f"{value:.6e}".split("e")
        mantissa = mantissa.rstrip("0").rstrip(".")
        shown = f"{mantissa}e{int(exponent)}"
        return shown.replace(".", ",") if locale == "fr" else shown
    text = f"{value:,.8f}".rstrip("0").rstrip(".")
    if locale == "fr":
        return text.replace(",", " ").replace(".", ",")
    return text
