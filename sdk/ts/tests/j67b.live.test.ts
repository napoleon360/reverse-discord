import assert from "node:assert/strict";
import test from "node:test";
import * as sdk from "../src/index.ts";
import { Permissions } from "../src/index.ts";
import { runExample } from "./documented.ts";
import { Harness, until } from "./harness.ts";
import type { Account, App, Guild } from "./harness.ts";

const PARTS = 2;

async function install(harness: Harness, owner: Account, app: App, guild: Guild): Promise<void> {
  await harness.ok("POST", `/applications/${app.id}/install`, owner.auth, { guild_id: guild.id, permissions: Permissions.VIEW_CHANNEL | Permissions.SEND_MESSAGES });
}

async function homes(harness: Harness, owner: Account): Promise<{ app: App; guilds: Guild[] }> {
  const first = await harness.guild(owner, "Part 1");
  const app = await harness.application(owner, first.id, "Grand robot", Permissions.VIEW_CHANNEL | Permissions.SEND_MESSAGES);
  const guilds = new Map([[sdk.shardIndex(first.id, PARTS), first]]);
  for (let index = 2; guilds.size < PARTS; index += 1) {
    assert.ok(index < 40, "a server for each shard");
    const next = await harness.guild(owner, `Part ${index}`);
    if (!guilds.has(sdk.shardIndex(next.id, PARTS))) {
      await install(harness, owner, app, next);
      guilds.set(sdk.shardIndex(next.id, PARTS), next);
    }
  }
  return { app, guilds: [0, 1].map((shard) => guilds.get(shard) as Guild) };
}

test("J67b: one robot on several connections against rcord-server", { timeout: 300_000 }, async (context) => {
  const harness = new Harness("j67b-sdk", false);
  let bot: sdk.ShardedBotClient | null = null;
  try {
    await harness.start();
    const owner = await harness.register("sdk5parts");
    const { app, guilds } = await homes(harness, owner);
    const [even, odd] = guilds as [Guild, Guild];
    const settings = { token: app.token, baseUrl: harness.base };

    await context.test("the documented automatic client runs as written", async () => {
      const said = await runExample("shards", { ...settings, guildId: odd.id });
      assert.ok(said.includes("part 0 prête : 2 serveur(s)"), said.join("\n"));
      assert.ok(said.includes(`serveur ${odd.id} : part 0 sur 1`), said.join("\n"));
    });

    await context.test("the documented split between two programs runs as written", async () => {
      const said = await runExample("shards-split", { ...settings, guildId: odd.id });
      assert.deepEqual(said.filter((line) => line.startsWith("serveur")), [`serveur ${odd.id} : programme B`]);
    });

    await context.test("each message comes once, also after a cut, and a command is answered by the shard of its server", async () => {
      const opened: WebSocket[] = [];
      const current = new sdk.ShardedBotClient({
        ...settings,
        shardCount: PARTS,
        logger: sdk.silentLogger,
        backoff: { baseMs: 50, maxMs: 200 },
        createSocket: (url) => {
          const socket = new WebSocket(url);
          opened.push(socket);
          return socket;
        },
      });
      bot = current;
      const heard: string[] = [];
      const resumed: number[] = [];
      const fatal: string[] = [];
      current.on("MESSAGE_CREATE", (message) => void heard.push(message.id));
      current.on("SHARD_RESUMED", ({ shard }) => void resumed.push(shard[0]));
      current.onFatal((error) => void fatal.push(error.message));
      current.commands.command({
        data: new sdk.SlashCommandBuilder().setName("part").setDescription("Donne la part de ce serveur"),
        run: (interaction) => interaction.reply(`Part ${current.shardOf(interaction.guildId)}`),
      });
      await current.start();
      assert.deepEqual(current.shards.map((shard) => [shard.id, shard.status, shard.guilds]), [[0, "ready", 1], [1, "ready", 1]]);
      const advice = await current.api.gatewayBot();
      assert.deepEqual([advice.shards, advice.session_start_limit.total, advice.session_start_limit.max_concurrency], [1, 1_000, 2]);
      assert.ok(advice.session_start_limit.remaining < 1_000);

      const say = async (guild: Guild, content: string): Promise<string> =>
        ((await harness.ok("POST", `/channels/${guild.text}/messages`, owner.auth, { content })) as { id: string }).id;
      const sent = [await say(even, "un"), await say(odd, "deux")];
      await until("both messages", async () => (heard.length >= 2 ? true : null));
      opened[1]?.close(4000, "cut by the test");
      sent.push(await say(odd, "pendant la coupure"), await say(even, "ailleurs"));
      await until("the shard that was cut", async () => (resumed.length > 0 && heard.length >= 4 ? true : null));
      sent.push(await say(odd, "après"));
      await until("the last message", async () => (heard.includes(sent.at(-1) as string) ? true : null));
      assert.deepEqual([...heard].sort(), [...sent].sort());
      assert.deepEqual(resumed, [1]);

      await current.syncCommands();
      for (const [shard, guild] of [even, odd].entries()) {
        const listed = (await harness.ok("GET", `/guilds/${guild.id}/commands`, owner.auth)) as Array<{ id: string; name: string }>;
        await harness.interact(owner, { type: "command", channel_id: guild.text, command_id: listed.find((command) => command.name === "part")?.id });
        await owner.watcher.seek("MESSAGE_CREATE", (data) => data.channel_id === guild.text && data.content === `Part ${shard}`);
      }

      await harness.ok("POST", `/applications/${app.id}/bot/reset-token`, owner.auth);
      await until("the end of every shard", async () => (fatal.length > 0 ? true : null));
      assert.equal(fatal.length, 1);
      assert.ok(current.shards.every((shard) => shard.status === "stopped"));
    });
  } catch (error) {
    console.error(harness.output.join(""));
    throw error;
  } finally {
    (bot as sdk.ShardedBotClient | null)?.stop();
    await harness.stop();
  }
});
