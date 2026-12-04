from __future__ import annotations

import random
import tempfile
import unittest
from pathlib import Path

from rcord_bot import Permissions, ServerError

from nex_rcord.core.errors import InvalidArgument
from nex_rcord.core.guilds import MemberInfo
from nex_rcord.core.shop_store import Draft, ShopStore
from nex_rcord.core.xp_store import XpStore

from .slash import Panels, Reply
from .support import BOT_ROLE, GUILD, MEMBER, OTHER, OWNER, World, role

VIP = "3050"
SENSITIVE = "3051"
ABOVE = "3052"
HOUR = 3_600


def set_bot(world: World, bits: int) -> None:
    world.guilds.role_list = [role(BOT_ROLE, "Nex", 5, bits) if entry["id"] == BOT_ROLE else entry for entry in world.guilds.role_list]


def furnish(world: World) -> None:
    world.guilds.role_list.extend([role(VIP, "VIP", 2), role(SENSITIVE, "Videur", 2, Permissions.KICK_MEMBERS), role(ABOVE, "Haut", 7)])
    set_bot(world, Permissions.MODERATE_MEMBERS | Permissions.KICK_MEMBERS | Permissions.MANAGE_GUILD)


def key_of(action: object) -> str:
    try:
        if callable(action):
            action()
    except InvalidArgument as error:
        return error.key
    return ""


class Catalogue(unittest.TestCase):
    def setUp(self) -> None:
        self.world = World()
        self.panels = Panels(self.world)
        self.bank = self.panels.host.economy()
        self.shop: ShopStore = self.bank.shop
        self.economy = self.bank.economy
        self.economy.update(GUILD, enabled=True)
        self.now = int(self.world.clock())

    def tearDown(self) -> None:
        self.panels.close()

    def test_stock_is_taken_atomically_and_a_sold_out_item_costs_nothing(self) -> None:
        item = self.shop.add(GUILD, Draft(name="Badge doré", category="Objets", kind="item", price=100, stock=1), self.now)
        self.assertEqual((item.number, item.category, item.stock), (1, "objets", 1))
        bought = self.shop.buy(GUILD, MEMBER, item.number, self.now)
        self.assertEqual(bought.account.wallet, 400)
        self.assertEqual(key_of(lambda: self.shop.buy(GUILD, OTHER, item.number, self.now)), "shop.sold_out")
        self.assertFalse(self.economy.account(GUILD, OTHER).exists)
        stored = self.shop.item(GUILD, item.number)
        assert stored is not None
        self.assertEqual((stored.stock, stored.sold), (0, 1))
        self.assertEqual(self.shop.held(GUILD, MEMBER, item.number), 1)
        self.world.db.execute("UPDATE shop_items SET stock = 0 WHERE guild_id = ?", (GUILD,))
        with self.assertRaises(Exception):
            self.world.db.execute("UPDATE shop_items SET stock = -1 WHERE guild_id = ?", (GUILD,))

    def test_a_purchase_without_money_changes_nothing(self) -> None:
        item = self.shop.add(GUILD, Draft(name="Trône", category="", kind="item", price=900, stock=3), self.now)
        self.assertEqual(key_of(lambda: self.shop.buy(GUILD, MEMBER, item.number, self.now)), "economy.not_enough")
        stored = self.shop.item(GUILD, item.number)
        assert stored is not None
        self.assertEqual((stored.stock, stored.sold, stored.category), (3, 0, "divers"))
        self.economy.open_account(GUILD, MEMBER, self.now)
        self.assertEqual(key_of(lambda: self.shop.buy(GUILD, MEMBER, item.number, self.now)), "economy.not_enough")
        self.assertEqual(self.economy.account(GUILD, MEMBER).wallet, 500)
        self.assertEqual(self.shop.inventory(GUILD, MEMBER), [])

    def test_drafts_are_checked(self) -> None:
        self.assertEqual(key_of(lambda: self.shop.add(GUILD, Draft(name="#12", category="", kind="item", price=1), self.now)), "shop.name_invalid")
        self.assertEqual(key_of(lambda: self.shop.add(GUILD, Draft(name="VIP", category="", kind="role", price=1), self.now)), "shop.role_needed")
        self.assertEqual(key_of(lambda: self.shop.add(GUILD, Draft(name="VIP", category="", kind="temp_role", price=1, role_id=VIP), self.now)), "shop.duration_needed")
        self.assertEqual(key_of(lambda: self.shop.add(GUILD, Draft(name="Potion", category="", kind="xp", price=1), self.now)), "shop.value_needed")
        self.shop.add(GUILD, Draft(name="Café", category="", kind="item", price=1), self.now)
        self.assertEqual(key_of(lambda: self.shop.add(GUILD, Draft(name="  CAFE ", category="", kind="item", price=1), self.now)), "shop.name_taken")
        self.assertEqual(self.shop.find(GUILD, "café").number, 1)
        self.assertEqual(self.shop.find(GUILD, "#1").name, "Café")
        self.assertEqual(key_of(lambda: self.shop.find(GUILD, "thé")), "shop.item_unknown")

    def test_a_temporary_role_bought_again_is_extended(self) -> None:
        item = self.shop.add(GUILD, Draft(name="VIP", category="rôles", kind="temp_role", price=100, role_id=VIP, duration_secs=HOUR), self.now)
        first = self.shop.buy(GUILD, MEMBER, item.number, self.now)
        self.assertEqual((first.previous_expiry, first.expires_at), (None, self.now + HOUR))
        second = self.shop.buy(GUILD, MEMBER, item.number, self.now + 600)
        self.assertEqual((second.previous_expiry, second.expires_at), (self.now + HOUR, self.now + 2 * HOUR))
        self.shop.refund(second, self.now + 601)
        entry = self.shop.temp_role(GUILD, MEMBER, VIP)
        assert entry is not None
        self.assertEqual(entry.expires_at, self.now + HOUR)
        self.shop.refund(first, self.now + 602)
        self.assertIsNone(self.shop.temp_role(GUILD, MEMBER, VIP))
        self.assertEqual(self.economy.account(GUILD, MEMBER).wallet, 500)

    def test_money_and_jail_consumables(self) -> None:
        purse = self.shop.add(GUILD, Draft(name="Bourse", category="", kind="money", price=50, value_min=100, value_max=200), self.now)
        key = self.shop.add(GUILD, Draft(name="Clé", category="", kind="jail", price=50), self.now)
        self.shop.buy(GUILD, MEMBER, purse.number, self.now)
        self.shop.buy(GUILD, MEMBER, key.number, self.now)
        used, amount, account = self.shop.use_money(GUILD, MEMBER, purse.number, self.now, random.Random(4))
        self.assertEqual(used.number, purse.number)
        self.assertTrue(100 <= amount <= 200)
        self.assertEqual(account.wallet, 400 + amount)
        self.assertEqual(self.shop.held(GUILD, MEMBER, purse.number), 0)
        self.assertEqual(key_of(lambda: self.shop.use_money(GUILD, MEMBER, purse.number, self.now, random.Random(4))), "shop.not_owned")
        self.assertEqual(key_of(lambda: self.shop.use_jail(GUILD, MEMBER, key.number, self.now)), "shop.not_jailed")
        self.assertEqual(self.shop.held(GUILD, MEMBER, key.number), 1)
        self.economy.jail(GUILD, MEMBER, self.now + 600, self.now)
        _, freed = self.shop.use_jail(GUILD, MEMBER, key.number, self.now + 10)
        self.assertEqual(freed.jailed_until, 0)
        self.assertEqual(self.shop.held(GUILD, MEMBER, key.number), 0)
        kinds = [entry.kind for entry in self.economy.history(GUILD, MEMBER, 0, 20)[0]]
        self.assertIn("item_money", kinds)


class ShopCommands(unittest.IsolatedAsyncioTestCase):
    def setUp(self) -> None:
        self.temp = tempfile.TemporaryDirectory()
        self.folder = Path(self.temp.name)
        self.world = World(self.folder)
        furnish(self.world)
        self.panels = Panels(self.world)
        self.bank = self.panels.host.economy()
        self.bank.economy.update(GUILD, enabled=True)

    def tearDown(self) -> None:
        self.panels.close()
        self.temp.cleanup()

    def text(self, key: str, **values: object) -> str:
        return self.world.catalog.text("fr", key, **values)

    def wallet(self, user_id: str) -> int:
        return self.bank.economy.account(GUILD, user_id).wallet

    async def add(self, **options: object) -> Reply:
        self.world.clock.advance(4)
        return await self.panels.slash(OWNER, "boutique ajouter-article", **options)

    async def test_role_items_follow_the_sensitive_role_rule_at_creation(self) -> None:
        member_try = await self.panels.slash(MEMBER, "boutique ajouter-article", nom="VIP", prix=10)
        self.assertTrue(member_try.ephemeral)
        self.assertEqual(self.bank.shop.items(GUILD), [])
        sensitive = await self.add(nom="Videur", prix=10, type="role", role=SENSITIVE)
        self.assertIn(self.text("permissions.auto_role_sensitive", role="Videur", permissions="KICK_MEMBERS"), sensitive.text)
        above = await self.add(nom="Haut", prix=10, type="role", role=ABOVE)
        self.assertIn(self.text("autoroles.above_bot", role="Haut"), above.text)
        missing = await self.add(nom="Temporaire", prix=10, type="role-temporaire", role=VIP)
        self.assertIn(self.text("shop.duration_needed"), missing.text)
        set_bot(self.world, Permissions.MODERATE_MEMBERS)
        cannot = await self.add(nom="VIP", prix=10, type="role", role=VIP)
        self.assertIn(self.text("shop.bot_cannot_grant"), cannot.text)
        self.assertEqual(self.bank.shop.items(GUILD), [])
        set_bot(self.world, Permissions.MANAGE_GUILD)
        added = await self.add(nom="VIP", prix=10, type="role", role=VIP, categorie="Rôles")
        self.assertIn(self.text("shop.added_title"), added.text)
        self.assertEqual([item.name for item in self.bank.shop.items(GUILD)], ["VIP"])

    async def test_add_buy_list_and_use_through_slash_commands(self) -> None:
        await self.add(nom="Bourse", prix=50, type="conso-argent", valeur="100-200", stock=5, categorie="Bonus")
        await self.add(nom="Potion", prix=40, type="conso-xp", valeur="60")
        choices = await self.panels.autocomplete(MEMBER, "boutique acheter", "article", "bou")
        self.assertEqual([choice["value"] for choice in choices], ["#1"])
        bought = await self.panels.slash(MEMBER, "boutique acheter", article="#1")
        self.assertIn(self.text("shop.bought", item="Bourse", price="50 \U0001FA99"), bought.text)
        item = self.bank.shop.item(GUILD, 1)
        assert item is not None
        self.assertEqual((item.stock, item.sold), (4, 1))
        inventory = await self.panels.slash(MEMBER, "boutique inventaire")
        self.assertIn("Bourse", inventory.text)
        self.assertEqual(inventory.option_values("shopi:use"), ["1"])
        owned = await self.panels.autocomplete(MEMBER, "boutique utiliser", "article", "")
        self.assertEqual([choice["value"] for choice in owned], ["#1"])
        used = await self.panels.slash(MEMBER, "boutique utiliser", article="Bourse")
        self.assertIn(self.text("shop.used_title"), used.text)
        self.assertTrue(450 + 100 <= self.wallet(MEMBER) <= 450 + 200)
        self.assertEqual(self.bank.shop.held(GUILD, MEMBER, 1), 0)
        self.world.clock.advance(4)
        await self.panels.slash(MEMBER, "boutique acheter", article="potion")
        self.world.clock.advance(4)
        refused = await self.panels.slash(MEMBER, "boutique utiliser", article="#2")
        self.assertIn(self.text("shop.xp_disabled"), refused.text)
        self.assertEqual(self.bank.shop.held(GUILD, MEMBER, 2), 1)
        xp = XpStore(self.world.store)
        xp.update(GUILD, enabled=True)
        self.world.clock.advance(4)
        granted = await self.panels.slash(MEMBER, "boutique utiliser", article="#2")
        self.assertIn(self.text("shop.used_xp", item="Potion", xp=60, level=0), granted.text)
        profile = xp.profile(GUILD, MEMBER)
        self.assertEqual(profile.total_xp, 60)
        self.assertEqual(self.bank.shop.held(GUILD, MEMBER, 2), 0)

    async def test_the_shop_panel_filters_categories_and_buys_in_place(self) -> None:
        await self.add(nom="Badge", prix=20, categorie="Objets")
        await self.add(nom="Clé", prix=30, type="conso-prison", categorie="Prison")
        view = await self.panels.slash(MEMBER, "boutique voir")
        self.assertEqual([option["label"] for option in view.control("shopv:cat")["options"]], [self.text("shop.all_categories"), "objets", "prison"])
        self.assertEqual(view.option_values("shopv:buy"), ["1", "2"])
        filtered = await self.panels.click(MEMBER, view.control("shopv:cat")["custom_id"], ["2"])
        self.assertEqual(filtered.option_values("shopv:buy"), ["2"])
        bought = await self.panels.click(MEMBER, filtered.control("shopv:buy")["custom_id"], ["2"])
        self.assertEqual(bought.kind, "update_message")
        self.assertIn(self.text("shop.bought", item="Clé", price="30 \U0001FA99"), bought.text)
        self.assertEqual(self.wallet(MEMBER), 470)
        categories = await self.panels.autocomplete(MEMBER, "boutique voir", "categorie", "ob")
        self.assertEqual([choice["value"] for choice in categories], ["objets"])

    async def test_items_are_managed_from_the_admin_panel(self) -> None:
        await self.add(nom="Badge", prix=20, stock=2)
        admin = await self.panels.slash(OWNER, "eco admin")
        page = await self.panels.click(OWNER, admin.control("ecoa:nav")["custom_id"], ["boutique"])
        self.assertIn("Badge", page.text)
        self.assertEqual(page.option_values("ecoa:item"), ["1"])
        item = await self.panels.click(OWNER, page.control("ecoa:item")["custom_id"], ["1"])
        disabled = await self.panels.click(OWNER, item.control("ecoa:itemtoggle")["custom_id"])
        self.assertIn(self.text("shop.item_disabled"), disabled.text)
        self.assertEqual(self.bank.shop.items(GUILD), [])
        hidden = await self.panels.slash(MEMBER, "boutique acheter", article="#1")
        self.assertIn(self.text("shop.item_unknown", item="Badge"), hidden.text)
        enabled = await self.panels.click(OWNER, disabled.control("ecoa:itemtoggle")["custom_id"])
        self.assertIn(self.text("shop.item_enabled"), enabled.text)
        form = await self.panels.click(OWNER, enabled.control("ecoa:itemform")["custom_id"])
        self.assertEqual(form.kind, "modal")
        save = str(form.body["custom_id"])
        refused = await self.panels.submit(OWNER, save, {"prix": "35", "stock": "2000000"})
        self.assertTrue(refused.ephemeral)
        kept = self.bank.shop.item(GUILD, 1)
        assert kept is not None
        self.assertEqual((kept.price, kept.stock), (20, 2))
        saved = await self.panels.submit(OWNER, save, {"prix": "35", "stock": ""})
        self.assertIn(self.text("shop.item_saved"), saved.text)
        changed = self.bank.shop.item(GUILD, 1)
        assert changed is not None
        self.assertEqual((changed.price, changed.stock), (35, None))
        confirm = await self.panels.click(OWNER, saved.control("ecoa:itemdel")["custom_id"])
        self.assertIn(self.text("shop.delete_title", item="Badge"), confirm.text)
        self.assertIsNotNone(self.bank.shop.item(GUILD, 1))
        dropped = await self.panels.click(OWNER, confirm.control("ecoa:itemdrop")["custom_id"])
        self.assertIn(self.text("shop.item_deleted", item="Badge"), dropped.text)
        self.assertIsNone(self.bank.shop.item(GUILD, 1))
        stranger = await self.panels.click(MEMBER, page.control("ecoa:item")["custom_id"], ["1"])
        self.assertTrue(stranger.ephemeral)

    async def test_a_role_that_cannot_be_given_is_refunded(self) -> None:
        await self.add(nom="VIP", prix=100, type="role-temporaire", role=VIP, duree="1h", stock=2)
        self.world.guilds.failing.add("add_role")
        refused = await self.panels.slash(MEMBER, "boutique acheter", article="VIP")
        self.assertTrue(refused.ephemeral)
        self.assertIn(self.text("shop.role_refunded", reason="", price="100 \U0001FA99").split("(")[0], refused.text)
        self.assertEqual(self.wallet(MEMBER), 500)
        item = self.bank.shop.item(GUILD, 1)
        assert item is not None
        self.assertEqual((item.stock, item.sold), (2, 0))
        self.assertIsNone(self.bank.shop.temp_role(GUILD, MEMBER, VIP))
        kinds = [entry.kind for entry in self.bank.economy.history(GUILD, MEMBER, 0, 10)[0]]
        self.assertEqual(kinds[:2], ["shop_refund", "shop_buy"])

    async def test_a_role_that_became_sensitive_is_refused_before_paying(self) -> None:
        await self.add(nom="VIP", prix=100, type="role", role=VIP)
        self.world.guilds.role_list = [role(VIP, "VIP", 2, Permissions.BAN_MEMBERS) if entry["id"] == VIP else entry for entry in self.world.guilds.role_list]
        refused = await self.panels.slash(MEMBER, "boutique acheter", article="VIP")
        self.assertIn(self.text("permissions.auto_role_sensitive", role="VIP", permissions="BAN_MEMBERS"), refused.text)
        self.assertEqual(self.wallet(MEMBER), 0)
        self.assertNotIn(VIP, self.world.guilds.members[MEMBER].role_ids)

    async def test_a_permanent_role_is_given_once(self) -> None:
        await self.add(nom="VIP", prix=100, type="role", role=VIP)
        bought = await self.panels.slash(MEMBER, "boutique acheter", article="VIP")
        self.assertIn(self.text("shop.role_given", role=f"<@&{VIP}>"), bought.text)
        self.assertIn(VIP, self.world.guilds.members[MEMBER].role_ids)
        self.world.clock.advance(4)
        again = await self.panels.slash(MEMBER, "boutique acheter", article="VIP")
        self.assertIn(self.text("shop.role_owned", role=f"<@&{VIP}>"), again.text)
        self.assertEqual(self.wallet(MEMBER), 400)

    async def test_temporary_roles_expire_after_a_restart(self) -> None:
        await self.add(nom="VIP", prix=100, type="role-temporaire", role=VIP, duree="1h")
        start = int(self.world.clock())
        await self.panels.slash(MEMBER, "boutique acheter", article="VIP")
        self.world.clock.advance(600)
        extended = await self.panels.slash(MEMBER, "boutique acheter", article="VIP")
        self.assertIn(self.text("shop.temp_role_extended", role=f"<@&{VIP}>", time=f"<t:{start + 2 * HOUR}:f>"), extended.text)
        self.assertIn(VIP, self.world.guilds.members[MEMBER].role_ids)
        roles = self.world.guilds.role_list
        member = self.world.guilds.members[MEMBER]
        self.world.db.close()
        restarted = World(self.folder, self.world.clock)
        restarted.guilds.role_list = roles
        restarted.guilds.members[MEMBER] = member
        again = Panels(restarted)
        try:
            await again.events.tick()
            self.assertIn(VIP, restarted.guilds.members[MEMBER].role_ids)
            restarted.clock.now = start + 2 * HOUR + 1
            await again.events.tick()
            self.assertNotIn(VIP, restarted.guilds.members[MEMBER].role_ids)
            self.assertIn(("remove_role", MEMBER, VIP), restarted.guilds.calls)
            self.assertIsNone(again.host.economy().shop.temp_role(GUILD, MEMBER, VIP))
        finally:
            again.close()

    async def test_expiry_retries_with_backoff_then_gives_up(self) -> None:
        await self.add(nom="VIP", prix=100, type="role-temporaire", role=VIP, duree="1m")
        await self.panels.slash(MEMBER, "boutique acheter", article="VIP")
        self.world.guilds.scripted["remove_role"] = [ServerError(500, 0, "busy", method="DELETE", path="/fake")]
        self.world.clock.advance(120)
        await self.panels.events.tick()
        entry = self.bank.shop.temp_role(GUILD, MEMBER, VIP)
        assert entry is not None
        self.assertEqual(entry.attempts, 1)
        self.assertIn(VIP, self.world.guilds.members[MEMBER].role_ids)
        self.world.clock.advance(30)
        await self.panels.events.tick()
        self.assertIsNotNone(self.bank.shop.temp_role(GUILD, MEMBER, VIP))
        self.world.clock.advance(60)
        await self.panels.events.tick()
        self.assertIsNone(self.bank.shop.temp_role(GUILD, MEMBER, VIP))
        self.assertNotIn(VIP, self.world.guilds.members[MEMBER].role_ids)
        self.world.clock.advance(4)
        await self.panels.slash(MEMBER, "boutique acheter", article="VIP")
        self.world.db.execute("UPDATE temp_roles SET attempts = 23 WHERE guild_id = ?", (GUILD,))
        self.world.guilds.scripted["remove_role"] = [ServerError(500, 0, "busy", method="DELETE", path="/fake")]
        self.world.clock.advance(120)
        await self.panels.events.tick()
        self.assertIsNone(self.bank.shop.temp_role(GUILD, MEMBER, VIP))
        self.world.guilds.members.pop(MEMBER)
        self.world.clock.advance(4)
        self.world.guilds.members[MEMBER] = MemberInfo(MEMBER, "Camille", (), None, False)


if __name__ == "__main__":
    unittest.main()
