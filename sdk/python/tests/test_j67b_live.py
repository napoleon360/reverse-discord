from __future__ import annotations

import asyncio
import unittest
from typing import Any, ClassVar, cast

from documented import NODE, documented_examples, run_example
from test_live import LIVE, REASON, Account, Server, quiet_logger, stopped, until

from rcord_bot import GatewayFatalError, GatewayHooks, GatewayLink, Interaction, LinkSettings, Permissions, ShardedBotClient, SlashCommandBuilder, shard_index
from rcord_bot.websocket import WebSocket

Json = dict[str, Any]
PARTS = 2
RIGHTS = Permissions.VIEW_CHANNEL | Permissions.SEND_MESSAGES


class Quick(ShardedBotClient):
    def _create_link(self, link: LinkSettings, hooks: GatewayHooks) -> GatewayLink:
        return super()._create_link(LinkSettings(link.url, link.token, link.intents, link.connect, link.logger, 0.05, 0.2), hooks)


@unittest.skipUnless(LIVE and NODE is not None, REASON)
class LiveShardsTest(unittest.IsolatedAsyncioTestCase):
    server: ClassVar[Server]

    @classmethod
    def setUpClass(cls) -> None:
        cls.server = Server("j67b", False)
        try:
            cls.server.start()
        except BaseException:
            cls.server.stop()
            raise

    @classmethod
    def tearDownClass(cls) -> None:
        cls.server.stop()

    async def homes(self, owner: Account) -> tuple[Json, list[Json]]:
        first = await self.server.guild(owner, "Part 1")
        app = await self.server.application(owner, str(first["id"]), "Grand robot", RIGHTS)
        guilds = {shard_index(str(first["id"]), PARTS): first}
        for index in range(2, 40):
            if len(guilds) == PARTS:
                break
            found = await self.server.guild(owner, f"Part {index}")
            if shard_index(str(found["id"]), PARTS) not in guilds:
                await self.server.ok("POST", f"/applications/{app['id']}/install", owner.auth, {"guild_id": found["id"], "permissions": RIGHTS})
                guilds[shard_index(str(found["id"]), PARTS)] = found
        return app, [guilds[0], guilds[1]]

    async def test_one_robot_on_several_connections(self) -> None:
        server = self.server
        owner = await server.register("py5parts")
        app, (even, odd) = await self.homes(owner)
        context: dict[str, object] = {"token": str(app["token"]), "base_url": server.base, "guild_id": str(odd["id"])}

        said = await run_example(documented_examples()["shards"], context)
        self.assertIn("part 0 prête : 2 serveur(s)", said)
        self.assertIn(f"serveur {odd['id']} : part 0 sur 1", said)
        self.assertEqual(await run_example(documented_examples()["shards-split"], context), [f"serveur {odd['id']} : programme B"])

        opened: list[WebSocket] = []

        async def connect(url: str) -> WebSocket:
            socket = await WebSocket.connect(url)
            opened.append(socket)
            return socket

        bot = Quick(str(app["token"]), server.base, shard_count=PARTS, connect=connect, logger=quiet_logger("j67b"))
        heard: list[str] = []
        resumed: list[int] = []
        fatal: list[str] = []
        bot.on_message(lambda message: heard.append(message["id"]))
        bot.add_listener("SHARD_RESUMED", lambda event: resumed.append(event["shard"][0]))
        bot.on_fatal(lambda error: fatal.append(str(error)))

        @bot.slash(SlashCommandBuilder("part", "Donne la part de ce serveur"))
        async def part(interaction: Interaction) -> None:
            await interaction.reply(f"Part {bot.shard_of(interaction.guild_id)}")

        self.assertIsNotNone(part)
        task = asyncio.create_task(bot.start())
        try:
            await bot.wait_until_ready(60)
            self.assertEqual([(shard.id, shard.status, shard.guilds) for shard in bot.shards], [(0, "ready", 1), (1, "ready", 1)])
            advice = await bot.api.gateway_bot()
            self.assertEqual((advice["shards"], advice["session_start_limit"]["total"]), (1, 1_000))
            self.assertLess(advice["session_start_limit"]["remaining"], 1_000)

            async def say(guild: Json, content: str) -> str:
                return str((await server.ok("POST", f"/channels/{guild['text']}/messages", owner.auth, {"content": content}))["id"])

            sent = [await say(even, "un"), await say(odd, "deux")]
            await until("both messages", lambda: asyncio.sleep(0, len(heard) >= 2))
            opened[1].abort()
            sent += [await say(odd, "pendant la coupure"), await say(even, "ailleurs")]
            await until("the shard that was cut", lambda: asyncio.sleep(0, bool(resumed) and len(heard) >= 4))
            sent.append(await say(odd, "après"))
            await until("the last message", lambda: asyncio.sleep(0, sent[-1] in heard))
            self.assertEqual((sorted(heard), resumed), (sorted(sent), [1]))

            await bot.sync_commands()
            for shard, guild in enumerate((even, odd)):
                known = await server.commands(owner, str(guild["id"]), str(app["id"]))
                await server.interact(owner, {"type": "command", "channel_id": guild["text"], "command_id": known["part"]})
                room, answer = guild["text"], f"Part {shard}"

                def answered(data: Json, room: object = room, answer: str = answer) -> bool:
                    return data.get("channel_id") == room and data.get("content") == answer

                await owner.watcher.seek("MESSAGE_CREATE", answered)

            await server.ok("POST", f"/applications/{app['id']}/bot/reset-token", owner.auth)
            with self.assertRaises(GatewayFatalError):
                await asyncio.wait_for(asyncio.shield(task), 30)
            self.assertEqual(len(fatal), 1)
            self.assertEqual({shard.status for shard in bot.shards}, {"stopped"})
        finally:
            if not task.done():
                await stopped(cast("Any", bot), task)
            await owner.watcher.close()


if __name__ == "__main__":
    unittest.main()
