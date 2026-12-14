from __future__ import annotations

import json
import unittest
from pathlib import Path
from typing import Any, cast

from nex_rcord.core.automod import mention_count
from nex_rcord.core.mention_scan import live_mentions, valid_http_url
from nex_rcord.core.mentions import AllowedMentions, neutralize

PROTOCOL = Path(__file__).resolve().parents[3] / "docs" / "protocol"


def load(name: str) -> Any:
    return json.loads((PROTOCOL / name).read_text(encoding="utf-8"))


def label(token: str) -> str:
    if token.startswith("<@&"):
        return f"r:{token[3:-1]}"
    if token.startswith("<@"):
        return f"u:{token[2:-1]}"
    return token[1:]


def open_ats(text: str) -> list[int]:
    found: list[int] = []
    for index, char in enumerate(text):
        run = 0
        while char == "@" and run < index and text[index - run - 1] == "\\":
            run += 1
        if char == "@" and run % 2 == 0:
            found.append(index)
    return found


class SharedMentionTableTests(unittest.TestCase):
    def test_bots_count_exactly_the_live_mentions_of_the_shared_table(self) -> None:
        table = cast(dict[str, list[dict[str, Any]]], load("mentions-cases.json"))
        for case in table["cases"]:
            with self.subTest(case["name"]):
                stored = cast(str, case["stored"])
                live = [label(token) for token in cast(list[str], case["live"])]
                found = [entry for entry in live_mentions(stored) if not entry.startswith("c:")]
                self.assertEqual(list(dict.fromkeys(found)), live)
                self.assertEqual(mention_count(stored), len(live))

    def test_the_scan_agrees_with_the_renderer_on_the_shared_corpus(self) -> None:
        corpus = cast(list[dict[str, Any]], load("mentions-corpus.json"))
        self.assertGreaterEqual(len(corpus), 1000)
        for entry in corpus:
            self.assertEqual(live_mentions(cast(str, entry["text"])), entry["live"], entry["text"])

    def test_escaped_and_hidden_mentions_are_not_counted(self) -> None:
        self.assertEqual(mention_count("\\<@1> \\<@&2> \\@everyone `<@3>` [<@4>](https://exemple.fr) https://exemple.fr/@here"), 0)
        self.assertEqual(mention_count("\\\\<@1> ||<@&2>|| > @everyone"), 3)
        self.assertEqual(mention_count("<@!1>"), 0)

    def test_addresses_are_checked_like_a_browser(self) -> None:
        for good in ("https://exemple.fr/a", "http://127.0.0.1:8080", "https://[::1]/", "https://a@b.fr", "https://xn--caf-dma.fr"):
            self.assertTrue(valid_http_url(good), good)
        for bad in ("https://[", "https://a:b", "https://exemple.fr:99999", "https://1.2.3.999", "ftp://exemple.fr", "https://a@"):
            self.assertFalse(valid_http_url(bad), bad)

    def test_text_cleaned_for_nobody_holds_no_live_mention_whatever_the_backslashes(self) -> None:
        table = cast(dict[str, Any], load("mentions-cases.json"))
        users = {cast(str, entry["id"]): cast(str, entry["username"]) for entry in table["directory"]["users"]}
        roles = {cast(str, entry["id"]): cast(str, entry["name"]) for entry in table["directory"]["roles"]}
        texts = [cast(str, case[key]) for case in table["cases"] for key in ("typed", "stored")]
        texts += [cast(str, entry["text"]) for entry in cast(list[dict[str, Any]], load("mentions-corpus.json"))]
        texts += ["\\" * slashes + tail for slashes in range(6) for tail in ("@everyone", "@here", "<@11>", "<@&20>", "@bob", "<@&1>")]
        for text in texts:
            cleaned = neutralize(text, AllowedMentions.nobody(), roles, users)
            self.assertEqual([entry for entry in live_mentions(cleaned) if not entry.startswith("c:")], [], f"{text!r} -> {cleaned!r}")
            self.assertEqual(open_ats(cleaned), [], f"{text!r} -> {cleaned!r}")

    def test_an_allowed_broadcast_after_an_escaped_backslash_stays_live(self) -> None:
        self.assertEqual(live_mentions(neutralize("\\\\@everyone", AllowedMentions(everyone=True))), ["everyone"])
        self.assertEqual(live_mentions(neutralize("\\@everyone", AllowedMentions(everyone=True))), [])
        self.assertEqual(neutralize("\\\\@here", AllowedMentions.nobody()), "\\\\\\@here")


if __name__ == "__main__":
    unittest.main()
