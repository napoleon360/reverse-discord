from __future__ import annotations

import json
import unittest
from pathlib import Path
from typing import Any, cast

from nex_rcord.core.automod import mention_count
from nex_rcord.core.mention_scan import live_mentions, valid_http_url

PROTOCOL = Path(__file__).resolve().parents[3] / "docs" / "protocol"


def load(name: str) -> Any:
    return json.loads((PROTOCOL / name).read_text(encoding="utf-8"))


def label(token: str) -> str:
    if token.startswith("<@&"):
        return f"r:{token[3:-1]}"
    if token.startswith("<@"):
        return f"u:{token[2:-1]}"
    return token[1:]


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


if __name__ == "__main__":
    unittest.main()
