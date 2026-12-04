from __future__ import annotations

import hashlib
import hmac
import random
import secrets
import unicodedata
from dataclasses import dataclass

from .i18n import LOCALES, Catalog

ALPHABET = "ABCDEFGHJKMNPRSTUVWXYZ2345679"
CODE_LENGTH = 6
CHALLENGE_SECONDS = 120
ANSWER_MAX = 40
SENTENCES = 8
ORDINALS = 5


def new_code(rng: random.Random | None = None) -> str:
    chooser = rng or secrets.SystemRandom()
    return "".join(chooser.choice(ALPHABET) for _ in range(CODE_LENGTH))


def new_salt() -> str:
    return secrets.token_hex(8)


def digest(canonical: str, salt: str) -> str:
    return hashlib.sha256(f"{salt}:{canonical}".encode()).hexdigest()


def same(answer_digest: str, expected: str) -> bool:
    return hmac.compare_digest(answer_digest, expected)


def code_canonical(answer: str) -> str:
    return "".join(char for char in answer.upper() if char.isalnum())


def _plain(text: str) -> str:
    stripped = "".join(char for char in unicodedata.normalize("NFKD", text) if not unicodedata.combining(char))
    return "".join(char for char in stripped.casefold() if char.isalnum())


def number_words(catalog: Catalog, locale: str) -> list[str]:
    return [word.strip() for word in catalog.text(locale, "captcha.number_words").split(",")]


def text_canonical(answer: str, catalog: Catalog) -> str:
    plain = _plain(answer)
    for locale in LOCALES:
        for value, word in enumerate(number_words(catalog, locale)):
            if plain == _plain(word):
                return str(value)
    return plain


@dataclass(frozen=True)
class TextChallenge:
    question: str
    canonical: str


def text_challenge(catalog: Catalog, locale: str, rng: random.Random | None = None) -> TextChallenge:
    chooser = rng or secrets.SystemRandom()
    words = number_words(catalog, locale)
    kind = chooser.choice(("sum", "difference", "word"))
    if kind == "sum":
        first = chooser.randint(1, 9)
        second = chooser.randint(1, 9)
        return TextChallenge(catalog.text(locale, "captcha.question_sum", a=words[first], b=words[second]), str(first + second))
    if kind == "difference":
        first = chooser.randint(6, 15)
        second = chooser.randint(1, first - 1)
        return TextChallenge(catalog.text(locale, "captcha.question_difference", a=words[first], b=words[second]), str(first - second))
    sentence = catalog.text(locale, f"captcha.sentence_{chooser.randint(1, SENTENCES)}")
    position = chooser.randint(1, ORDINALS)
    ordinal = [word.strip() for word in catalog.text(locale, "captcha.ordinal_words").split(",")][position - 1]
    target = sentence.split()[position - 1]
    return TextChallenge(catalog.text(locale, "captcha.question_word", ordinal=ordinal, sentence=sentence), text_canonical(target, catalog))
