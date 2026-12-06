from __future__ import annotations

import unittest
from typing import Any, cast

from rcord_bot import Permissions

from nex_rcord.cogs.music import MusicCog
from nex_rcord.core.guilds import VoiceMember
from nex_rcord.core.music_store import MusicStore
from nex_rcord.core.player import Player
from tests.slash import CHANNEL, PANEL_MESSAGE, Panels, Reply
from tests.support import BOT, BOT_ROLE, CHIEF, GUILD, HELPER_ROLE, MEMBER, MODERATOR, OTHER, World, role
from tests.test_music import FakeVoice, until

VOICE = "4000"
LOUNGE = "4001"
STEP = 3.5
STALE_MESSAGE = "8801"
BOT_BITS = Permissions.VIEW_CHANNEL | Permissions.SEND_MESSAGES | Permissions.CONNECT | Permissions.SPEAK


class MusicCommands(unittest.IsolatedAsyncioTestCase):
    async def asyncSetUp(self) -> None:
        self.panels = Panels()
        guilds = self.panels.world.guilds
        guilds.role_list = [role(BOT_ROLE, "Nex", 5, BOT_BITS) if entry["id"] == BOT_ROLE else entry for entry in guilds.role_list]
        self.voice = FakeVoice(delay=0.002)
        self.panels.host.voice = self.voice
        command = self.panels.registry.command(("music", "radio"))
        assert command is not None
        self.cog = cast("MusicCog", getattr(command.handler, "__self__"))
        self.listen(MEMBER, OTHER, MODERATOR)

    async def asyncTearDown(self) -> None:
        await self.cog.shutdown()
        self.panels.close()

    async def slash(self, author: str, path: str, **options: object) -> Reply:
        self.panels.world.clock.advance(STEP)
        return await self.panels.slash(author, path, **options)

    async def click(self, author: str, custom_id: str, values: list[str] | None = None, *, message_id: str | None = None) -> Reply:
        self.panels.world.clock.advance(STEP)
        player = self.cog.player(GUILD)
        controller = None if player is None else player.controller_id
        return await self.panels.click(author, custom_id, values, message_id=message_id or controller or PANEL_MESSAGE)

    def listen(self, *users: str, channel: str = VOICE) -> None:
        self.panels.world.guilds.voice = [VoiceMember(BOT, VOICE, True, True), *(VoiceMember(user, channel, False, True) for user in users)]

    def player(self) -> Player:
        found = self.cog.player(GUILD)
        assert found is not None
        return found

    async def test_radio_joins_the_member_channel_and_posts_one_public_controller(self) -> None:
        reply = await self.slash(MEMBER, "music radio", station="lofi")
        self.assertTrue(reply.ephemeral)
        self.assertEqual(self.voice.joins, [(GUILD, VOICE)])
        posted = self.panels.world.sender.posts[-1]
        self.assertEqual(posted.channel_id, CHANNEL)
        ids = str([cast("Any", row).to_dict() for row in posted.components])
        for action in ("mu:station", "mu:pause", "mu:skip", "mu:stop", "mu:loop", "mu:shuffle", "mu:like", "mu:add", "mu:queue", "mu:back", "mu:fwd", "mu:voldown", "mu:volup", "mu:leave", "mu:filter"):
            self.assertIn(f"nexp:{action}", ids, action)
        player = self.player()
        current = player.current
        assert current is not None
        self.assertEqual((current.kind, current.ref, current.requester_id), ("station", "lofi", MEMBER))
        self.assertEqual((player.text_channel_id, player.controller_id), (CHANNEL, posted.message_id))
        await until(lambda: player.position_ms > 0, 50_000)
        self.assertIn("Lofi calme", reply.text)
        listed = await self.slash(OTHER, "music radio")
        self.assertTrue(listed.ephemeral)
        self.assertIs(self.panels.world.sender.posts[-1], posted)
        self.assertEqual(len(listed.option_values("mu:radiopick")), 4)
        again = await self.slash(OTHER, "music nowplaying")
        self.assertTrue(again.ephemeral)
        replaced = self.panels.world.sender.posts[-1]
        self.assertNotEqual(replaced.message_id, posted.message_id)
        retired = self.panels.world.sender.edits[-1]
        self.assertEqual((retired.message_id, retired.components), (posted.message_id, []))

    async def test_an_orphan_controller_is_adopted_and_a_stale_one_is_retired(self) -> None:
        sender = self.panels.world.sender
        await self.slash(MEMBER, "music radio", station="lofi")
        orphan = self.player().controller_id
        assert orphan is not None
        lost = self.cog.players.pop(GUILD)
        await lost.shutdown()
        posts = len(sender.posts)
        adopted = await self.click(MEMBER, "nexp:mu:station", ["pluie"], message_id=orphan)
        self.assertEqual(len(sender.posts), posts)
        self.assertEqual((self.player().text_channel_id, self.player().controller_id), (CHANNEL, orphan))
        self.assertEqual(adopted.custom_ids, [])
        self.panels.world.clock.advance(4)
        await self.cog.flush()
        refreshed = sender.edits[-1]
        self.assertEqual(refreshed.message_id, orphan)
        self.assertIn("nexp:mu:pause", str([cast("Any", row).to_dict() for row in refreshed.components]))
        current = self.player().current
        assert current is not None
        self.assertEqual(current.ref, "pluie")
        stale = await self.click(MEMBER, "nexp:mu:pause", message_id=STALE_MESSAGE)
        self.assertEqual(stale.custom_ids, [])
        self.assertIn("remplacé par un plus récent", stale.text)
        self.assertEqual(self.player().controller_id, orphan)

    async def test_a_member_outside_voice_cannot_start_or_control(self) -> None:
        refused = await self.slash(CHIEF, "music radio", station="pluie")
        self.assertIn("Rejoignez d'abord un salon vocal", refused.text)
        await self.slash(MEMBER, "music radio", station="pluie")
        elsewhere = await self.slash(CHIEF, "music skip")
        self.assertIn(f"<#{VOICE}>", elsewhere.text)
        current = self.player().current
        assert current is not None
        self.assertEqual(current.ref, "pluie")

    async def test_missing_voice_permissions_are_explained(self) -> None:
        guilds = self.panels.world.guilds
        guilds.role_list = [role(BOT_ROLE, "Nex", 5, Permissions.VIEW_CHANNEL | Permissions.SEND_MESSAGES) if entry["id"] == BOT_ROLE else entry for entry in guilds.role_list]
        reply = await self.slash(MEMBER, "music radio", station="lofi")
        self.assertEqual(self.voice.joins, [])
        self.assertIn("Se connecter", reply.text)

    async def test_skip_needs_half_of_the_listeners_rounded_up(self) -> None:
        await self.slash(MEMBER, "music radio", station="vagues")
        first = await self.slash(OTHER, "music skip")
        self.assertIn("1/2", first.text)
        self.assertIsNotNone(self.player().current)
        again = await self.slash(OTHER, "music skip")
        self.assertIn("1/2", again.text)
        second = await self.slash(MODERATOR, "music skip")
        self.assertIn("2/2", second.text)
        self.assertIsNone(self.player().current)

    async def test_deaf_listeners_do_not_count_and_two_listeners_need_one_vote(self) -> None:
        self.panels.world.guilds.voice = [VoiceMember(MEMBER, VOICE, False, True), VoiceMember(OTHER, VOICE, False, True), VoiceMember(MODERATOR, VOICE, False, True, deaf=True)]
        await self.slash(MEMBER, "music radio", station="carillon")
        reply = await self.slash(OTHER, "music skip")
        self.assertIn("1/1", reply.text)
        self.assertIsNone(self.player().current)

    async def test_the_requester_and_the_dj_role_skip_directly(self) -> None:
        await self.slash(MEMBER, "music radio", station="lofi")
        await self.slash(MEMBER, "music play", titre="station:pluie")
        own = await self.slash(MEMBER, "music skip")
        self.assertNotIn("/", own.text)
        current = self.player().current
        assert current is not None
        self.assertEqual(current.ref, "pluie")
        refused = await self.slash(OTHER, "music djrole", role=HELPER_ROLE)
        self.assertIn("Gérer le serveur", refused.text)
        await self.slash(CHIEF, "music djrole", role=HELPER_ROLE)
        self.assertEqual(MusicStore(self.panels.world.store).settings(GUILD).dj_role_id, HELPER_ROLE)
        await self.slash(OTHER, "music skip")
        self.assertIsNone(self.player().current)

    async def test_stop_and_clear_follow_the_same_rules(self) -> None:
        await self.slash(MEMBER, "music radio", station="lofi")
        await self.slash(OTHER, "music play", titre="station:pluie")
        await self.slash(MEMBER, "music play", titre="station:vagues")
        refused = await self.slash(MEMBER, "music remove", position=1)
        self.assertIn("auteur du morceau", refused.text)
        moved = await self.slash(MEMBER, "music move", de=2, vers=1)
        self.assertIn("position 1", moved.text)
        self.assertEqual([entry.ref for entry in self.player().queue], ["vagues", "pluie"])
        vote = await self.slash(MEMBER, "music clearqueue")
        self.assertIn("1/2", vote.text)
        cleared = await self.slash(MODERATOR, "music clearqueue")
        self.assertIn("2 morceau", cleared.text)
        stopped = await self.slash(MEMBER, "music stop")
        self.assertIn("Lecture arrêtée", stopped.text)
        self.assertIsNone(self.player().current)

    async def test_volume_is_kept_per_server_and_explained_without_ffmpeg(self) -> None:
        reply = await self.slash(MEMBER, "music volume", valeur=120)
        self.assertIn("120 %", reply.text)
        self.assertIn("ffmpeg", reply.text)
        restarted = World(self.panels.world.folder)
        try:
            self.assertEqual(MusicStore(restarted.store).settings(GUILD).volume, 120)
        finally:
            restarted.close()
        shown = await self.slash(OTHER, "music volume")
        self.assertIn("120 %", shown.text)
        await self.slash(MEMBER, "music radio", station="lofi")
        self.assertEqual(self.player().volume, 120)
        silent = await self.slash(MEMBER, "music volume", valeur=0)
        self.assertNotIn("ffmpeg", silent.text)

    async def test_join_moves_without_losing_the_queue(self) -> None:
        await self.slash(MEMBER, "music radio", station="lofi")
        await self.slash(MEMBER, "music play", titre="station:pluie")
        self.listen(MEMBER, channel=LOUNGE)
        moved = await self.slash(MEMBER, "music join")
        self.assertIn(f"<#{LOUNGE}>", moved.text)
        self.assertEqual(self.voice.links[GUILD].channel_id, LOUNGE)
        self.assertEqual([entry.ref for entry in self.player().queue], ["pluie"])
        current = self.player().current
        assert current is not None
        self.assertEqual(current.ref, "lofi")

    async def test_leave_with_other_listeners_needs_the_dj_role(self) -> None:
        await self.slash(MEMBER, "music radio", station="lofi")
        refused = await self.slash(MEMBER, "music leave")
        self.assertIn("rôle DJ", refused.text)
        self.listen(MEMBER)
        left = await self.slash(MEMBER, "music leave")
        self.assertIn("quitté", left.text)
        self.assertTrue(self.voice.links[GUILD].left)
        self.assertIsNone(self.cog.player(GUILD))

    async def test_controller_edits_are_throttled_to_one_every_four_seconds(self) -> None:
        clock = self.panels.world.clock
        sender = self.panels.world.sender
        await self.slash(MEMBER, "music radio", station="lofi")
        await self.click(OTHER, "nexp:mu:skip")
        self.assertIn(GUILD, self.cog.dirty)
        before = len(sender.edits)
        await self.cog.flush()
        self.assertEqual(len(sender.edits), before)
        clock.advance(4)
        await self.cog.flush()
        self.assertEqual(len(sender.edits), before + 1)
        await self.cog.flush()
        self.assertEqual(len(sender.edits), before + 1)
        clock.advance(10)
        await self.cog.flush()
        self.assertEqual(len(sender.edits), before + 2)

    async def test_nex_leaves_after_the_idle_delay_when_nobody_listens(self) -> None:
        clock = self.panels.world.clock
        await self.slash(CHIEF, "music idle", delai="1m")
        await self.slash(MEMBER, "music radio", station="lofi")
        await self.cog.idle_check()
        self.assertIsNone(self.player().idle_since)
        self.listen()
        await self.cog.idle_check()
        clock.advance(59)
        await self.cog.idle_check()
        self.assertIsNotNone(self.cog.player(GUILD))
        clock.advance(2)
        await self.cog.idle_check()
        self.assertIsNone(self.cog.player(GUILD))
        self.assertTrue(self.voice.links[GUILD].left)
        retired = self.panels.world.sender.edits[-1]
        self.assertEqual(retired.components, [])

    async def test_play_suggests_stations_and_refuses_plain_http(self) -> None:
        choices = await self.panels.autocomplete(MEMBER, "music play", "titre", "plu")
        self.assertIn("station:pluie", [choice["value"] for choice in choices])
        refused = await self.slash(MEMBER, "music play", titre="http://radio.example/flux.opus")
        self.assertIn("https://", refused.text)
        unknown = await self.slash(MEMBER, "music play", titre="zzz introuvable")
        self.assertIn("zzz introuvable", unknown.text)

    async def test_playlists_are_created_filled_and_played_from_the_panel(self) -> None:
        await self.slash(MEMBER, "music radio", station="lofi")
        home = await self.slash(MEMBER, "music playlist")
        form = await self.click(MEMBER, home.control("mu:plnew")["custom_id"])
        created = await self.panels.submit(MEMBER, form.body["custom_id"], {"nom": "Calme"})
        self.assertIn("Calme", created.text)
        added = await self.click(MEMBER, created.control("mu:pladd")["custom_id"])
        self.assertIn("Lofi calme", added.text)
        store = MusicStore(self.panels.world.store)
        saved = store.playlist(GUILD, MEMBER, "calme")
        assert saved is not None
        self.assertEqual([entry.ref for entry in saved.tracks], ["lofi"])
        choices = await self.panels.autocomplete(MEMBER, "music playlist", "nom", "cal")
        self.assertEqual([choice["value"] for choice in choices], ["Calme"])
        await self.slash(MEMBER, "music stop")
        page = await self.slash(MEMBER, "music playlist", nom="calme")
        await self.click(MEMBER, page.control("mu:plplay")["custom_id"])
        current = self.player().current
        assert current is not None
        self.assertEqual(current.ref, "lofi")
        liked = await self.click(OTHER, "nexp:mu:like")
        self.assertIn("aimés", liked.text)
        self.assertTrue(store.is_liked(GUILD, OTHER, "station", "lofi"))


if __name__ == "__main__":
    unittest.main()
