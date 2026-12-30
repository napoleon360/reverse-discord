from __future__ import annotations

import asyncio
import contextlib
import json
import shutil
import time
import unittest
import urllib.error
from pathlib import Path
from typing import Any

from rcord_bot import (
    ALL_PERMISSIONS,
    OPUS_SILENCE,
    ActionRowBuilder,
    BotCache,
    BuilderError,
    ButtonBuilder,
    Cog,
    EmbedBuilder,
    Intents,
    Interaction,
    InteractionRouter,
    LruMap,
    OggOpusDemuxer,
    RateLimit,
    RateLimitEvent,
    RcordApi,
    RcordApiError,
    RcordNetworkError,
    RestClient,
    SelectMenuBuilder,
    SlashCommandBuilder,
    SlidingWindow,
    SubcommandBuilder,
    SubcommandGroupBuilder,
    VoiceConnection,
    VoiceDriver,
    VoiceError,
    VoiceSession,
    button,
    command_problem,
    embeds_of,
    encode_ogg_opus,
    ffmpeg_opus,
    is_bot_opus_packet,
    listener,
    modal,
    ogg_opus_packets,
    read_ogg_opus,
    rows_of,
    silence,
    sine_wave,
    slash,
    slash_group,
    validate_commands,
)
from rcord_bot.models import InteractionPayload, User, VoiceServerUpdate, VoiceStateRefused

MELODY = Path(__file__).resolve().parents[1] / "examples" / "assets" / "melody.opus"
JSON_HEADERS = {"content-type": "application/json"}


def answer(body: object, status: int = 200, headers: dict[str, str] | None = None) -> tuple[int, dict[str, str], str]:
    return status, {**JSON_HEADERS, **(headers or {})}, json.dumps(body)


class CommandBuilderTest(unittest.TestCase):
    def test_slash_commands_follow_the_server_rules(self) -> None:
        moderation = (
            SlashCommandBuilder("mod", "Modération")
            .add_subcommand(SubcommandBuilder("exclure", "Exclut").add_user_option("membre", "Membre", required=True).add_integer_option("minutes", "Durée", min_value=1, max_value=60))
            .add_subcommand_group(SubcommandGroupBuilder("role", "Rôles", SubcommandBuilder("donner", "Donne").add_role_option("role", "Rôle", required=True)))
            .to_dict()
        )
        options = moderation.get("options", [])
        self.assertEqual(options[0]["type"], "subcommand")
        self.assertEqual(options[0].get("options", [])[0], {"name": "membre", "description": "Membre", "type": "user", "required": True})
        self.assertEqual(options[1].get("options", [])[0].get("options", [])[0]["type"], "role")
        play = SlashCommandBuilder("play", "Joue").add_string_option("titre", "Titre", required=True, autocomplete=True).add_string_option("mode", "Mode", choices=[("Boucle", "loop"), ("Une fois", "once")]).to_dict()
        self.assertTrue(play.get("options", [])[0].get("autocomplete"))
        self.assertEqual(len(play.get("options", [])[1].get("choices", [])), 2)
        with self.assertRaises(BuilderError):
            SlashCommandBuilder("Ping", "Pong")
        with self.assertRaises(BuilderError):
            SlashCommandBuilder("x", " ")
        with self.assertRaisesRegex(BuilderError, "before optional"):
            SlashCommandBuilder("x", "X").add_string_option("a", "A").add_string_option("b", "B", required=True).to_dict()
        with self.assertRaisesRegex(BuilderError, "both choices and autocomplete"):
            SlashCommandBuilder("x", "X").add_string_option("a", "A", autocomplete=True, choices=[("A", "a")])
        with self.assertRaisesRegex(BuilderError, "match the option type"):
            SlashCommandBuilder("x", "X").add_integer_option("a", "A", choices=[("Demi", 0.5)])
        with self.assertRaisesRegex(BuilderError, "mixes subcommands"):
            SlashCommandBuilder("x", "X").add_string_option("a", "A").add_subcommand(SubcommandBuilder("b", "B")).to_dict()
        crowded = SlashCommandBuilder("x", "X")
        for index in range(11):
            crowded.add_string_option(f"o{index}", "O")
        with self.assertRaisesRegex(BuilderError, "more than 10 options"):
            crowded.to_dict()
        self.assertEqual(
            command_problem({"name": "ok", "description": "Ok", "options": [{"name": "g", "description": "G", "type": "subcommand_group", "options": []}]}),
            "group ok g holds subcommands only",
        )
        with self.assertRaisesRegex(BuilderError, "declared twice"):
            validate_commands([{"name": "a", "description": "A"}, {"name": "a", "description": "A"}])

    def test_menus_rows_and_embeds_refuse_what_the_server_refuses(self) -> None:
        with self.assertRaisesRegex(BuilderError, "appears twice"):
            SelectMenuBuilder("m").add_option("A", "a").add_option("B", "a")
        with self.assertRaisesRegex(BuilderError, "max_values"):
            SelectMenuBuilder("m").add_option("A", "a").set_range(0, 2).to_dict()
        with self.assertRaises(BuilderError):
            SelectMenuBuilder("m", placeholder="p" * 151)
        with self.assertRaisesRegex(BuilderError, "no url"):
            ButtonBuilder("primary", custom_id="a", url="https://example.org", label="A").to_dict()
        with self.assertRaisesRegex(BuilderError, "appears twice"):
            rows_of([ActionRowBuilder(ButtonBuilder.primary("same", "A")), ActionRowBuilder(ButtonBuilder.primary("same", "B"))])
        with self.assertRaisesRegex(BuilderError, "needs a title"):
            EmbedBuilder().to_dict()
        with self.assertRaises(BuilderError):
            EmbedBuilder().set_image("http://example.org/a.png")
        self.assertEqual(EmbedBuilder().set_image("/api/v1/app-media/a.png").to_dict().get("image"), {"url": "/api/v1/app-media/a.png"})
        with self.assertRaisesRegex(BuilderError, "10 embeds"):
            embeds_of([EmbedBuilder("T") for _ in range(11)])
        spliced = EmbedBuilder().add_fields(("A", "1"), ("B", "2"), ("C", "3")).splice_fields(1, 1, ("X", "9", True))
        self.assertEqual([field["name"] for field in spliced.fields], ["A", "X", "C"])
        self.assertEqual(
            SelectMenuBuilder("m").add_option("A", "a").set_disabled().to_dict(),
            {"type": "select", "custom_id": "m", "options": [{"label": "A", "value": "a"}], "min_values": 1, "max_values": 1, "disabled": True},
        )


class RestGateTest(unittest.IsolatedAsyncioTestCase):
    async def test_the_gate_paces_pauses_on_429_and_retries_reads(self) -> None:
        window = SlidingWindow(2, 1.0)
        window.record(0.0)
        window.record(0.01)
        self.assertAlmostEqual(window.delay_for(0.5), 0.5)
        self.assertEqual(window.delay_for(1.001), 0.0)
        stamps: list[float] = []

        def paced_transport(method: str, url: str, data: bytes | None, headers: dict[str, str], timeout: float) -> tuple[int, dict[str, str], str]:
            stamps.append(time.monotonic())
            return answer([])

        paced = RestClient("http://127.0.0.1:1", "t", transport=paced_transport, rate_limit=RateLimit(3, 0.2, 0.0))
        await asyncio.gather(*(paced.get("/guilds") for _ in range(6)))
        self.assertEqual(len(stamps), 6)
        self.assertGreaterEqual(stamps[3] - stamps[0], 0.19)
        reserved_stamps: list[tuple[str, float]] = []

        def reserving_transport(method: str, url: str, data: bytes | None, headers: dict[str, str], timeout: float) -> tuple[int, dict[str, str], str]:
            reserved_stamps.append((url.replace("http://127.0.0.1:1/api/v1", ""), time.monotonic()))
            return answer({})

        reserving = RestClient("http://127.0.0.1:1", "t", transport=reserving_transport, rate_limit=RateLimit(5, 0.3, 0.0))
        opened = time.monotonic()
        await asyncio.gather(*(reserving.get("/normal") for _ in range(5)), reserving.post("/callback", {}, priority=True))
        sequence = [path for path, _ in reserved_stamps]
        self.assertLess(sequence.index("/callback"), 5, sequence)
        self.assertEqual(sequence[-1], "/normal")
        self.assertGreaterEqual(reserved_stamps[-1][1] - opened, 0.29)
        events: list[RateLimitEvent] = []
        order: list[str] = []

        def limited_transport(method: str, url: str, data: bytes | None, headers: dict[str, str], timeout: float) -> tuple[int, dict[str, str], str]:
            order.append(url.replace("http://127.0.0.1:1/api/v1", ""))
            if len(order) == 1:
                return answer({"code": 40029, "message": "rate limited"}, 429, {"retry-after": "1"})
            return answer({})

        limited = RestClient("http://127.0.0.1:1", "t", transport=limited_transport, rate_limit=False, on_rate_limit=events.append)
        started = time.monotonic()
        first = asyncio.create_task(limited.get("/a"))
        await asyncio.sleep(0.05)
        await asyncio.gather(first, limited.get("/b"))
        self.assertGreaterEqual(time.monotonic() - started, 0.95)
        self.assertEqual(events, [RateLimitEvent("GET", "/a", 1.0, True, 40029)])
        self.assertEqual(order.count("/b"), 1)
        failures: list[int] = []

        def flaky_transport(method: str, url: str, data: bytes | None, headers: dict[str, str], timeout: float) -> tuple[int, dict[str, str], str]:
            failures.append(1)
            if len(failures) < 2:
                raise urllib.error.URLError(ConnectionRefusedError("refused"))
            return answer({})

        await RestClient("http://127.0.0.1:1", "t", transport=flaky_transport, rate_limit=False).get("/x")
        self.assertEqual(len(failures), 2)

        def broken_transport(method: str, url: str, data: bytes | None, headers: dict[str, str], timeout: float) -> tuple[int, dict[str, str], str]:
            raise urllib.error.URLError(TimeoutError("slow"))

        with self.assertRaises(RcordNetworkError) as raised:
            await RestClient("http://127.0.0.1:1", "t", transport=broken_transport, rate_limit=False).post("/x", {})
        self.assertTrue(raised.exception.timed_out)

        def slow_transport(method: str, url: str, data: bytes | None, headers: dict[str, str], timeout: float) -> tuple[int, dict[str, str], str]:
            return answer({"code": 40031, "message": "slowmode", "retry_after": 30}, 429)

        slow = RestClient("http://127.0.0.1:1", "t", transport=slow_transport, rate_limit=False, max_retry_wait=1.0)
        with self.assertRaises(RcordApiError) as refused:
            await slow.post("/channels/1/messages", {})
        self.assertEqual(refused.exception.retry_after, 30.0)
        self.assertEqual(slow.blocked_for, 0.0)
        deletions: list[str] = []

        def eraser_transport(method: str, url: str, data: bytes | None, headers: dict[str, str], timeout: float) -> tuple[int, dict[str, str], str]:
            deletions.append(method)
            return answer({"code": 40192, "message": "too many", "retry_after": 1}, 429) if len(deletions) == 1 else (204, {}, "")

        told: list[bool] = []
        eraser = RestClient("http://127.0.0.1:1", "t", transport=eraser_transport, rate_limit=False, on_rate_limit=lambda info: told.append(info.global_pause))
        await eraser.delete("/channels/1")
        self.assertEqual((deletions, told, eraser.blocked_for), (["DELETE", "DELETE"], [False], 0.0))


class CacheTest(unittest.IsolatedAsyncioTestCase):
    async def test_the_cache_follows_events_stays_bounded_and_falls_back_to_rest(self) -> None:
        lru: LruMap[str, int] = LruMap(2)
        lru.set("a", 1)
        lru.set("b", 2)
        lru.get("a")
        lru.set("c", 3)
        self.assertEqual(lru.keys(), ["a", "c"])
        fetched: list[str] = []
        bodies: dict[str, object] = {
            "/guilds/1/roles": [
                {"id": "1", "guild_id": "1", "name": "@everyone", "permissions": 3, "position": 0},
                {"id": "7", "guild_id": "1", "name": "Modo", "permissions": 512, "position": 2},
            ],
            "/guilds/1/members/5": {"user": {"id": "5", "username": "eve"}, "role_ids": ["7"]},
            "/channels/99": {"id": "99", "guild_id": "1", "name": "loin", "kind": "text", "parent_id": None, "position": 9},
        }

        def transport(method: str, url: str, data: bytes | None, headers: dict[str, str], timeout: float) -> tuple[int, dict[str, str], str]:
            path = url.replace("http://127.0.0.1:1/api/v1", "")
            fetched.append(path)
            return answer(bodies.get(path, {}))

        api = RcordApi(RestClient("http://127.0.0.1:1", "t", transport=transport, rate_limit=False))
        cache = BotCache(api, max_channels=3)
        cache.reset(
            {
                "session_id": "s",
                "user": {"id": "100", "username": "bot"},
                "guilds": [{"id": "1", "name": "G", "owner_id": "2"}],
                "channels": [
                    {"id": "10", "guild_id": "1", "name": "cat", "kind": "category", "parent_id": None, "position": 0},
                    {"id": "11", "guild_id": "1", "name": "general", "kind": "text", "parent_id": "10", "position": 1},
                ],
                "application": {"id": "100", "intents": Intents.GUILDS | Intents.GUILD_MEMBERS},
            }
        )
        self.assertTrue(cache.tracks_members)
        self.assertEqual((await cache.guild("1"))["name"], "G")
        self.assertEqual(len(await cache.guild_channels("1")), 2)
        cache.apply("CHANNEL_DELETE", {"id": "10", "guild_id": "1"})
        detached = cache.get_channel("11")
        self.assertIsNotNone(detached)
        self.assertIsNone(None if detached is None else detached["parent_id"])
        for identifier in ("12", "13", "14"):
            cache.apply("CHANNEL_CREATE", {"id": identifier, "guild_id": "1", "name": identifier, "kind": "text", "parent_id": None, "position": int(identifier)})
        self.assertEqual(len(cache.channels), 3)
        self.assertIsNone(cache.get_channel("11"))
        self.assertEqual((await cache.channel("99"))["name"], "loin")
        self.assertEqual(len(await cache.guild_roles("1")), 2)
        await cache.guild_roles("1")
        self.assertEqual(fetched.count("/guilds/1/roles"), 1)
        self.assertEqual((await cache.member("1", "5"))["role_ids"], ["7"])
        cache.apply("GUILD_MEMBER_UPDATE", {"guild_id": "1", "user_id": "5", "role_ids": [], "communication_disabled_until": 50})
        self.assertEqual(cache.get_member("1", "5"), {"user": {"id": "5", "username": "eve"}, "role_ids": [], "timed_out_until": 50})
        cache.apply("GUILD_ROLE_UPDATE", {"id": "7", "guild_id": "1", "name": "Modérateur", "permissions": 512, "position": 2})
        role = cache.get_role("7")
        self.assertEqual(None if role is None else role["name"], "Modérateur")
        self.assertEqual(await cache.member_permissions("1", "2"), ALL_PERMISSIONS)
        self.assertEqual(await cache.member_permissions("1", "5"), 3)
        cache.apply("GUILD_MEMBER_REMOVE", {"guild_id": "1", "user_id": "5"})
        self.assertIsNone(cache.get_member("1", "5"))
        cache.apply("GUILD_DELETE", {"id": "1"})
        self.assertIsNone(cache.get_guild("1"))
        self.assertEqual(len(cache.channels), 0)
        self.assertGreaterEqual(cache.stats.hits, 3)
        disabled = BotCache(api, enabled=False)
        disabled.apply("CHANNEL_CREATE", {"id": "20", "guild_id": "1", "name": "x", "kind": "text", "parent_id": None, "position": 0})
        self.assertIsNone(disabled.get_channel("20"))


class TicketsCog(Cog):
    def __init__(self) -> None:
        super().__init__()
        self.calls: list[str] = []

    ticket = slash_group(SlashCommandBuilder("ticket", "Tickets").add_subcommand(SubcommandBuilder("ouvrir", "Ouvre")), cooldown=60.0)

    @ticket.subcommand("ouvrir")
    async def open_ticket(self, interaction: Interaction) -> None:
        self.calls.append(f"ouvrir:{interaction.user['username']}")

    @slash({"name": "boom", "description": "B"})
    async def boom(self, interaction: Interaction) -> None:
        raise RuntimeError("boom")

    @button("ticket:")
    async def any_ticket(self, interaction: Interaction) -> None:
        self.calls.append("ticket:*")

    @button("ticket:close:")
    async def close_ticket(self, interaction: Interaction) -> None:
        self.calls.append(f"close:{interaction.custom_id_parts[2]}")

    @modal("form")
    async def form(self, interaction: Interaction) -> None:
        self.calls.append(f"form:{interaction.field('a')}")

    @listener("GUILD_MEMBER_ADD")
    async def welcome(self, member: Any) -> None:
        self.calls.append("welcome")


class ClosingTicketsCog(TicketsCog):
    @button("ticket:archive:")
    async def archive(self, interaction: Interaction) -> None:
        self.calls.append("archive")


class GrandChildCog(ClosingTicketsCog):
    name = "petitenfant"


class RouterTest(unittest.IsolatedAsyncioTestCase):
    def test_inherited_cogs_declare_each_route_once_and_conflicts_roll_back(self) -> None:
        self.assertEqual(len(ClosingTicketsCog.declared), 7)
        self.assertEqual(len(GrandChildCog.declared), 7)
        router = InteractionRouter()
        router.add_cog(GrandChildCog())
        self.assertEqual(len(router), 6)
        with self.assertRaisesRegex(BuilderError, "already registered"):
            router.add_cog(ClosingTicketsCog())
        self.assertEqual(len(router), 6)
        self.assertEqual(router.command_names, ["ticket", "boom"])

    async def test_cogs_route_commands_prefixes_modals_and_cooldowns(self) -> None:
        answers: list[Any] = []

        def transport(method: str, url: str, data: bytes | None, headers: dict[str, str], timeout: float) -> tuple[int, dict[str, str], str]:
            answers.append(json.loads(data or b"{}"))
            return answer({})

        rest = RestClient("http://127.0.0.1:1", "t", transport=transport, rate_limit=False)
        cog = TicketsCog()
        self.assertEqual(cog.name, "ticketscog")
        self.assertEqual(len(type(cog).declared), 6)
        router = InteractionRouter()
        router.add_cog(cog)
        user: User = {"id": "5", "username": "eve"}

        def make(identifier: str, data: dict[str, Any]) -> Interaction:
            payload: InteractionPayload = {"id": identifier, "token": "k", "application_id": "1", "guild_id": "2", "channel_id": "3", "user": user, "data": data}
            return Interaction(payload, rest)

        log = __import__("logging").getLogger("rcord_bot.tests")
        log.disabled = True
        opened: dict[str, Any] = {"type": "command", "command_id": "9", "name": "ticket", "options": [{"name": "ouvrir", "type": "subcommand", "value": None, "options": []}]}
        self.assertTrue(await router.dispatch(make("1", opened), log))
        self.assertTrue(await router.dispatch(make("2", opened), log))
        self.assertTrue(await router.dispatch(make("3", {"type": "component", "custom_id": "ticket:close:77", "component_type": "button", "values": []}), log))
        self.assertTrue(await router.dispatch(make("4", {"type": "component", "custom_id": "ticket:open", "component_type": "button", "values": []}), log))
        self.assertTrue(await router.dispatch(make("5", {"type": "modal_submit", "custom_id": "form:1", "fields": [{"custom_id": "a", "value": "x"}]}), log))
        self.assertFalse(await router.dispatch(make("6", {"type": "component", "custom_id": "other", "component_type": "select", "values": ["1"]}), log))
        self.assertTrue(await router.dispatch(make("7", {"type": "command", "command_id": "8", "name": "boom", "options": []}), log))
        self.assertEqual(cog.calls, ["ouvrir:eve", "close:77", "ticket:*", "form:x"])
        self.assertIn("Patientez encore 60 s", json.dumps(answers[0], ensure_ascii=False))
        self.assertIn("Une erreur est survenue", json.dumps(answers[1], ensure_ascii=False))
        self.assertEqual(list(router.specs()), [None])
        with self.assertRaisesRegex(BuilderError, "already registered"):
            router.add_cog(TicketsCog())
        router.remove_cog("ticketscog")
        self.assertEqual(len(router), 0)


class OggTest(unittest.IsolatedAsyncioTestCase):
    async def test_ogg_pages_demux_across_chunks_and_round_trip(self) -> None:
        large = bytes([0xFC]) + bytes([7]) * 599
        packets = [OPUS_SILENCE, large, bytes([0xF8, 1, 2, 3])]
        data = encode_ogg_opus(packets, packets_per_page=2)
        parsed = read_ogg_opus(data)
        self.assertEqual(parsed.head.channels, 2)
        self.assertEqual(parsed.head.sample_rate, 48_000)
        self.assertEqual([len(packet) for packet in parsed.packets], [3, 600, 4])
        pieces = [data[start : start + 7] for start in range(0, len(data), 7)]
        streamed = [len(packet) async for packet in ogg_opus_packets(pieces)]
        self.assertEqual(streamed, [3, 600, 4])
        corrupted = bytearray(data)
        corrupted[-1] ^= 0xFF
        with self.assertRaises(VoiceError):
            read_ogg_opus(bytes(corrupted))
        with self.assertRaisesRegex(VoiceError, "not an Ogg container"):
            OggOpusDemuxer().push(b"ID3 not ogg at all, sorry")
        truncated = OggOpusDemuxer()
        truncated.push(data[:-3])
        with self.assertRaisesRegex(VoiceError, "middle of a page"):
            truncated.end()
        melody = [packet async for packet in ogg_opus_packets(MELODY)]
        self.assertEqual(len(melody), 101)
        self.assertTrue(all(is_bot_opus_packet(packet) for packet in melody))
        pcm = list(sine_wave(seconds=0.1))
        self.assertEqual(len(pcm), 5)
        self.assertEqual(len(pcm[0]), 960 * 2 * 2)


@unittest.skipUnless(shutil.which("ffmpeg"), "ffmpeg is not installed")
class FfmpegTest(unittest.IsolatedAsyncioTestCase):
    async def test_ffmpeg_turns_generated_pcm_and_any_file_into_opus_packets(self) -> None:
        from_pcm = [packet async for packet in ffmpeg_opus(sine_wave(frequency=523.0, seconds=0.5))]
        self.assertGreaterEqual(len(from_pcm), 25)
        self.assertTrue(all(is_bot_opus_packet(packet) for packet in from_pcm))
        from_file = [packet async for packet in ffmpeg_opus(MELODY)]
        self.assertGreaterEqual(len(from_file), 100)
        self.assertTrue(all(is_bot_opus_packet(packet) for packet in from_file))

    async def test_ffmpeg_opens_nothing_outside_the_allowed_protocols(self) -> None:
        for source, protocols in ((MELODY, ["https"]), (f"subfile,,start,0,end,0,,:{MELODY}", None)):
            packets: list[bytes] = []
            with contextlib.suppress(VoiceError):
                packets = [packet async for packet in ffmpeg_opus(source, protocols=protocols)]
            self.assertEqual(packets, [], str(source))


class FakeSession:
    def __init__(self, update: VoiceServerUpdate) -> None:
        self.channel_id = update["channel_id"]
        self.mode = update["mode"]
        self.listeners = 0
        self.closed = False
        self.sent = 0
        self.cut_after: int | None = None
        self._on_close: list[Any] = []

    def on_close(self, callback: Any) -> None:
        self._on_close.append(callback)

    def on_listeners(self, callback: Any) -> None:
        return None

    async def send(self, packet: bytes) -> bool:
        if self.sent == self.cut_after:
            self.closed = True
            asyncio.get_running_loop().call_later(0.01, self.drop)
        if self.closed:
            return False
        self.sent += 1
        return True

    async def close(self) -> None:
        self.closed = True
        for callback in self._on_close:
            callback(True)

    def drop(self) -> None:
        self.closed = True
        for callback in self._on_close:
            callback(False)


def ticket(channel: str) -> VoiceServerUpdate:
    return {
        "guild_id": "1",
        "channel_id": channel,
        "endpoint": "/api/v1/voice/bot",
        "ticket": "t",
        "expires_in_secs": 60,
        "mode": "p2p",
        "frame_ms": 20,
        "packet_max_bytes": 1276,
        "frames_per_second": 50,
    }


class VoiceStateTest(unittest.IsolatedAsyncioTestCase):
    def driver(self, states: list[tuple[str | None, bool]], sessions: list[FakeSession], gateway: dict[str, bool]) -> VoiceDriver:
        async def send_state(guild_id: str, channel_id: str | None, self_mute: bool, self_deaf: bool) -> bool:
            states.append((channel_id, self_mute))
            return gateway["up"]

        async def open_session(update: VoiceServerUpdate) -> VoiceSession:
            session = FakeSession(update)
            sessions.append(session)
            fake: Any = session
            return fake

        log = __import__("logging").getLogger("rcord_bot.tests.voice")
        log.disabled = True
        return VoiceDriver(log, send_state, open_session, lambda: gateway["up"], lambda connection: None)

    async def test_a_connection_reconnects_follows_moves_and_stops_on_terminal_refusals(self) -> None:
        states: list[tuple[str | None, bool]] = []
        sessions: list[FakeSession] = []
        gateway = {"up": True}
        connection = VoiceConnection("1", "10", self.driver(states, sessions, gateway), move_grace=0.02, timeout=0.5)
        events: list[str] = []
        connection.on("reconnecting", lambda value: events.append("reconnecting"))
        connection.on("move", lambda value: events.append(f"move:{value[1]}"))
        connection.on("disconnect", lambda value: events.append(f"disconnect:{value.reason}"))
        await connection.request()
        await connection.accept(ticket("10"))
        self.assertTrue((await connection.wait_until_ready()).ready)
        played = await connection.play(silence(3))
        self.assertEqual((played.frames, played.sent, played.dropped, played.aborted), (3, 3, 0, False))
        with self.assertRaises(VoiceError):
            await connection.play([bytes([0x50, 1])])
        sessions[0].drop()
        await asyncio.sleep(0.08)
        self.assertEqual(states[-1], ("10", False))
        await connection.accept(ticket("10"))
        self.assertTrue(connection.ready)
        sessions[1].drop()
        await connection.accept(ticket("20"))
        self.assertEqual(connection.channel_id, "20")
        gateway["up"] = False
        connection.gateway_lost()
        sessions[2].drop()
        await asyncio.sleep(0.08)
        self.assertEqual(connection.status, "reconnecting")
        gateway["up"] = True
        await connection.gateway_restored()
        self.assertEqual(states[-1], ("20", False))
        connection.refuse({"guild_id": "1", "channel_id": "20", "code": 40087, "message": "no SPEAK"})
        self.assertEqual(connection.status, "disconnected")
        self.assertEqual(events, ["reconnecting", "reconnecting", "move:20", "reconnecting", "reconnecting", "disconnect:refused"])
        removed = VoiceConnection("1", "10", self.driver(states, sessions, gateway), move_grace=0.01)
        await removed.request()
        await removed.accept(ticket("10"))
        removed.observe_removal()
        sessions[-1].drop()
        await asyncio.sleep(0.05)
        self.assertEqual(removed.status, "disconnected")
        bounded = VoiceConnection("1", "10", self.driver(states, sessions, gateway), move_grace=0.005, max_reconnects=1)
        await bounded.request()
        await bounded.accept(ticket("10"))
        sessions[-1].drop()
        await asyncio.sleep(0.04)
        await bounded.accept(ticket("10"))
        sessions[-1].drop()
        await asyncio.sleep(0.04)
        self.assertEqual(bounded.status, "disconnected")

    async def test_a_packet_refused_by_a_cut_goes_out_again_after_the_return(self) -> None:
        for mode, expected in (("pause", (5, 5, 0, 1)), ("drop", (5, 2, 3, 0))):
            states: list[tuple[str | None, bool]] = []
            sessions: list[FakeSession] = []
            connection = VoiceConnection("1", "10", self.driver(states, sessions, {"up": True}), move_grace=0.02)
            await connection.request()
            await connection.accept(ticket("10"))
            sessions[0].cut_after = 2
            playing = asyncio.ensure_future(connection.play(silence(5), while_reconnecting="pause" if mode == "pause" else "drop"))
            await asyncio.sleep(0.15)
            self.assertEqual(playing.done(), mode == "drop")
            await connection.accept(ticket("10"))
            played = await asyncio.wait_for(playing, 2.0)
            self.assertFalse(played.aborted)
            self.assertEqual((played.frames, played.sent, played.dropped, played.interruptions), expected)
            self.assertEqual(sum(session.sent for session in sessions), played.sent)
            await connection.disconnect()

    async def test_a_connection_asks_again_while_its_rights_cannot_be_read_and_never_gives_up_for_that(self) -> None:
        states: list[tuple[str | None, bool]] = []
        sessions: list[FakeSession] = []
        unread: VoiceStateRefused = {"guild_id": "1", "channel_id": "10", "code": 50005, "message": "voice rights could not be read"}
        driver = self.driver(states, sessions, {"up": True})
        connection = VoiceConnection("1", "10", driver, move_grace=0.005, unread_retry=0.005, max_reconnects=1)
        await connection.request()
        await connection.accept(ticket("10"))
        sessions[0].drop()
        await asyncio.sleep(0.05)
        for _ in range(4):
            asked = len(states)
            connection.refuse(unread)
            self.assertEqual(connection.status, "reconnecting")
            await asyncio.sleep(0.05)
            self.assertEqual(len(states), asked + 1)
        await connection.accept(ticket("10"))
        self.assertTrue(connection.ready)
        await connection.disconnect()
        first = VoiceConnection("1", "10", driver)
        await first.request()
        first.refuse(unread)
        self.assertEqual(first.status, "disconnected")


if __name__ == "__main__":
    unittest.main()
