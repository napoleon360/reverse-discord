from __future__ import annotations

import unittest

from nex_rcord.core.errors import InvalidArgument
from nex_rcord.core.parsers import TIMEOUT_DEFAULT, Threshold, fmt_dur, format_thresholds, member_id, parse_dur, parse_thresholds, truncate

ALICE = "123456789012345678"


class Durations(unittest.TestCase):
    def test_simple_units(self) -> None:
        cases = {"10s": 10, "15m": 900, "2h": 7200, "3d": 259_200, "3j": 259_200, "1w": 604_800, "2sem": 1_209_600, "90": None, "": None}
        for text, expected in cases.items():
            self.assertEqual(parse_dur(text), expected, text)

    def test_compound_and_spelled_out(self) -> None:
        self.assertEqual(parse_dur("1h30m"), 5400)
        self.assertEqual(parse_dur("1h30"), 5400)
        self.assertEqual(parse_dur("2jours"), 172_800)
        self.assertEqual(parse_dur("45min"), 2700)
        self.assertEqual(parse_dur("1D2H"), 93_600)

    def test_rejects_garbage(self) -> None:
        for text in ("abc", "10x", "h", "1h-", "-5m", "1h 30m extra", "99999999d"):
            self.assertIsNone(parse_dur(text), text)

    def test_formatting(self) -> None:
        self.assertEqual(fmt_dur(93_600, "fr"), "1 j 2 h")
        self.assertEqual(fmt_dur(86_400, "en"), "1 d")
        self.assertEqual(fmt_dur(3_661, "fr"), "1 h 1 min 1 s")
        self.assertEqual(fmt_dur(parse_dur("1h30") or 0, "fr"), "1 h 30 min")


class Tokens(unittest.TestCase):
    def test_mentions_and_raw_ids(self) -> None:
        self.assertEqual(member_id(f"<@{ALICE}>"), ALICE)
        self.assertEqual(member_id(f"<@!{ALICE}>"), ALICE)
        self.assertEqual(member_id(ALICE), ALICE)
        self.assertIsNone(member_id("12345"))
        self.assertIsNone(member_id(f"<@&{ALICE}>"))

    def test_slash_durations_read_minutes_hours_and_days(self) -> None:
        self.assertEqual([parse_dur(text) for text in ("10m", "2h", "7d")], [600, 7200, 604_800])

    def test_truncate_adds_an_ellipsis(self) -> None:
        self.assertEqual(truncate("abcdef", 4), "abc" + chr(0x2026))
        self.assertEqual(truncate("abc", 4), "abc")


class Thresholds(unittest.TestCase):
    def test_sorted_with_both_separators(self) -> None:
        parsed = parse_thresholds("7:ban; 3:timeout:1h, 5:kick")
        self.assertEqual(parsed, [Threshold(3, "timeout", 3600), Threshold(5, "kick"), Threshold(7, "ban")])
        self.assertEqual(format_thresholds(parsed), "3:timeout:1h, 5:kick, 7:ban")

    def test_aliases_and_defaults(self) -> None:
        parsed = parse_thresholds("2:mute, 4:bannissement:7j, 3:expulsion")
        self.assertEqual(parsed, [Threshold(2, "timeout", TIMEOUT_DEFAULT), Threshold(3, "kick"), Threshold(4, "ban", 604_800)])

    def test_none_clears(self) -> None:
        for text in ("aucun", "none", "off", "  "):
            self.assertEqual(parse_thresholds(text), [])

    def test_refusals(self) -> None:
        cases = {
            "0:kick": "thresholds.zero",
            "3:kick, 3:ban": "thresholds.duplicate",
            "3:explose": "thresholds.bad_action",
            "3:kick:1h": "thresholds.kick_duration",
            "3:timeout:30j": "thresholds.timeout_range",
            "3:timeout:5s": "thresholds.timeout_range",
            "3:ban:10s": "thresholds.ban_range",
            "3:ban:demain": "thresholds.bad_duration",
            "trois:kick": "thresholds.bad_part",
            "3:kick,,5:ban": "thresholds.empty_part",
            "-1:kick": "thresholds.bad_part",
            ", ".join(f"{count}:kick" for count in range(1, 12)): "thresholds.too_many",
        }
        for text, key in cases.items():
            with self.assertRaises(InvalidArgument, msg=text) as caught:
                parse_thresholds(text)
            self.assertEqual(caught.exception.key, key, text)


if __name__ == "__main__":
    unittest.main()
