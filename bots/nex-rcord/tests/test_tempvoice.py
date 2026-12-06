from __future__ import annotations

import unittest
from typing import Any, cast

from rcord_bot import ForbiddenError, Permissions

from nex_rcord.cogs.tempvoice import BOT_BITS, GUILD_BITS, OWNER_BITS, TEXT_BITS, TempVoiceCog
from nex_rcord.core.community import channel_name, check_template, game_name, merge_overwrite
from nex_rcord.core.errors import InvalidArgument
from nex_rcord.core.events import VoiceChange
from nex_rcord.core.guilds import ChannelInfo, Overwrite, VoiceMember
from nex_rcord.core.tempvoice_store import TempChannel, TempVoiceStore
from tests.slash import Panels, Reply
from tests.support import BOT, BOT_ROLE, CATEGORY, CHIEF, GENERAL, GUILD, MEMBER, MODERATOR, OTHER, World, role

STEP = 3.5
HUB = "2010"
NATIVE = "2011"
VIEW = Permissions.VIEW_CHANNEL
CONNECT = Permissions.CONNECT
SPEAK = Permissions.SPEAK
SEND = Permissions.SEND_MESSAGES
ATTACH = Permissions.ATTACH_FILES


class Naming(unittest.TestCase):
    def test_the_game_variable_ignores_music_and_falls_back(self) -> None:
        activities = [("listening", "Spotify"), ("playing", "Spotify"), ("playing", "Minecraft")]
        self.assertEqual(game_name(activities), "Minecraft")
        self.assertEqual(channel_name("{game} · {user}", "Camille", activities), "Minecraft · Camille")
        self.assertEqual(channel_name("{game} · {user}", "Camille", [("playing", "spotify")]), "Discussion · Camille")
        self.assertEqual(channel_name("{game}", "Camille"), "Discussion")
        self.assertIsNone(game_name([("listening", "Spotify")]))

    def test_names_are_cleaned_and_truncated(self) -> None:
        long = channel_name("Salon de {user}", "Camille" * 20)
        self.assertEqual(len(long), 64)
        self.assertTrue(long.endswith("…"))
        self.assertEqual(channel_name("Salon de {user}", "Ca​mi\nlle"), "Salon de Camille")
        self.assertEqual(channel_name("{user}", "   "), "membre")

    def test_templates_only_accept_known_variables(self) -> None:
        self.assertEqual(check_template("  Salon de {user}   ({game}) "), "Salon de {user} ({game})")
        for raw, key in (("Salon de {pseudo}", "tempvoice.unknown_variable"), ("   ", "tempvoice.bad_template"), ("x" * 101, "tempvoice.bad_template")):
            with self.assertRaises(InvalidArgument) as caught:
                check_template(raw)
            self.assertEqual(caught.exception.key, key, raw)

    def test_overwrites_are_merged_without_losing_other_bits(self) -> None:
        self.assertEqual(merge_overwrite(SEND, ATTACH, refuse=CONNECT), (SEND, ATTACH | CONNECT))
        self.assertEqual(merge_overwrite(SEND | CONNECT, ATTACH, refuse=CONNECT), (SEND, ATTACH | CONNECT))
        self.assertEqual(merge_overwrite(SEND, ATTACH | CONNECT, lift=CONNECT), (SEND, ATTACH))
        self.assertEqual(merge_overwrite(VIEW, CONNECT, grant=CONNECT), (VIEW | CONNECT, 0))
        self.assertEqual(merge_overwrite(VIEW | SPEAK, 0, drop=SPEAK), (VIEW, 0))


class TempStorage(unittest.TestCase):
    def setUp(self) -> None:
        self.world = World()
        self.tv = TempVoiceStore(self.world.store)

    def tearDown(self) -> None:
        self.world.close()

    def test_one_channel_per_owner_and_transfer_rules(self) -> None:
        first = self.tv.reserve(GUILD, HUB, MEMBER, 0)
        assert first is not None
        self.assertIsNone(self.tv.reserve(GUILD, HUB, MEMBER, 0))
        self.assertIsNotNone(self.tv.reserve(GUILD, HUB, OTHER, 0))
        with self.assertRaises(InvalidArgument) as caught:
            self.tv.transfer(first.temp_id, OTHER)
        self.assertEqual(caught.exception.key, "tempvoice.target_owns_one")
        self.assertEqual(self.tv.transfer(first.temp_id, MODERATOR).owner_id, MODERATOR)
        with self.assertRaises(InvalidArgument) as caught:
            self.tv.set_hubs(GUILD, [str(3_000 + index) for index in range(6)])
        self.assertEqual(caught.exception.key, "tempvoice.too_many_hubs")
        with self.assertRaises(InvalidArgument):
            self.tv.set_limit(first.temp_id, 100)
        with self.assertRaises(InvalidArgument):
            self.tv.update(GUILD, name_template="{pseudo}")
        self.assertEqual(len(self.tv.stale_creating(int(self.world.clock()) + 1)), 2)


class TempVoiceJourney(unittest.IsolatedAsyncioTestCase):
    async def asyncSetUp(self) -> None:
        self.panels = Panels()
        self.world = self.panels.world
        guilds = self.world.guilds
        guilds.role_list = [role(BOT_ROLE, "Nex", 5, GUILD_BITS) if entry["id"] == BOT_ROLE else entry for entry in guilds.role_list]
        guilds.channel_list.extend([ChannelInfo(HUB, "Créer un salon", "voice", CATEGORY), ChannelInfo(NATIVE, "Générateur", "voice", None, True)])
        guilds.channel_guilds.update({HUB: GUILD, NATIVE: GUILD})
        self.cog = self.cog_of(self.panels)
        self.tv = TempVoiceStore(self.world.store)

    async def asyncTearDown(self) -> None:
        self.panels.close()

    def cog_of(self, panels: Panels) -> TempVoiceCog:
        section = panels.host.sections.get("vocaux")
        assert section is not None
        return cast("TempVoiceCog", getattr(section.build, "__self__"))

    async def slash(self, author: str, path: str, **options: object) -> Reply:
        self.world.clock.advance(STEP)
        return await self.panels.slash(author, path, **options)

    async def click(self, author: str, custom_id: str, values: list[str] | None = None) -> Reply:
        self.world.clock.advance(STEP)
        return await self.panels.click(author, custom_id, values)

    async def submit(self, author: str, custom_id: str, fields: dict[str, str]) -> Reply:
        self.world.clock.advance(STEP)
        return await self.panels.submit(author, custom_id, fields)

    async def configure(self, *, text: bool = False) -> Reply:
        home = await self.slash(CHIEF, "config voir")
        section = await self.click(CHIEF, home.control("cfg:community")["custom_id"], ["vocaux"])
        self.assertIn("Aucun hub réglé", section.text)
        wrong = await self.click(CHIEF, section.control("tvc:hubs")["custom_id"], [GENERAL])
        self.assertIn("n’est pas un salon vocal", wrong.text)
        native = await self.click(CHIEF, section.control("tvc:hubs")["custom_id"], [NATIVE])
        self.assertIn("générateur natif", native.text)
        section = await self.click(CHIEF, section.control("tvc:hubs")["custom_id"], [HUB])
        self.assertIn("1 salon(s) hub enregistré(s)", section.text)
        if text:
            section = await self.click(CHIEF, section.control("tvc:text")["custom_id"])
            self.assertIn("Chaque nouveau salon reçoit un salon texte privé", section.text)
        return section

    async def join(self, user: str, channel: str | None, *, bot: bool = False) -> None:
        guilds = self.world.guilds
        guilds.voice = [entry for entry in guilds.voice if entry.user_id != user]
        if channel is not None:
            guilds.voice.append(VoiceMember(user, channel, bot, True))
        await self.cog.voice_changed(VoiceChange(GUILD, user, channel, bot))

    async def spawned(self, owner: str = MEMBER) -> TempChannel:
        await self.join(owner, HUB)
        temp = self.tv.by_owner(GUILD, owner)
        assert temp is not None and temp.channel_id is not None
        self.assertEqual(temp.status, "active")
        return temp

    def creations(self) -> list[tuple[str, ...]]:
        return [call for call in self.world.guilds.calls if call[0] == "create_voice_channel"]

    def overwrite(self, channel: str, target: str) -> Overwrite:
        return self.world.guilds.overwrite_map[(channel, target)]

    async def test_joining_the_hub_creates_a_channel_moves_the_member_and_posts_the_panel(self) -> None:
        await self.configure()
        temp = await self.spawned()
        voice = temp.channel_id
        assert voice is not None
        self.assertEqual(self.creations(), [("create_voice_channel", voice, "Salon de Camille", CATEGORY, "0")])
        self.assertIn(("move_member", MEMBER, voice), self.world.guilds.calls)
        self.assertEqual(self.overwrite(voice, BOT).allow, BOT_BITS)
        self.assertEqual(self.overwrite(voice, MEMBER).allow, OWNER_BITS)
        panel = self.world.sender.posts[-1]
        self.assertEqual((panel.channel_id, panel.content), (voice, f"<@{MEMBER}>"))
        self.assertIn(f"nexp:tv:lock:{temp.temp_id}", str([cast("Any", row).to_dict() for row in panel.components]))
        await self.join(MEMBER, HUB)
        self.assertEqual(len(self.creations()), 1)
        self.assertEqual(self.world.guilds.calls[-1], ("move_member", MEMBER, voice))
        await self.join(BOT, HUB, bot=True)
        await self.join(CHIEF, HUB)
        self.assertEqual(len(self.creations()), 1)
        self.assertIsNone(self.tv.by_owner(GUILD, CHIEF))
        refusals = [text for user, text in self.world.sender.dms if user == CHIEF]
        self.assertEqual(len(refusals), 1)
        self.assertIn("rcord interdit à un robot de déplacer le propriétaire du serveur", refusals[0])
        await self.join(CHIEF, None)
        await self.join(CHIEF, HUB)
        self.assertEqual(len([user for user, _ in self.world.sender.dms if user == CHIEF]), 1)
        self.world.clock.advance(3600)
        await self.join(CHIEF, None)
        await self.join(CHIEF, HUB)
        self.assertEqual(len([user for user, _ in self.world.sender.dms if user == CHIEF]), 2)
        summary = await self.slash(CHIEF, "config voir")
        self.assertIn("1 hub(s) · 1 salon(s) actif(s)", summary.text)

    async def test_j51e_the_channel_takes_the_game_a_member_shares_and_nothing_is_read_without_the_variable(self) -> None:
        await self.configure()
        guilds = self.world.guilds
        self.panels.registry.official = True
        guilds.shared_activities[MEMBER] = (("listening", "Spotify"), ("playing", "  Hades   II "))
        plain = await self.spawned()
        assert plain.channel_id is not None
        self.assertEqual(self.creations()[-1][2], "Salon de Camille")
        self.assertFalse([call for call in guilds.calls if call[0] == "activities"])
        await self.leave_and_sweep()
        self.tv.update(GUILD, name_template="{game} · {user}")
        await self.join(MEMBER, HUB)
        self.assertEqual(self.creations()[-1][2], "Hades II · Camille")
        self.assertIn(("activities", GUILD, MEMBER), guilds.calls)
        playing = self.tv.by_owner(GUILD, MEMBER)
        assert playing is not None and playing.channel_id is not None
        rename = await self.click(MEMBER, f"nexp:tv:rename:{playing.temp_id}")
        await self.submit(MEMBER, rename.body["custom_id"], {"nom": "Partie de {game}"})
        self.assertEqual(next(entry.name for entry in guilds.channel_list if entry.channel_id == playing.channel_id), "Partie de Hades II")
        guilds.shared_activities[MEMBER] = ()
        await self.leave_and_sweep()
        await self.join(MEMBER, HUB)
        self.assertEqual(self.creations()[-1][2], "Discussion · Camille")
        await self.leave_and_sweep()
        guilds.shared_activities[MEMBER] = (("playing", "Hades II"),)
        self.panels.registry.official = False
        asked = len([call for call in guilds.calls if call[0] == "activities"])
        await self.join(MEMBER, HUB)
        self.assertEqual(self.creations()[-1][2], "Discussion · Camille")
        self.assertEqual(len([call for call in guilds.calls if call[0] == "activities"]), asked)

    async def leave_and_sweep(self) -> None:
        await self.join(MEMBER, None)
        self.world.clock.advance(20)
        await self.cog.sweep()
        self.world.clock.advance(15)
        await self.cog.sweep()
        self.assertIsNone(self.tv.by_owner(GUILD, MEMBER))

    async def test_the_name_template_says_what_game_becomes_on_rcord(self) -> None:
        section = await self.configure()
        form = await self.click(CHIEF, section.control("tvc:template")["custom_id"])
        self.assertEqual(form.kind, "modal")
        plain = await self.submit(CHIEF, form.body["custom_id"], {"modele": "Coin de {user}"})
        self.assertIn("Coin de", plain.text)
        self.assertNotIn("{game} devient", plain.text)
        playing = await self.submit(CHIEF, form.body["custom_id"], {"modele": "{user} · {game}"})
        self.assertIn("· Discussion", playing.text)
        self.assertIn("{game} affiche « Discussion » : seul le bot officiel de l’instance peut lire le jeu", playing.text)
        self.panels.registry.official = True
        shared = await self.submit(CHIEF, form.body["custom_id"], {"modele": "{user} · {game}"})
        self.assertIn("{game} devient le jeu que le membre partage sur les serveurs", shared.text)
        self.assertEqual(self.tv.settings(GUILD).name_template, "{user} · {game}")

    async def test_a_failed_move_removes_the_half_created_channel(self) -> None:
        await self.configure()
        self.world.guilds.scripted["move_member"] = [ForbiddenError(403, 50013, "missing permissions", method="PATCH", path="/fake")]
        await self.join(MEMBER, HUB)
        created = self.creations()
        self.assertEqual(len(created), 1)
        self.assertIn(("delete_channel", created[0][1]), self.world.guilds.calls)
        self.assertIsNone(self.tv.by_owner(GUILD, MEMBER))
        self.assertEqual(self.world.sender.posts, [])

    async def test_the_controls_merge_overwrites_and_keep_present_members_inside(self) -> None:
        await self.configure()
        temp = await self.spawned()
        voice = temp.channel_id
        assert voice is not None
        tid = temp.temp_id
        self.world.guilds.overwrite_map[(voice, GUILD)] = Overwrite(voice, GUILD, "role", SEND, ATTACH)
        await self.join(OTHER, voice)
        stranger = await self.click(MODERATOR, f"nexp:tv:lock:{tid}")
        self.assertIn(f"Seul <@{MEMBER}> ou le staff", stranger.text)
        locked = await self.click(MEMBER, f"nexp:tv:lock:{tid}")
        self.assertEqual(locked.kind, "update_message")
        self.assertIn("🔒 Verrouillé", locked.text)
        self.assertEqual((self.overwrite(voice, GUILD).allow, self.overwrite(voice, GUILD).deny), (SEND, ATTACH | CONNECT))
        self.assertTrue(self.overwrite(voice, OTHER).allow & CONNECT)
        await self.click(MEMBER, f"nexp:tv:hide:{tid}")
        self.assertTrue(self.overwrite(voice, GUILD).deny & VIEW)
        self.assertTrue(self.overwrite(voice, OTHER).allow & VIEW)
        self.assertEqual(self.overwrite(voice, MEMBER).allow & (VIEW | CONNECT), VIEW | CONNECT)
        shown = await self.click(MEMBER, f"nexp:tv:hide:{tid}")
        self.assertEqual(shown.kind, "update_message")
        self.assertFalse(self.overwrite(voice, GUILD).deny & VIEW)
        await self.click(MEMBER, f"nexp:tv:hide:{tid}")
        self.assertTrue(self.overwrite(voice, GUILD).deny & VIEW)
        muted = await self.click(MEMBER, f"nexp:tv:mute:{tid}")
        self.assertIn("Coupés", muted.text)
        self.assertTrue(self.overwrite(voice, GUILD).deny & SPEAK)
        self.assertTrue(self.overwrite(voice, MEMBER).allow & SPEAK)
        unlocked = await self.click(CHIEF, f"nexp:tv:lock:{tid}")
        self.assertIn("🔓 Ouvert", unlocked.text)
        everyone = self.overwrite(voice, GUILD)
        self.assertEqual((everyone.allow, everyone.deny), (SEND, ATTACH | VIEW | SPEAK))
        current = self.tv.temp(tid)
        assert current is not None
        self.assertEqual((current.locked, current.hidden, current.muted), (False, True, True))

    async def test_limit_rename_and_transfer_survive_a_restart(self) -> None:
        await self.configure()
        temp = await self.spawned()
        voice = temp.channel_id
        assert voice is not None
        tid = temp.temp_id
        form = await self.click(MEMBER, f"nexp:tv:limit:{tid}")
        self.assertEqual(form.kind, "modal")
        too_many = await self.submit(MEMBER, form.body["custom_id"], {"limite": "120"})
        self.assertNotIn("update_message", too_many.kind)
        limited = await self.submit(MEMBER, form.body["custom_id"], {"limite": "5"})
        self.assertIn(("edit_channel", voice, "", "5"), self.world.guilds.calls)
        self.assertEqual(self.world.guilds.user_limits[voice], 5)
        self.assertIn("'value': '5'", str(limited.embeds))
        stored = self.tv.temp(tid)
        assert stored is not None
        restarted = self.cog_of(Panels(self.world))
        self.assertIn("'value': '5'", str([cast("Any", embed).to_dict() for embed in restarted.control_panel(stored).embeds]))
        rename = await self.click(MEMBER, f"nexp:tv:rename:{tid}")
        await self.submit(MEMBER, rename.body["custom_id"], {"nom": "Soirée " + "x" * 90})
        renamed = next(entry.name for entry in self.world.guilds.channel_list if entry.channel_id == voice)
        self.assertEqual(len(renamed), 64)
        self.assertTrue(renamed.startswith("Soirée x") and renamed.endswith("…"))
        give = await self.click(MEMBER, f"nexp:tv:give:{tid}")
        self.assertTrue(give.ephemeral)
        absent = await self.click(MEMBER, give.control("tvo:give")["custom_id"], [MODERATOR])
        self.assertIn("doit être présent dans le salon", absent.text)
        await self.join(OTHER, voice)
        done = await self.click(MEMBER, give.control("tvo:give")["custom_id"], [OTHER])
        self.assertIn(f"<@{OTHER}> est maintenant propriétaire", done.text)
        moved = self.tv.temp(tid)
        assert moved is not None
        self.assertEqual(moved.owner_id, OTHER)
        self.assertEqual(self.overwrite(voice, OTHER).allow & OWNER_BITS, OWNER_BITS)
        self.assertEqual(self.world.sender.edits[-1].content, f"<@{OTHER}>")
        refused = await self.click(MEMBER, f"nexp:tv:lock:{tid}")
        self.assertIn(f"Seul <@{OTHER}>", refused.text)

    async def test_empty_and_orphan_channels_are_cleaned(self) -> None:
        await self.configure()
        temp = await self.spawned()
        voice = temp.channel_id
        await self.join(MEMBER, None)
        self.assertIsNotNone(self.tv.temp(temp.temp_id))
        self.world.clock.advance(20)
        await self.cog.sweep()
        self.assertIsNotNone(self.tv.temp(temp.temp_id))
        self.world.clock.advance(15)
        await self.cog.sweep()
        self.assertIsNone(self.tv.temp(temp.temp_id))
        self.assertIn(("delete_channel", voice), self.world.guilds.calls)
        second = await self.spawned()
        self.world.clock.advance(20)
        await self.join(MEMBER, None)
        self.assertIsNone(self.tv.temp(second.temp_id))
        self.assertIn(("delete_channel", second.channel_id), self.world.guilds.calls)
        orphan = await self.spawned(OTHER)
        self.world.guilds.channel_list = [entry for entry in self.world.guilds.channel_list if entry.channel_id != orphan.channel_id]
        stale = self.tv.reserve(GUILD, HUB, MODERATOR, 0)
        assert stale is not None
        self.world.clock.advance(121)
        await self.cog_of(Panels(self.world)).sweep()
        self.assertIsNone(self.tv.temp(orphan.temp_id))
        self.assertIsNone(self.tv.temp(stale.temp_id))
        self.assertEqual(self.tv.of_guild(GUILD), [])

    async def test_the_private_text_channel_follows_the_people_in_the_voice_channel(self) -> None:
        await self.configure(text=True)
        temp = await self.spawned()
        voice, text = temp.channel_id, temp.text_channel_id
        assert voice is not None and text is not None
        order = [call[2] for call in self.world.guilds.calls if call[0] == "set_overwrite" and call[1] == text]
        self.assertEqual(order, [BOT, MEMBER, GUILD])
        self.assertEqual(self.overwrite(text, GUILD).deny, VIEW)
        self.assertEqual(self.world.sender.posts[-1].channel_id, text)
        await self.join(OTHER, voice)
        self.assertEqual(self.overwrite(text, OTHER).allow, TEXT_BITS)
        await self.join(OTHER, None)
        self.assertNotIn((text, OTHER), self.world.guilds.overwrite_map)
        self.assertIn((text, MEMBER), self.world.guilds.overwrite_map)
        self.world.clock.advance(20)
        await self.join(MEMBER, None)
        self.assertIn(("delete_channel", text), self.world.guilds.calls)
        self.assertIn(("delete_channel", voice), self.world.guilds.calls)
