from __future__ import annotations

import dataclasses
import datetime as dt
import http.server
import json
import random
import socket
import threading
import unittest
import zoneinfo
from typing import Any, ClassVar, cast

from rcord_bot import Permissions, RcordApiError
from rcord_bot.models import Message

from nex_rcord.cogs.help import ALIASES
from nex_rcord.core.ai import RESPONSE_MAX_BYTES, AiUnavailable, Engine, consult, engine_from, post_pinned
from nex_rcord.core.calc import evaluate, format_number
from nex_rcord.core.community import ZoneBook
from nex_rcord.core.companion import ZONE_FAVOURITES, available_zones, busiest_hour, find_zone, parse_timer, parse_when, per_day, reminder_due, roll_formula, slot_of, summarize, zone_choices
from nex_rcord.core.companion_store import CompanionStore
from nex_rcord.core.errors import InvalidArgument
from nex_rcord.core.events import VoiceChange
from nex_rcord.core.guilds import ChannelInfo, VoiceMember

from .slash import CHANNEL, Panels
from .support import CHIEF, GUILD, MEMBER, OTHER, OWNER

PARIS_WINTER = dt.timezone(dt.timedelta(hours=1))
KOLKATA = dt.timezone(dt.timedelta(hours=5, minutes=30))
NOON_UTC = 1_800_000_000 - 1_800_000_000 % 86_400 + 12 * 3_600
ZONE_NAMES = frozenset({"Asia/Kolkata", "America/New_York", "Europe/Paris"})


def missing_loader(name: str) -> dt.tzinfo:
    raise zoneinfo.ZoneInfoNotFoundError(name)


def fake_loader(name: str) -> dt.tzinfo:
    return KOLKATA if name == "Asia/Kolkata" else PARIS_WINTER


def cog_of(panels: Panels, path: tuple[str, ...]) -> Any:
    command = panels.registry.command(path)
    assert command is not None
    return getattr(command.handler, "__self__")


def local(moment: int, zone: dt.tzinfo) -> dt.datetime:
    return dt.datetime.fromtimestamp(moment, dt.timezone.utc).astimezone(zone)


def failure_key(action: Any) -> str:
    try:
        action()
    except InvalidArgument as error:
        return error.key
    raise AssertionError("no InvalidArgument raised")


class Moments(unittest.TestCase):
    def test_e02_remind_clock_and_duration_tokens(self) -> None:
        self.assertEqual(reminder_due(NOON_UTC, PARIS_WINTER, "1h30", None), NOON_UTC + 5_400)
        self.assertEqual(parse_timer("1h30"), 5_400)
        due = reminder_due(NOON_UTC, PARIS_WINTER, None, "1h30")
        self.assertEqual((local(due, PARIS_WINTER).hour, local(due, PARIS_WINTER).minute), (1, 30))
        self.assertEqual(failure_key(lambda: reminder_due(NOON_UTC, PARIS_WINTER, "1h", "9h")), "companion.remind_one_of")
        self.assertEqual(failure_key(lambda: reminder_due(NOON_UTC, PARIS_WINTER, None, None)), "companion.remind_one_of")
        self.assertEqual(failure_key(lambda: reminder_due(NOON_UTC, PARIS_WINTER, "30s", None)), "companion.remind_range")

    def test_e03_bare_hour_is_a_clock_time(self) -> None:
        late = parse_when("23h", NOON_UTC, PARIS_WINTER)
        self.assertEqual(local(late, PARIS_WINTER).date(), local(NOON_UTC, PARIS_WINTER).date())
        self.assertEqual((local(late, PARIS_WINTER).hour, local(late, PARIS_WINTER).minute), (23, 0))
        evening = parse_when("18h30", NOON_UTC, PARIS_WINTER)
        self.assertEqual((local(evening, PARIS_WINTER).hour, local(evening, PARIS_WINTER).minute), (18, 30))
        morning = parse_when("9h", NOON_UTC, PARIS_WINTER)
        self.assertEqual(local(morning, PARIS_WINTER).date(), local(NOON_UTC, PARIS_WINTER).date() + dt.timedelta(days=1))

    def test_e04_out_of_range_hour_is_refused(self) -> None:
        for text in ("25h", "23h60", "13pm", "0am"):
            self.assertEqual(failure_key(lambda text=text: parse_when(text, NOON_UTC, PARIS_WINTER)), "companion.bad_hour", text)
        self.assertEqual(failure_key(lambda: parse_when("demain", NOON_UTC, PARIS_WINTER)), "companion.moment_needs_time")
        self.assertEqual(failure_key(lambda: parse_when("31/02 10h", NOON_UTC, PARIS_WINTER)), "community.impossible_moment")

    def test_e05_english_moments(self) -> None:
        self.assertEqual(parse_when("in 2h", NOON_UTC, PARIS_WINTER), NOON_UTC + 7_200)
        self.assertEqual(parse_when("dans 2h", NOON_UTC, PARIS_WINTER), NOON_UTC + 7_200)
        tomorrow = parse_when("tomorrow 9am", NOON_UTC, PARIS_WINTER)
        self.assertEqual(local(tomorrow, PARIS_WINTER).date(), local(NOON_UTC, PARIS_WINTER).date() + dt.timedelta(days=1))
        self.assertEqual(local(tomorrow, PARIS_WINTER).hour, 9)
        night = parse_when("9pm", NOON_UTC, PARIS_WINTER)
        self.assertEqual(local(night, PARIS_WINTER).hour, 21)
        french = parse_when("demain à 9h15", NOON_UTC, PARIS_WINTER)
        self.assertEqual((local(french, PARIS_WINTER).hour, local(french, PARIS_WINTER).minute), (9, 15))

    def test_e17_clock_fields_are_bounded(self) -> None:
        for text in ("0:61", "1:61:00", "99:00", "1:5"):
            self.assertEqual(failure_key(lambda text=text: parse_timer(text)), "companion.bad_clock_duration", text)
        self.assertEqual(parse_timer("1:30"), 90)
        self.assertEqual(parse_timer("1:00:00"), 3_600)
        self.assertEqual(failure_key(lambda: parse_timer("4s")), "companion.timer_range")
        self.assertEqual(failure_key(lambda: parse_timer("25h")), "companion.timer_range")

    def test_e18_minutes_after_hours_are_bounded(self) -> None:
        self.assertEqual(failure_key(lambda: parse_timer("1h90")), "errors.bad_duration")
        self.assertEqual(parse_timer("1h59"), 7_140)

    def test_e19_city_names_resolve_from_the_zone_database(self) -> None:
        book = ZoneBook(fake_loader)
        self.assertEqual(find_zone(book, ZONE_NAMES, "Kolkata")[0], "Asia/Kolkata")
        self.assertEqual(find_zone(book, ZONE_NAMES, "new york")[0], "America/New_York")
        self.assertEqual(find_zone(book, ZONE_NAMES, "Asia/Kolkata")[0], "Asia/Kolkata")
        self.assertEqual(failure_key(lambda: find_zone(book, ZONE_NAMES, "Atlantide")), "community.zone_unknown")

    def test_j51e_zone_names_are_read_whatever_their_case_spacing_or_accents(self) -> None:
        book = ZoneBook(fake_loader)
        for raw in ("america/new_york", "America / New York", "AMERICA/NEW YORK", "  new_york ", "New-York"):
            self.assertEqual(find_zone(book, ZONE_NAMES, raw)[0], "America/New_York", raw)
        self.assertEqual(find_zone(book, ZONE_NAMES, "asia/kolkata")[0], "Asia/Kolkata")
        for raw in ("Mars/Olympus", "../etc/passwd", "/etc/localtime", "europe/../paris", "x" * 65, ""):
            self.assertEqual(failure_key(lambda: find_zone(book, ZONE_NAMES, raw)), "community.zone_unknown", raw)
        self.assertEqual(failure_key(lambda: find_zone(ZoneBook(missing_loader), frozenset(), "Paris")), "community.zone_no_database")

    def test_j51e_zone_suggestions_rank_exact_cities_first_and_show_the_local_time(self) -> None:
        book = ZoneBook(fake_loader)
        choices = zone_choices(book, ZONE_NAMES, "kol", 0.0)
        self.assertEqual([value for _, value in choices], ["Asia/Kolkata"])
        self.assertRegex(choices[0][0], r"^Asia/Kolkata · \d\d:\d\d$")
        self.assertEqual(zone_choices(book, ZONE_NAMES, "new york", 0.0)[0][1], "America/New_York")
        self.assertEqual(zone_choices(book, ZONE_NAMES, "zzz", 0.0), [])
        self.assertLessEqual(len(zone_choices(book, ZONE_NAMES, "a", 0.0, 2)), 2)
        self.assertTrue(all(value in ZONE_NAMES for _, value in zone_choices(book, ZONE_NAMES, "", 0.0)))

    def test_j51e_the_bundled_database_knows_every_suggested_zone(self) -> None:
        names = available_zones()
        self.assertGreater(len(names), 300)
        self.assertEqual([zone for zone in ZONE_FAVOURITES if zone not in names], [])
        self.assertFalse(any(name.startswith(("Etc/", "posix/", "right/")) for name in names))
        real = ZoneBook()
        self.assertTrue(real.database)
        self.assertEqual(find_zone(real, names, "tokyo")[0], "Asia/Tokyo")
        self.assertEqual(find_zone(real, names, "europe/paris")[0], "Europe/Paris")
        self.assertEqual(len(zone_choices(real, names, "", 0.0)), len(ZONE_FAVOURITES))
        self.assertEqual(zone_choices(real, names, "", 0.0)[0][1], "Europe/Paris")

    def test_e20_fixed_offsets_are_accepted(self) -> None:
        book = ZoneBook(fake_loader)
        name, zone = find_zone(book, ZONE_NAMES, "UTC+2")
        self.assertEqual(name, "UTC+02:00")
        self.assertEqual(zone.utcoffset(None), dt.timedelta(hours=2))
        self.assertEqual(find_zone(book, ZONE_NAMES, "UTC-03:30")[0], "UTC-03:30")


class Statistics(unittest.TestCase):
    def test_e14_days_follow_the_server_zone(self) -> None:
        late = slot_of(NOON_UTC + 11 * 3_600 + 30 * 60)
        utc_days = per_day([(late, 4)], dt.timezone.utc)
        zoned = per_day([(late, 4)], dt.timezone(dt.timedelta(hours=2)))
        self.assertEqual(list(zoned)[0], list(utc_days)[0] + dt.timedelta(days=1))

    def test_e15_half_hour_zones_keep_their_minutes(self) -> None:
        slot = slot_of(NOON_UTC - 3 * 3_600 + 45 * 60)
        peak = busiest_hour([(slot, 3)], KOLKATA)
        self.assertEqual(peak, (15, 3))

    def test_e08_recap_counts_attachments_and_embeds(self) -> None:
        messages: list[dict[str, object]] = [
            {"id": "11", "author_id": MEMBER, "content": "Voici le plan https://exemple.fr/plan ?", "attachments": [{"id": "1", "filename": "plan.pdf"}, {"id": "2", "filename": "carte.png"}]},
            {"id": "12", "author_id": OTHER, "content": "", "app": {"embeds": [{"title": "Sondage"}]}, "pinned": True, "reactions": [{"emoji": "👍", "count": 3}]},
            {"id": "10", "author_id": MEMBER, "content": "Bonjour"},
        ]
        digest = summarize(messages)
        self.assertEqual((digest.messages, digest.attachments, digest.embeds, digest.links, digest.questions, digest.pinned), (3, 2, 1, 1, 1, 1))
        self.assertEqual(digest.authors[MEMBER], 2)
        self.assertEqual(digest.reactions["👍"], 3)
        self.assertEqual((digest.first, digest.last), ("10", "12"))


class Calculator(unittest.TestCase):
    def test_e21_float_noise_is_rounded_away(self) -> None:
        self.assertEqual(evaluate("sin(pi)"), 0.0)
        self.assertEqual(evaluate("0.1 + 0.2"), 0.3)
        self.assertEqual(format_number(evaluate("cos(pi/2)"), "fr"), "0")

    def test_e22_undefined_tangent_is_refused(self) -> None:
        self.assertEqual(failure_key(lambda: evaluate("tan(pi/2)")), "companion.calc_undefined")
        self.assertEqual(evaluate("tan(pi/4)"), 1.0)

    def test_e23_function_arguments_split_on_commas(self) -> None:
        self.assertEqual(evaluate("max(3,7)"), 7.0)
        self.assertEqual(evaluate("min(3, 7, 2)"), 2.0)
        self.assertEqual(evaluate("max(2; 7)"), 7.0)
        self.assertEqual(evaluate("max(3,7) * 2"), 14.0)
        self.assertEqual(evaluate("1,5 + 1"), 2.5)

    def test_e24_errors_quote_what_was_typed(self) -> None:
        self.assertEqual(evaluate("3×2"), 6.0)
        try:
            evaluate("3××2")
        except InvalidArgument as error:
            self.assertEqual((error.key, error.values.get("text")), ("companion.calc_unexpected", "×"))
        else:
            raise AssertionError("3××2 was accepted")
        try:
            evaluate("2 @ 3")
        except InvalidArgument as error:
            self.assertEqual((error.key, error.values.get("char")), ("companion.calc_char", "@"))
        else:
            raise AssertionError("2 @ 3 was accepted")

    def test_e25_thousands_separators(self) -> None:
        self.assertEqual(evaluate("1 000 + 1"), 1_001.0)
        self.assertEqual(evaluate("1 000 000 / 2"), 500_000.0)
        self.assertEqual(evaluate("1 000,5 * 2"), 2_001.0)
        self.assertEqual(format_number(1_234_567.5, "fr"), "1 234 567,5")
        self.assertEqual(format_number(1_234_567.5, "en"), "1,234,567.5")

    def test_calculator_limits(self) -> None:
        self.assertEqual(evaluate("5!"), 120.0)
        self.assertEqual(evaluate("200 * 15%"), 30.0)
        self.assertEqual(evaluate("2^-1"), 0.5)
        self.assertEqual(failure_key(lambda: evaluate("171!")), "companion.calc_factorial")
        self.assertEqual(failure_key(lambda: evaluate("1/0")), "companion.calc_division_zero")
        self.assertEqual(failure_key(lambda: evaluate("(" * 41 + "1" + ")" * 41)), "companion.calc_depth")
        self.assertEqual(failure_key(lambda: evaluate("1+" * 101)), "companion.calc_long")
        self.assertEqual(failure_key(lambda: evaluate("(1+2")), "companion.calc_parens")
        self.assertEqual(failure_key(lambda: evaluate("foo(2)")), "companion.calc_unknown_name")


class Dice(unittest.TestCase):
    def test_dice_formula_matches_echo_grammar(self) -> None:
        rng = random.Random(7)
        kept = roll_formula("2d20kh1+3", rng)
        self.assertEqual(kept.spec, "2d20kh1+3")
        self.assertEqual(kept.total, max(kept.terms[0].rolls) + 3)
        for spaced, canonical in (("4d6 kh3", "4d6kh3"), ("2d20 kh 1 + 5", "2d20kh1+5"), ("2 d 20", "2d20"), ("d %", "1d100")):
            self.assertEqual(roll_formula(spaced, rng).spec, canonical)
        with self.assertRaises(InvalidArgument):
            roll_formula("2d20 5", rng)
        best = roll_formula("4d6kh3", rng)
        self.assertEqual(sum(best.terms[0].kept), 3)
        self.assertEqual(best.total, sum(sorted(best.terms[0].rolls)[1:]))
        percent = roll_formula("d%", rng)
        self.assertEqual(percent.terms[0].faces, 100)
        advantage = roll_formula("1d20 avantage", rng)
        self.assertEqual((advantage.mode, len(advantage.terms[0].rolls), advantage.total), ("advantage", 2, max(advantage.terms[0].rolls)))
        worst = roll_formula("désavantage", rng)
        self.assertEqual((worst.mode, worst.terms[0].faces, worst.total), ("disadvantage", 20, min(worst.terms[0].rolls)))
        mixed = roll_formula("2d6 - 1d4 + 2", rng)
        self.assertEqual(mixed.total, sum(mixed.terms[0].rolls) - sum(mixed.terms[1].rolls) + 2)
        for text, key in (
            ("21d6", "companion.dice_count"),
            ("1d1", "companion.dice_faces"),
            ("1d1001", "companion.dice_faces"),
            ("1d6+1001", "companion.dice_modifier"),
            ("2d20 avantage", "companion.dice_advantage"),
            ("3d6kh4", "companion.dice_keep"),
            ("+".join(["1d6"] * 9), "companion.dice_terms"),
            ("+".join(["10d6"] * 6) + "+1d6", "companion.dice_total"),
            ("2d6 3", "companion.dice_usage"),
            ("abc", "companion.dice_usage"),
        ):
            self.assertEqual(failure_key(lambda text=text: roll_formula(text, rng)), key, text)


class Engines(unittest.TestCase):
    def test_ask_pins_the_configured_host(self) -> None:
        engine = engine_from({"enabled": True, "endpoint": "http://ia.lan:11434", "model": "mistral"})
        self.assertEqual((engine.host, engine.port, engine.path, engine.model), ("ia.lan", 11434, "/v1/chat/completions", "mistral"))
        seen: list[tuple[str, str, dict[str, Any]]] = []

        def poster(target: Engine, address: str, body: bytes) -> bytes:
            seen.append((target.host, address, json.loads(body)))
            return json.dumps({"choices": [{"message": {"content": " Bonjour "}}]}).encode()

        answer = consult(engine, "consigne", "Question ?", resolver=lambda host, port: ["192.168.1.20"], poster=poster)
        self.assertEqual(answer.text, "Bonjour")
        self.assertEqual(seen[0][:2], ("ia.lan", "192.168.1.20"))
        self.assertEqual(seen[0][2]["messages"][1]["content"], "Question ?")
        self.assertEqual(seen[0][2]["max_tokens"], 700)
        self.assertEqual(seen[0][2]["temperature"], 0.4)
        with self.assertRaises(AiUnavailable) as caught:
            consult(engine, "consigne", "Question ?", resolver=lambda host, port: ["192.168.1.20", "93.184.216.34"], poster=poster)
        self.assertEqual(caught.exception.reason, "endpoint")
        self.assertEqual(len(seen), 1)
        for endpoint in ("http://exemple.fr", "http://8.8.8.8", "ftp://ia.lan", "http://user:pw@ia.lan", "http://ia.lan/?x=1"):
            with self.assertRaises(AiUnavailable, msg=endpoint) as refused:
                engine_from({"enabled": True, "endpoint": endpoint, "model": "m"})
            self.assertEqual(refused.exception.reason, "endpoint")
        for literal in ("http://127.0.0.1:8080", "http://10.1.2.3", "http://172.20.0.5", "http://[::1]:8080", "http://100.64.0.9"):
            self.assertTrue(engine_from({"enabled": True, "endpoint": literal, "model": "m"}).host)
        long_answer = consult(engine, "c", "q", resolver=lambda host, port: ["10.0.0.2"], poster=lambda target, address, body: json.dumps({"response": "x" * 3000}).encode())
        self.assertTrue(long_answer.truncated)
        self.assertEqual(len(long_answer.text), 2000)


class LocalEngine(http.server.BaseHTTPRequestHandler):
    hosts: ClassVar[list[str]] = []

    def do_POST(self) -> None:
        LocalEngine.hosts.append(self.headers.get("Host", ""))
        length = int(self.headers.get("Content-Length", "0"))
        self.rfile.read(length)
        if self.path == "/redirect":
            self.send_response(302)
            self.send_header("Location", "http://93.184.216.34/v1/chat/completions")
            self.send_header("Content-Length", "0")
            self.end_headers()
            return
        if self.path == "/broken":
            self.send_response(500)
            self.send_header("Content-Length", "0")
            self.end_headers()
            return
        body = b"x" * (RESPONSE_MAX_BYTES + 10) if self.path == "/huge" else json.dumps({"choices": [{"message": {"content": "Paris"}}]}).encode()
        self.send_response(200)
        self.send_header("Content-Type", "application/json")
        self.send_header("Content-Length", str(len(body)))
        self.end_headers()
        self.wfile.write(body)

    def log_message(self, format: str, *args: Any) -> None:
        return


class PinnedPosts(unittest.TestCase):
    def setUp(self) -> None:
        LocalEngine.hosts.clear()
        self.server = http.server.ThreadingHTTPServer(("127.0.0.1", 0), LocalEngine)
        self.port = int(self.server.server_address[1])
        self.thread = threading.Thread(target=self.server.serve_forever, daemon=True)
        self.thread.start()

    def tearDown(self) -> None:
        self.server.shutdown()
        self.server.server_close()
        self.thread.join(5)

    def engine(self, path: str) -> Engine:
        return Engine("http", "ia.lan", self.port, path, "mistral")

    def test_the_pinned_address_answers_under_the_configured_name(self) -> None:
        self.assertIn(b"Paris", post_pinned(self.engine("/v1/chat/completions"), "127.0.0.1", b"{}"))
        self.assertEqual(LocalEngine.hosts, [f"ia.lan:{self.port}"])

    def test_redirects_errors_and_oversized_answers_are_refused(self) -> None:
        for path, reason in (("/redirect", "status"), ("/broken", "status"), ("/huge", "too_large")):
            with self.assertRaises(AiUnavailable, msg=path) as caught:
                post_pinned(self.engine(path), "127.0.0.1", b"{}")
            self.assertEqual(caught.exception.reason, reason, path)
        self.assertEqual(len(LocalEngine.hosts), 3)

    def test_a_closed_port_is_unreachable(self) -> None:
        with socket.socket(socket.AF_INET, socket.SOCK_STREAM) as probe:
            probe.bind(("127.0.0.1", 0))
            closed = int(probe.getsockname()[1])
        with self.assertRaises(AiUnavailable) as caught:
            post_pinned(Engine("http", "ia.lan", closed, "/v1/chat/completions", "m"), "127.0.0.1", b"{}")
        self.assertEqual(caught.exception.reason, "unreachable")


class Commands(unittest.IsolatedAsyncioTestCase):
    def setUp(self) -> None:
        self.panels = Panels(official=True)
        self.world = self.panels.world
        self.world.guilds.channel_list.append(ChannelInfo(CHANNEL, "discussion", "text", None))
        self.companion = CompanionStore(self.world.store)

    def tearDown(self) -> None:
        self.panels.close()

    def message(self, author: str, content: str = "", **extra: object) -> Message:
        self.panels.counter += 1
        return cast("Message", {"id": str(70_000 + self.panels.counter), "channel_id": CHANNEL, "author_id": author, "content": content, "guild_id": GUILD, **extra})

    async def test_e06_reminders_follow_the_personal_zone(self) -> None:
        await self.panels.slash(MEMBER, "time fuseau", zone="UTC+9")
        self.assertEqual(self.companion.zone(MEMBER), "UTC+09:00")
        reply = await self.panels.slash(MEMBER, "remind creer", texte="Réunion", quand="9h")
        self.assertIn("UTC+09:00", reply.text)
        reminder = self.companion.reminders(MEMBER)[0]
        self.assertEqual(local(reminder.due_at, dt.timezone(dt.timedelta(hours=9))).hour, 9)
        other = await self.panels.slash(OTHER, "remind creer", texte="Réunion", quand="9h")
        self.assertNotIn("UTC+09:00", other.text)

    async def test_e07_reminder_needs_no_anchor(self) -> None:
        reply = await self.panels.dm_slash(MEMBER, "remind creer", texte="Arroser les plantes", dans="10m")
        self.assertTrue(reply.ephemeral)
        reminder = self.companion.reminders(MEMBER)[0]
        self.assertEqual((reminder.guild_id, reminder.channel_id), (None, None))
        tools = cog_of(self.panels, ("remind", "creer"))
        self.world.clock.advance(601)
        await tools.ring()
        self.assertEqual(self.companion.reminders(MEMBER), [])
        self.assertTrue(any(user == MEMBER and "Arroser les plantes" in text for user, text in self.world.sender.dms))

    async def test_channel_delivery_needs_the_right_to_write_there(self) -> None:
        self.world.guilds.channel_overrides[(CHANNEL, MEMBER)] = Permissions.VIEW_CHANNEL
        refused = await self.panels.slash(MEMBER, "remind creer", texte="Annonce", dans="10m", ici=True)
        self.assertIn("Envoyer des messages", refused.text)
        self.assertEqual(self.companion.reminders(MEMBER), [])
        self.world.clock.advance(5)
        personal = await self.panels.slash(MEMBER, "remind creer", texte="Annonce", dans="10m")
        self.assertTrue(personal.ephemeral)
        reminder = self.companion.reminders(MEMBER)[0]
        self.assertEqual((reminder.guild_id, reminder.channel_id), (None, None))
        self.world.store.erase_guild(GUILD)
        self.assertEqual(len(self.companion.reminders(MEMBER)), 1)

    async def test_statistics_never_reveal_a_hidden_channel(self) -> None:
        secret = "5001"
        now = int(self.world.clock())
        self.companion.count_message(GUILD, CHANNEL, OTHER, now)
        for _ in range(3):
            self.companion.count_message(GUILD, secret, CHIEF, now)
        self.world.guilds.channel_overrides[(secret, MEMBER)] = 0
        hidden = await self.panels.slash(MEMBER, "stats salon", salon=secret)
        self.assertIn("Vous ne voyez pas ce salon", hidden.text)
        self.world.clock.advance(5)
        server = await self.panels.slash(MEMBER, "stats serveur")
        self.assertNotIn(f"<#{secret}>", server.text)
        self.assertNotIn(f"<@{CHIEF}>", server.text)
        self.assertIn(f"<#{CHANNEL}>", server.text)
        self.world.clock.advance(5)
        staff = await self.panels.slash(CHIEF, "stats serveur")
        self.assertIn(f"<#{secret}>", staff.text)
        self.world.guilds.channel_list.append(ChannelInfo(secret, "salon-adulte", "text", None, nsfw=True))
        self.world.clock.advance(5)
        adult = await self.panels.slash(CHIEF, "stats serveur")
        self.assertNotIn(f"<#{secret}>", adult.text)
        self.assertNotIn(f"<@{CHIEF}>", adult.text)
        self.assertIn(f"<#{CHANNEL}>", adult.text)

    async def test_timer_buttons_update_the_card_for_its_owner_only(self) -> None:
        started = await self.panels.slash(MEMBER, "timer lancer", duree="10m", nom="Four")
        pause = next(custom_id for custom_id in started.custom_ids if ":tmr:pause:" in custom_id)
        stranger = await self.panels.click(OTHER, pause)
        self.assertTrue(stranger.ephemeral)
        self.assertIn("ne vous appartient pas", stranger.text)
        self.assertFalse(self.companion.timers(MEMBER)[0].paused)
        paused = await self.panels.click(MEMBER, pause)
        self.assertFalse(paused.ephemeral)
        self.assertIn("Minuteur en pause", paused.text)
        self.assertTrue(self.companion.timers(MEMBER)[0].paused)
        stop = next(custom_id for custom_id in paused.custom_ids if ":tmr:stop:" in custom_id)
        self.world.clock.advance(5)
        await self.panels.click(MEMBER, stop)
        self.world.clock.advance(5)
        gone = await self.panels.click(MEMBER, stop)
        self.assertEqual(gone.custom_ids, [])
        self.assertEqual(self.companion.timers(MEMBER), [])

    async def test_e09_ai_recap_accepts_every_local_count(self) -> None:
        asked: list[int | None] = []

        async def messages(channel_id: str, *, around: str | None = None, before: str | None = None, after: str | None = None, limit: int | None = None) -> list[dict[str, object]]:
            asked.append(limit)
            return [{"id": str(80_000 + index), "channel_id": channel_id, "author_id": MEMBER if index % 2 else OTHER, "content": f"Message {index}"} for index in range(limit or 0)]

        async def official_ai() -> dict[str, object]:
            return {"enabled": True, "endpoint": "http://127.0.0.1:11434", "model": "mistral"}

        transcripts: list[str] = []

        def poster(target: Engine, address: str, body: bytes) -> bytes:
            transcripts.append(json.loads(body)["messages"][1]["content"])
            return json.dumps({"message": {"content": "- Les membres échangent des messages."}}).encode()

        setattr(self.panels.bot.api, "messages", messages)
        setattr(self.panels.bot.api, "official_ai", official_ai)
        cog_of(self.panels, ("recap",)).poster = poster
        for count in ("20", "50", "100"):
            reply = await self.panels.slash(MEMBER, "recap", nombre=count, ia=True)
            self.assertIn("Les membres échangent des messages.", reply.text)
            self.world.clock.advance(61)
        self.assertEqual(asked, [20, 50, 100])
        self.assertEqual(transcripts[-1].count("\n") + 1, 100)

    async def test_a_paused_ai_receives_nothing_and_says_who_is_awaited(self) -> None:
        async def messages(channel_id: str, *, around: str | None = None, before: str | None = None, after: str | None = None, limit: int | None = None) -> list[dict[str, object]]:
            return [{"id": "80001", "channel_id": channel_id, "author_id": MEMBER, "content": "Un message du salon"}]

        answer: dict[str, object] = {}

        async def official_ai() -> dict[str, object]:
            return answer

        posted: list[bytes] = []

        def poster(target: Engine, address: str, body: bytes) -> bytes:
            posted.append(body)
            return json.dumps({"message": {"content": "Une réponse."}}).encode()

        setattr(self.panels.bot.api, "messages", messages)
        setattr(self.panels.bot.api, "official_ai", official_ai)
        for command in (("ask",), ("recap",)):
            cog_of(self.panels, command).poster = poster
        engine: dict[str, object] = {"enabled": True, "endpoint": "http://127.0.0.1:11434", "model": "mistral"}
        for pause, said in (("awaiting_admin", "l’administrateur de l’instance ne l’a pas encore accepté"), ("unverified", "son moteur ne répond pas")):
            answer = {**engine, "ai_pause": pause}
            for name, options in (("ask", {"question": "Bonjour ?"}), ("recap", {"nombre": "20", "ia": True})):
                reply = await self.panels.slash(MEMBER, name, **options)
                self.assertIn(said, reply.text)
                self.assertIn("Rien n’a été envoyé", reply.text)
                self.world.clock.advance(61)
        self.assertEqual(posted, [])
        answer = {**engine, "place": "external"}
        asked = await self.panels.slash(MEMBER, "ask", question="Bonjour ?")
        self.assertIn("votre question a quitté l’instance", asked.text)
        self.world.clock.advance(61)
        summed = await self.panels.slash(MEMBER, "recap", nombre="20", ia=True)
        self.assertIn("les messages résumés ont quitté l’instance", summed.text)
        self.world.clock.advance(61)
        answer = {**engine, "place": "machine"}
        local = await self.panels.slash(MEMBER, "ask", question="Bonjour ?")
        self.assertIn("Réponse de l’IA locale de l’instance", local.text)
        self.assertEqual(len(posted), 3)

    async def test_e09_the_ai_recap_never_reads_a_spoiler_message(self) -> None:
        async def messages(channel_id: str, *, around: str | None = None, before: str | None = None, after: str | None = None, limit: int | None = None) -> list[dict[str, object]]:
            return [
                {"id": "90001", "channel_id": channel_id, "author_id": MEMBER, "content": "le héros meurt à la fin", "spoiler": True, "attachments": [{"id": "5", "filename": "mort-du-heros.png", "spoiler": True}]},
                {"id": "90002", "channel_id": channel_id, "author_id": OTHER, "content": "Bonjour à tous"},
                {"id": "90004", "channel_id": channel_id, "author_id": OTHER, "content": "propos retenu", "automod": {"rule_id": "7", "matched": "propos retenu"}},
                {"id": "90003", "channel_id": channel_id, "author_id": OTHER, "content": "", "forwarded": {"content": "le héros meurt encore", "spoiler": True}, "attachments": [{"id": "6", "filename": "mort-du-heros-bis.png", "spoiler": True}]},
            ]

        async def official_ai() -> dict[str, object]:
            return {"enabled": True, "endpoint": "http://127.0.0.1:11434", "model": "mistral"}

        transcripts: list[str] = []

        def poster(target: Engine, address: str, body: bytes) -> bytes:
            transcripts.append(json.loads(body)["messages"][1]["content"])
            return json.dumps({"message": {"content": "- Un échange de bienvenue."}}).encode()

        setattr(self.panels.bot.api, "messages", messages)
        setattr(self.panels.bot.api, "official_ai", official_ai)
        cog_of(self.panels, ("recap",)).poster = poster
        reply = await self.panels.slash(MEMBER, "recap", nombre="20", ia=True)
        self.assertEqual(len(transcripts), 1)
        self.assertIn("Bonjour à tous", transcripts[0])
        self.assertIn("[Spoiler]", transcripts[0])
        self.world.clock.advance(61)
        counted = await self.panels.slash(MEMBER, "recap", nombre="20")
        self.assertEqual(len(transcripts), 1)
        for secret in ("héros", "mort-du-heros", "propos retenu"):
            self.assertNotIn(secret, transcripts[0])
            self.assertNotIn(secret, reply.text)
            self.assertNotIn(secret, counted.text)

    async def test_the_ai_recap_never_reads_an_adult_room(self) -> None:
        async def messages(channel_id: str, *, around: str | None = None, before: str | None = None, after: str | None = None, limit: int | None = None) -> list[dict[str, object]]:
            return [{"id": str(entry), "channel_id": channel_id, "author_id": MEMBER, "content": content} for entry, content in said]

        async def official_ai() -> dict[str, object]:
            return {"enabled": True, "endpoint": "http://127.0.0.1:11434", "model": "mistral"}

        async def unreadable(channel_id: str) -> int | None:
            raise RcordApiError(503, None, "unavailable")

        said = [(80_001, "propos entre adultes")]
        posted: list[bytes] = []

        def poster(target: Engine, address: str, body: bytes) -> bytes:
            posted.append(body)
            return json.dumps({"message": {"content": "- Un échange."}}).encode()

        setattr(self.panels.bot.api, "messages", messages)
        setattr(self.panels.bot.api, "official_ai", official_ai)
        cog_of(self.panels, ("recap",)).poster = poster
        known = self.world.guilds.ordinary_after
        everything = {entry.channel_id for entry in self.world.guilds.channel_list}
        for adult, until, reader in ((everything, 0, known), (set[str](), 80_001, known), (set[str](), 0, unreadable)):
            self.world.guilds.adults_only(*adult)
            self.world.guilds.adult_until[CHANNEL] = until
            setattr(self.world.guilds, "ordinary_after", reader)
            reply = await self.panels.slash(MEMBER, "recap", nombre="20", ia=True)
            self.assertIn("ne sont jamais envoyés à l’IA", reply.text)
            self.assertIn("Résumé", reply.text)
            self.world.clock.advance(61)
        self.assertEqual(posted, [])
        setattr(self.world.guilds, "ordinary_after", known)
        self.world.guilds.adult_until[CHANNEL] = 80_001
        said.append((80_002, "propos de tous les jours"))
        await self.panels.slash(MEMBER, "recap", nombre="20", ia=True)
        self.assertEqual(len(posted), 1)
        self.assertIn("propos de tous les jours", posted[0].decode())
        self.assertNotIn("entre adultes", posted[0].decode())

    async def test_e10_zero_duration_is_refused(self) -> None:
        reply = await self.panels.slash(MEMBER, "afk activer", raison="Pause", duree="0m")
        self.assertIn("1 minute à 7 jours", reply.text)
        self.assertIsNone(self.companion.absence(MEMBER))
        self.world.clock.advance(5)
        await self.panels.slash(MEMBER, "afk activer", raison="Pause", duree="2h")
        absence = self.companion.absence(MEMBER)
        assert absence is not None
        self.assertEqual(absence.until, int(self.world.clock()) + 7_200)

    async def test_e11_role_mentions_reach_absent_members(self) -> None:
        self.world.guilds.members[MEMBER] = dataclasses.replace(self.world.guilds.members[MEMBER], role_ids=("3009",))
        await self.panels.slash(MEMBER, "afk activer", raison="Vacances")
        self.world.clock.advance(10)
        await self.panels.pipeline.process(self.message(OTHER, "<@&3009> réunion ?", mention_roles=["3009"]))
        absence = self.companion.absence(MEMBER)
        assert absence is not None
        self.assertEqual(self.companion.mention_count(MEMBER, absence.absence_id), 1)

    async def test_afk_notice_and_return_in_a_channel(self) -> None:
        await self.panels.slash(MEMBER, "afk activer", raison="Au cinéma")
        self.world.clock.advance(30)
        await self.panels.pipeline.process(self.message(OTHER, f"<@{MEMBER}> tu viens ?", mentions=[{"id": MEMBER, "username": "camille"}]))
        notice = self.world.sender.posts[-1]
        self.assertEqual(notice.channel_id, CHANNEL)
        self.assertEqual(notice.content, "")
        self.assertIn("Au cinéma", json.dumps(notice.embeds[0] if isinstance(notice.embeds[0], dict) else cast("Any", notice.embeds[0]).to_dict(), ensure_ascii=False))
        posted = len(self.world.sender.posts)
        await self.panels.pipeline.process(self.message(OTHER, f"<@{MEMBER}> allô ?", mentions=[{"id": MEMBER, "username": "camille"}]))
        self.assertEqual(len(self.world.sender.posts), posted)
        self.world.clock.advance(31)
        await self.panels.events.tick()
        self.assertIn((CHANNEL, notice.message_id), self.world.guilds.deleted)
        absence = self.companion.absence(MEMBER)
        assert absence is not None
        await self.panels.pipeline.process(self.message(MEMBER, "Me revoilà"))
        self.assertIsNone(self.companion.absence(MEMBER))
        back = self.world.sender.posts[-1]
        self.assertIn("Mentions reçues : 2.", json.dumps(cast("Any", back.embeds[0]).to_dict(), ensure_ascii=False))
        button = f"nexp:afk:mentions:{absence.absence_id}"
        self.assertIn(button, json.dumps([cast("Any", row).to_dict() for row in back.components]))
        listed = await self.panels.click(MEMBER, button)
        self.assertTrue(listed.ephemeral)
        self.assertIn(f"<@{OTHER}>", listed.text)
        stranger = await self.panels.click(CHIEF, button)
        self.assertIn("Aucune mention", stranger.text)
        self.world.guilds.channel_overrides[(CHANNEL, MEMBER)] = 0
        self.world.clock.advance(10)
        lost = await self.panels.click(MEMBER, button)
        self.assertNotIn(f"<#{CHANNEL}>", lost.text)
        self.assertNotIn(f"<@{OTHER}>", lost.text)
        self.assertIn("Aucune mention", lost.text)

    async def test_a_mention_in_a_channel_the_absent_member_cannot_see_is_never_kept(self) -> None:
        await self.panels.slash(MEMBER, "afk activer", raison="Au cinéma")
        self.world.clock.advance(30)
        self.world.guilds.channel_overrides[(CHANNEL, MEMBER)] = 0
        await self.panels.pipeline.process(self.message(OTHER, f"<@{MEMBER}> tu viens ?", mentions=[{"id": MEMBER, "username": "camille"}]))
        absence = self.companion.absence(MEMBER)
        assert absence is not None
        self.assertEqual(self.companion.mention_count(MEMBER, absence.absence_id), 0)

    async def test_j51e_a_reason_written_in_dm_is_screened_again_where_it_is_shown(self) -> None:
        await self.panels.dm_slash(MEMBER, "afk activer", raison="Visitez https://arnaque.test maintenant")
        seen: list[tuple[str, str, str, str]] = []

        async def guard(guild_id: str, author_id: str, channel_id: str, text: str) -> str | None:
            seen.append((guild_id, author_id, channel_id, text))
            return "links" if "arnaque" in text else None

        self.panels.host.text_guard = guard
        await self.panels.pipeline.process(self.message(OTHER, f"<@{MEMBER}> tu viens ?", mentions=[{"id": MEMBER, "username": "camille"}]))
        shown = json.dumps(cast("Any", self.world.sender.posts[-1].embeds[0]).to_dict(), ensure_ascii=False)
        self.assertNotIn("arnaque", shown)
        self.assertIn(self.world.catalog.text("fr", "companion.reason_hidden"), shown)
        self.assertEqual(seen, [(GUILD, MEMBER, CHANNEL, "Visitez https://arnaque.test maintenant")])
        await self.panels.dm_slash(CHIEF, "afk activer", raison="Au cinéma")
        await self.panels.pipeline.process(self.message(OTHER, f"<@{CHIEF}> et toi ?", mentions=[{"id": CHIEF, "username": "chef"}]))
        self.assertIn("Au cinéma", json.dumps(cast("Any", self.world.sender.posts[-1].embeds[0]).to_dict(), ensure_ascii=False))

    async def test_an_absence_without_mentions_never_lists_an_older_one(self) -> None:
        await self.panels.slash(MEMBER, "afk activer", raison="Premier départ")
        self.world.clock.advance(30)
        await self.panels.pipeline.process(self.message(OTHER, f"<@{MEMBER}> tu viens ?", mentions=[{"id": MEMBER, "username": "camille"}]))
        self.world.clock.advance(5)
        await self.panels.slash(MEMBER, "afk fin")
        self.world.clock.advance(5)
        await self.panels.slash(MEMBER, "afk activer", raison="Second départ")
        self.world.clock.advance(5)
        ended = await self.panels.slash(MEMBER, "afk fin")
        self.assertIn("Mentions reçues pendant votre absence : 0.", ended.text)
        self.assertIn("Aucune mention reçue", ended.text)
        self.assertNotIn(f"<@{OTHER}>", ended.text)

    async def test_voice_time_of_members_already_in_voice_at_startup_is_counted(self) -> None:
        cog = cog_of(self.panels, ("afk", "activer"))
        self.world.store.ensure_guild(GUILD)
        self.world.guilds.voice = [VoiceMember(MEMBER, "2500", False, True), VoiceMember("1010", "2500", True, True)]
        await cog.flush_sessions()
        self.assertEqual(set(cog.sessions), {(GUILD, MEMBER)})
        self.world.clock.advance(90)
        await cog.flush_sessions()
        row = self.world.db.one("SELECT SUM(seconds) AS total FROM voice_seconds WHERE user_id = ?", (MEMBER,))
        assert row is not None
        self.assertEqual(int(row["total"]), 90)
        self.world.guilds.voice = []
        self.world.clock.advance(600)
        await cog.flush_sessions()
        row = self.world.db.one("SELECT SUM(seconds) AS total FROM voice_seconds WHERE user_id = ?", (MEMBER,))
        assert row is not None
        self.assertEqual(int(row["total"]), 90, "a departure missed during a gateway gap is not counted as voice time")
        self.assertEqual(cog.sessions, {})

    async def test_e13_voice_time_is_counted_to_the_second(self) -> None:
        cog = cog_of(self.panels, ("afk", "activer"))
        await cog.voice_changed(VoiceChange(GUILD, MEMBER, "2500"))
        self.world.clock.advance(75)
        await cog.voice_changed(VoiceChange(GUILD, MEMBER, "2501"))
        self.world.clock.advance(14)
        await cog.voice_changed(VoiceChange(GUILD, MEMBER, None))
        row = self.world.db.one("SELECT SUM(seconds) AS total FROM voice_seconds WHERE user_id = ?", (MEMBER,))
        assert row is not None
        self.assertEqual(int(row["total"]), 89)
        reply = await self.panels.slash(MEMBER, "stats moi")
        self.assertIn("1 min", reply.text)

    async def test_e16_timers_survive_a_restart_and_ring_by_message(self) -> None:
        started = await self.panels.dm_slash(MEMBER, "timer lancer", duree="1:30", nom="Thé")
        self.assertIn("Thé", started.text)
        self.assertEqual(len(started.custom_ids), 3)
        restarted = Panels(self.world, official=True)
        tools = cog_of(restarted, ("timer", "lancer"))
        self.world.clock.advance(89)
        await tools.ring()
        self.assertEqual(self.world.sender.dms, [])
        self.world.clock.advance(1)
        await tools.ring()
        self.assertTrue(any(user == MEMBER and "Thé" in text for user, text in self.world.sender.dms))
        self.assertEqual(self.companion.timers(MEMBER), [])

    async def test_pomodoro_phases_are_announced(self) -> None:
        await self.panels.dm_slash(MEMBER, "timer pomodoro", travail=1, pause=1, cycles=2)
        tools = cog_of(self.panels, ("timer", "pomodoro"))
        announced: list[str] = []
        for _ in range(3):
            self.world.clock.advance(60)
            await tools.ring()
            announced.append(self.world.sender.dms[-1][1])
        self.assertIn("Pause", announced[0])
        self.assertIn("Au travail", announced[1])
        self.assertIn("2 cycles sont terminés", announced[2])
        self.assertEqual(self.companion.timers(MEMBER), [])

    async def test_e26_rates_follow_the_account(self) -> None:
        await self.panels.slash(MEMBER, "rate definir", de="EUR", vers="USD", taux="1,08")
        reply = await self.panels.dm_slash(MEMBER, "convert", valeur="100", de="EUR", vers="USD")
        self.assertIn("**108 USD**", reply.text)
        self.world.clock.advance(5)
        fixed = await self.panels.dm_slash(OTHER, "convert", valeur="100", de="EUR", vers="XOF")
        self.assertIn("65 595,7", fixed.text)
        self.world.clock.advance(5)
        missing = await self.panels.dm_slash(OTHER, "convert", valeur="100", de="EUR", vers="USD")
        self.assertIn("/rate definir", missing.text)
        self.world.clock.advance(5)
        units = await self.panels.slash(OTHER, "convert", valeur="10", de="km", vers="mi")
        self.assertIn("6,2137", units.text)

    async def test_coin_counts_up_to_a_hundred(self) -> None:
        reply = await self.panels.dm_slash(MEMBER, "fun piece", nombre=100)
        self.assertIn("100 lancers", reply.text)
        self.assertEqual(reply.text.count("🟡") + reply.text.count("⚪"), 100)

    async def test_teams_from_the_voice_channel_of_the_caller(self) -> None:
        self.world.guilds.voice = [VoiceMember(MEMBER, "2500", False, True), VoiceMember(OTHER, "2500", False, True), VoiceMember(CHIEF, "2500", False, True), VoiceMember("1009", "2600", False, True), VoiceMember("1010", "2500", True, True)]
        reply = await self.panels.slash(MEMBER, "fun equipes", nombre=2)
        for member in (MEMBER, OTHER, CHIEF):
            self.assertIn(f"<@{member}>", reply.text)
        self.assertNotIn("<@1009>", reply.text)
        self.assertNotIn("<@1010>", reply.text)
        self.world.clock.advance(5)
        listed = await self.panels.dm_slash(MEMBER, "fun equipes", nombre=3, noms="Ana, Bo, Cy, Di")
        self.assertIn("Équipe 3", listed.text)
        self.world.clock.advance(5)
        alone = await self.panels.dm_slash(MEMBER, "fun equipes")
        self.assertIn("virgules", alone.text)
        self.world.clock.advance(5)
        sized = await self.panels.dm_slash(MEMBER, "team", taille=2, noms="Ana, Bo, Cy, Di, Eli")
        self.assertIn("Équipe 3", sized.text)
        self.assertNotIn("Équipe 4", sized.text)
        self.world.clock.advance(5)
        both = await self.panels.dm_slash(MEMBER, "team", taille=2, nombre=2, noms="Ana, Bo, Cy, Di")
        self.assertIn(self.world.catalog.text("fr", "fun.teams_size_or_count"), both.text)
        self.assertNotIn("Équipe 1", both.text)
        self.world.clock.advance(5)
        crowd = ", ".join(f"J{index}" for index in range(23))
        tiny = await self.panels.dm_slash(MEMBER, "team", taille=1, noms=crowd)
        self.assertIn(self.world.catalog.text("fr", "fun.teams_size_small", players=23, maximum=10, minimum=3), tiny.text)
        self.world.clock.advance(5)
        fair = await self.panels.dm_slash(MEMBER, "team", taille=3, noms=crowd)
        self.assertIn("Équipe 8", fair.text)
        self.assertNotIn("Équipe 9", fair.text)
        self.world.clock.advance(5)
        rooted = await self.panels.slash(MEMBER, "team")
        for member in (MEMBER, OTHER, CHIEF):
            self.assertIn(f"<@{member}>", rooted.text)

    async def test_ask_without_engine_explains(self) -> None:
        async def disabled() -> dict[str, object]:
            return {"enabled": False}

        setattr(self.panels.bot.api, "official_ai", disabled)
        reply = await self.panels.dm_slash(MEMBER, "ask", question="Quelle heure est-il ?")
        self.assertIn("instance-ai", reply.text)
        for _ in range(7):
            self.world.clock.advance(5)
            guild = await self.panels.slash(MEMBER, "ask", question="Quelle heure est-il ?")
            self.assertIn("instance-ai", guild.text)

    async def test_the_diagnostic_reports_companion_problems(self) -> None:
        async def refused() -> dict[str, object]:
            return {"enabled": True, "endpoint": "http://exemple.fr", "model": "m"}

        setattr(self.panels.bot.api, "official_ai", refused)
        cog = cog_of(self.panels, ("afk", "activer"))
        section = self.panels.host.sections.get("compagnon")
        assert section is not None and section.problems is not None
        reply = await self.panels.slash(OWNER, "config diagnostic")
        self.assertIn("IA de l’instance inutilisable", reply.text)
        self.assertIn("pas sur le réseau privé", reply.text)
        self.panels.registry.official = False
        self.world.clock.advance(5)
        third_party = await self.panels.slash(OWNER, "config diagnostic")
        self.assertIn("n’est pas le robot officiel", third_party.text)
        self.assertNotIn("IA de l’instance inutilisable", third_party.text)
        self.assertTrue(callable(cog.problems))

    async def test_help_finds_every_echo_name(self) -> None:
        roots = {command.path[0] for command in self.panels.registry.commands}
        leaves = {command.path[-1] for command in self.panels.registry.commands}
        echo_names = ("help", "aide", "ping", "serverinfo", "userinfo", "roll", "dice", "des", "coinflip", "coin", "pile", "pick", "choose", "choix", "team", "teams", "equipes", "oracle", "boule", "poll", "sondage", "remind", "rappel", "recap", "resume", "afk", "absent", "stats", "timer", "minuteur", "pomodoro", "pomo", "time", "heure", "calc", "math", "convert", "conv", "rate", "taux", "ask")
        for name in echo_names:
            self.assertTrue(name in roots or name in leaves or name in ALIASES, name)
        for name in echo_names:
            reply = await self.panels.slash(MEMBER, "help", recherche=name)
            self.assertNotIn("Aucune commande", reply.text, name)
            self.world.clock.advance(5)
