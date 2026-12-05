from __future__ import annotations

import dataclasses
import unittest

from nex_rcord import __version__
from nex_rcord.core.birthday_store import BirthdayStore
from nex_rcord.core.community import Birthday
from nex_rcord.core.economy_store import EconomyStore
from nex_rcord.core.xp_store import XpStore
from tests.slash import Panels, Reply
from tests.support import BOT, GUILD, MEMBER, OTHER, OWNER

AVATAR = "/api/v1/avatars/1004/a1b2.png"
BANNER = "/api/v1/avatars/1004/banniere.png"


class Utilities(unittest.IsolatedAsyncioTestCase):
    async def asyncSetUp(self) -> None:
        self.panels = Panels()
        self.world = self.panels.world
        self.guilds = self.world.guilds

    async def asyncTearDown(self) -> None:
        self.panels.close()

    def t(self, key: str, **values: object) -> str:
        return self.world.catalog.text("fr", key, **values)

    async def slash(self, author: str, path: str, **options: object) -> Reply:
        self.world.clock.advance(11)
        return await self.panels.slash(author, path, **options)

    def fields(self, reply: Reply) -> dict[str, str]:
        return {str(field["name"]): str(field["value"]) for field in reply.embeds[0].get("fields", [])}

    async def test_ping_and_bot_card(self) -> None:
        ping = await self.slash(MEMBER, "ping")
        self.assertTrue(ping.ephemeral)
        self.assertEqual(self.fields(ping)[self.t("info.gateway")], self.t("info.unknown"))
        self.assertIn(self.t("info.uptime"), self.fields(ping))
        card = await self.slash(MEMBER, "info bot")
        fields = self.fields(card)
        self.assertEqual(fields[self.t("info.version")], f"Nex {__version__}")
        self.assertEqual(fields[self.t("info.commands")], self.t("info.commands_count", commands=len(self.panels.registry.commands), menus=len(self.panels.registry.menus)))

    async def test_server_card_counts_members_channels_and_voice(self) -> None:
        card = await self.slash(MEMBER, "info serveur")
        fields = self.fields(card)
        self.assertIn("Café des modos", card.text)
        self.assertEqual(fields[self.t("info.owner")], f"<@{OWNER}>")
        self.assertEqual(fields[self.t("info.members")], self.t("info.members_text", total=6, humans=5, bots=1))
        self.assertEqual(fields[self.t("info.channels")], self.t("info.channels_text", text=5, voice=0, categories=1))
        self.assertEqual(fields[self.t("info.in_voice")], "0")

    async def test_member_avatar_and_banner_handle_what_is_missing(self) -> None:
        member = await self.slash(OTHER, "info membre", membre=MEMBER)
        self.assertIn(f"<@{MEMBER}>", member.text)
        self.assertEqual(self.fields(member)[self.t("info.username")], "camille")
        missing = await self.slash(OTHER, "info avatar", membre=MEMBER)
        self.assertIn(self.t("info.avatar_none", member=f"<@{MEMBER}>"), missing.text)
        no_banner = await self.slash(OTHER, "info banniere", membre=MEMBER)
        self.assertIn(self.t("info.banner_none", member=f"<@{MEMBER}>"), no_banner.text)
        self.assertNotIn("image", no_banner.embeds[0])
        self.guilds.members[MEMBER] = dataclasses.replace(self.guilds.members[MEMBER], avatar_url=AVATAR)
        self.guilds.banners[MEMBER] = BANNER
        avatar = await self.slash(OTHER, "info avatar", membre=MEMBER)
        self.assertEqual(avatar.embeds[0]["image"]["url"], AVATAR)
        banner = await self.slash(OTHER, "info banniere", membre=MEMBER)
        self.assertEqual(banner.embeds[0]["image"]["url"], BANNER)
        self.assertTrue(banner.ephemeral)
        self.assertEqual(banner.uploads, [])
        mine = await self.slash(MEMBER, "info avatar")
        self.assertEqual(mine.embeds[0]["image"]["url"], AVATAR)

    async def test_the_profile_never_shows_a_disabled_module(self) -> None:
        empty = await self.slash(MEMBER, "profil")
        self.assertIn(self.t("profile.empty", member=f"<@{MEMBER}>"), empty.text)
        self.assertNotIn(self.t("profile.levels"), empty.text)
        self.assertNotIn(self.t("profile.economy"), empty.text)
        XpStore(self.world.store).update(GUILD, enabled=True)
        EconomyStore(self.world.store).update(GUILD, enabled=True)
        BirthdayStore(self.world.store).save(GUILD, MEMBER, Birthday(16, 1, None))
        full = await self.slash(OTHER, "profil", membre=MEMBER)
        names = list(self.fields(full))
        self.assertTrue(any(self.t("profile.levels") in name for name in names))
        self.assertTrue(any(self.t("profile.economy") in name for name in names))
        self.assertIn(self.t("profile.birthday_text", day=16, month=self.t("profile.months.1")), full.text)
        robot = await self.slash(OTHER, "profil", membre=BOT)
        self.assertNotIn(self.t("profile.levels"), robot.text)
        self.assertNotIn(self.t("profile.economy"), robot.text)
        XpStore(self.world.store).update(GUILD, enabled=False)
        partial = await self.slash(OTHER, "profil", membre=MEMBER)
        self.assertNotIn(self.t("profile.levels"), partial.text)
        self.assertIn(self.t("profile.economy"), partial.text)


if __name__ == "__main__":
    unittest.main()
