import assert from "node:assert/strict";
import { spawn, spawnSync } from "node:child_process";
import { readFileSync } from "node:fs";
import { fileURLToPath } from "node:url";
import test from "node:test";
import {
  ALL_PERMISSIONS,
  ActionRowBuilder,
  BotCache,
  BuilderError,
  ButtonBuilder,
  EmbedBuilder,
  Intents,
  Interaction,
  InteractionRouter,
  LruMap,
  OPUS_SILENCE,
  OggOpusDemuxer,
  RcordApi,
  RcordApiError,
  RcordBot,
  RcordNetworkError,
  RestClient,
  SelectMenuBuilder,
  SlashCommandBuilder,
  SlidingWindow,
  VoiceConnection,
  VoiceError,
  commandProblem,
  embeds,
  encodeOggOpus,
  ffmpegOpus,
  isBotOpusPacket,
  oggOpusPackets,
  readOggOpus,
  rows,
  silence,
  sineWave,
  validateCommands,
} from "../src/index.ts";
import type { Logger, VoiceServerUpdate } from "../src/index.ts";

const silent: Logger = { info: () => undefined, warn: () => undefined, error: () => undefined };

function json(body: unknown, status = 200, headers: Record<string, string> = {}): Response {
  return new Response(JSON.stringify(body), { status, headers: { "content-type": "application/json", ...headers } });
}

test("slash command builders follow the server rules for options, choices and subcommands", () => {
  const mod = new SlashCommandBuilder()
    .setName("mod")
    .setDescription("Modération")
    .addSubcommand((sub) =>
      sub
        .setName("exclure")
        .setDescription("Exclut")
        .addUserOption((option) => option.setName("membre").setDescription("Membre").setRequired())
        .addIntegerOption((option) => option.setName("minutes").setDescription("Durée").setMinValue(1).setMaxValue(60)),
    )
    .addSubcommandGroup((group) =>
      group
        .setName("role")
        .setDescription("Rôles")
        .addSubcommand((sub) => sub.setName("donner").setDescription("Donne").addRoleOption((option) => option.setName("role").setDescription("Rôle").setRequired())),
    )
    .toJSON();
  assert.equal(mod.options?.[0]?.type, "subcommand");
  assert.deepEqual(mod.options?.[0]?.options?.[0], { name: "membre", description: "Membre", type: "user", required: true });
  assert.equal(mod.options?.[1]?.options?.[0]?.options?.[0]?.type, "role");
  const play = new SlashCommandBuilder()
    .setName("play")
    .setDescription("Joue")
    .addStringOption((option) => option.setName("titre").setDescription("Titre").setRequired().setAutocomplete())
    .addStringOption((option) => option.setName("mode").setDescription("Mode").addChoices({ name: "Boucle", value: "loop" }, { name: "Une fois", value: "once" }))
    .toJSON();
  assert.equal(play.options?.[0]?.autocomplete, true);
  assert.equal(play.options?.[1]?.choices?.length, 2);
  assert.throws(() => new SlashCommandBuilder().setName("Ping"), BuilderError);
  assert.throws(() => new SlashCommandBuilder().setName("x").setDescription(" "), BuilderError);
  assert.throws(
    () =>
      new SlashCommandBuilder()
        .setName("x")
        .setDescription("X")
        .addStringOption((option) => option.setName("a").setDescription("A"))
        .addStringOption((option) => option.setName("b").setDescription("B").setRequired())
        .toJSON(),
    /before optional/,
  );
  assert.throws(
    () =>
      new SlashCommandBuilder()
        .setName("x")
        .setDescription("X")
        .addStringOption((option) => option.setName("a").setDescription("A").setAutocomplete().addChoices({ name: "A", value: "a" }))
        .toJSON(),
    /both choices and autocomplete/,
  );
  assert.throws(
    () =>
      new SlashCommandBuilder()
        .setName("x")
        .setDescription("X")
        .addIntegerOption((option) => option.setName("a").setDescription("A").addChoices({ name: "Demi", value: 0.5 }))
        .toJSON(),
    /match the option type/,
  );
  assert.throws(
    () => new SlashCommandBuilder().setName("x").setDescription("X").addBooleanOption((option) => option.setName("a").setDescription("A").setMinValue(1)).toJSON(),
    /only numbers/,
  );
  assert.throws(
    () =>
      new SlashCommandBuilder()
        .setName("x")
        .setDescription("X")
        .addStringOption((option) => option.setName("a").setDescription("A"))
        .addSubcommand((sub) => sub.setName("b").setDescription("B"))
        .toJSON(),
    /mixes subcommands/,
  );
  const crowded = new SlashCommandBuilder().setName("x").setDescription("X");
  for (let index = 0; index < 11; index += 1) {
    crowded.addStringOption((option) => option.setName(`o${index}`).setDescription("O"));
  }
  assert.throws(() => crowded.toJSON(), /more than 10 options/);
  assert.equal(
    commandProblem({ name: "ok", description: "Ok", options: [{ name: "g", description: "G", type: "subcommand_group", options: [] }] }),
    "group ok g holds subcommands only",
  );
  assert.throws(
    () =>
      validateCommands([
        { name: "a", description: "A" },
        { name: "a", description: "A" },
      ]),
    /declared twice/,
  );
});

test("select menus, buttons, rows and embeds refuse what the server would refuse", () => {
  assert.throws(() => new SelectMenuBuilder("m").addOptions({ label: "A", value: "a" }, { label: "B", value: "a" }), /appears twice/);
  assert.throws(() => new SelectMenuBuilder("m").addOption({ label: "A", value: "a" }).setRange(0, 2).toJSON(), /max_values/);
  assert.throws(() => new SelectMenuBuilder("m").setPlaceholder("p".repeat(151)), BuilderError);
  assert.throws(() => new ButtonBuilder("primary").setCustomId("a").setUrl("https://example.org").setLabel("A").toJSON(), /no url/);
  assert.throws(() => rows(new ActionRowBuilder(ButtonBuilder.primary("same", "A")), new ActionRowBuilder(ButtonBuilder.primary("same", "B"))), /appears twice/);
  assert.throws(() => new EmbedBuilder().toJSON(), /needs a title/);
  assert.throws(() => new EmbedBuilder().setImage("http://example.org/a.png"), BuilderError);
  assert.equal(new EmbedBuilder().setImage("/api/v1/app-media/a.png").toJSON().image?.url, "/api/v1/app-media/a.png");
  assert.throws(() => embeds(...Array.from({ length: 11 }, () => new EmbedBuilder().setTitle("T"))), /10 embeds/);
  const spliced = new EmbedBuilder()
    .addFields({ name: "A", value: "1" }, { name: "B", value: "2" }, { name: "C", value: "3" })
    .spliceFields(1, 1, { name: "X", value: "9", inline: true })
    .toJSON();
  assert.deepEqual(
    spliced.fields?.map((field) => field.name),
    ["A", "X", "C"],
  );
  assert.deepEqual(new SelectMenuBuilder("m").addOption({ label: "A", value: "a" }).setDisabled().toJSON(), {
    type: "select",
    custom_id: "m",
    options: [{ label: "A", value: "a" }],
    disabled: true,
  });
});

test("the REST gate paces requests, pauses every request after a 429 and retries reads on network errors", async (t) => {
  const window = new SlidingWindow(2, 1_000);
  window.record(0);
  window.record(10);
  assert.equal(window.delayFor(20), 980);
  assert.equal(window.delayFor(500), 500);
  assert.equal(window.delayFor(1_001), 0);
  const stamps: number[] = [];
  const admissions = t.mock.method(SlidingWindow.prototype, "record");
  const paced = new RestClient({
    baseUrl: "http://127.0.0.1:1",
    token: "t",
    rateLimit: { requests: 3, windowMs: 200 },
    fetch: async () => {
      stamps.push(performance.now());
      return json([]);
    },
  });
  await Promise.all(Array.from({ length: 6 }, () => paced.get("/guilds")));
  const admitted = admissions.mock.calls.map((call) => call.arguments[0]);
  admissions.mock.restore();
  assert.equal(stamps.length, 6);
  assert.equal(admitted.length, 6);
  stamps.forEach((stamp, index) => assert.ok(stamp >= (admitted[index] as number), `request ${index + 1} reached fetch before the gate admitted it`));
  const waited = (admitted[3] as number) - (admitted[0] as number);
  assert.ok(waited >= 195, `the fourth request waited ${waited} ms`);
  const reservedStamps: Array<[string, number]> = [];
  const reserving = new RestClient({
    baseUrl: "http://127.0.0.1:1",
    token: "t",
    rateLimit: { requests: 5, windowMs: 300 },
    fetch: async (url) => {
      reservedStamps.push([url.replace("http://127.0.0.1:1/api/v1", ""), performance.now()]);
      return json({});
    },
  });
  const opened = performance.now();
  await Promise.all([...Array.from({ length: 5 }, () => reserving.get("/normal")), reserving.post("/callback", {}, { priority: true })]);
  const sequence = reservedStamps.map(([path]) => path);
  assert.ok(sequence.indexOf("/callback") < 5 && sequence.at(-1) === "/normal", `a callback takes the reserved slot before the fifth ordinary request: ${sequence.join(" ")}`);
  assert.ok((reservedStamps.at(-1)?.[1] ?? 0) - opened >= 290, "the fifth ordinary request waits for the window");
  const events: unknown[] = [];
  const order: string[] = [];
  let first = true;
  const limited = new RestClient({
    baseUrl: "http://127.0.0.1:1",
    token: "t",
    rateLimit: false,
    onRateLimit: (event) => events.push(event),
    fetch: async (url) => {
      order.push(url.replace("http://127.0.0.1:1/api/v1", ""));
      if (first) {
        first = false;
        return json({ code: 40029, message: "rate limited" }, 429, { "retry-after": "1" });
      }
      return json({});
    },
  });
  const started = performance.now();
  const firstCall = limited.get("/a");
  await new Promise((resolve) => setTimeout(resolve, 20));
  await Promise.all([firstCall, limited.get("/b")]);
  assert.ok(performance.now() - started >= 950);
  assert.deepEqual(events, [{ method: "GET", path: "/a", waitMs: 1_000, global: true, code: 40029 }]);
  assert.equal(order.filter((entry) => entry === "/b").length, 1);
  let failures = 0;
  const flaky = new RestClient({
    baseUrl: "http://127.0.0.1:1",
    token: "t",
    rateLimit: false,
    fetch: async () => {
      failures += 1;
      if (failures < 2) {
        throw new TypeError("fetch failed");
      }
      return json({});
    },
  });
  await flaky.get("/x");
  assert.equal(failures, 2);
  const broken = new RestClient({ baseUrl: "http://127.0.0.1:1", token: "t", rateLimit: false, fetch: async () => Promise.reject(new TypeError("down")) });
  await assert.rejects(broken.post("/x", {}), (error: unknown) => error instanceof RcordNetworkError && !error.timedOut);
  const slow = new RestClient({ baseUrl: "http://127.0.0.1:1", token: "t", rateLimit: false, maxRetryWaitMs: 1_000, fetch: async () => json({ code: 40031, message: "slowmode", retry_after: 30 }, 429) });
  await assert.rejects(slow.post("/channels/1/messages", {}), (error: unknown) => error instanceof Error && "retryAfterMs" in error && error.retryAfterMs === 30_000);
  assert.equal(slow.blockedForMs, 0);
  let deletions = 0;
  const told: boolean[] = [];
  const eraser = new RestClient({
    baseUrl: "http://127.0.0.1:1",
    token: "t",
    rateLimit: false,
    onRateLimit: (event) => told.push(event.global),
    fetch: async () => {
      deletions += 1;
      return deletions === 1 ? json({ code: 40192, message: "too many", retry_after: 1 }, 429) : new Response(null, { status: 204 });
    },
  });
  await eraser.delete("/channels/1");
  assert.deepEqual([deletions, told, eraser.blockedForMs], [2, [false], 0]);
});

test("the cache follows gateway events, stays bounded and falls back to REST", async () => {
  const lru = new LruMap<string, number>(2);
  lru.set("a", 1).set("b", 2);
  lru.get("a");
  lru.set("c", 3);
  assert.deepEqual(lru.keys(), ["a", "c"]);
  const fetched: string[] = [];
  const bodies: Record<string, unknown> = {
    "/guilds/1/roles": [
      { id: "1", guild_id: "1", name: "@everyone", permissions: 3, position: 0 },
      { id: "7", guild_id: "1", name: "Modo", permissions: 512, position: 2 },
    ],
    "/guilds/1/members/5": { user: { id: "5", username: "eve" }, role_ids: ["7"] },
    "/channels/99": { id: "99", guild_id: "1", name: "loin", kind: "text", parent_id: null, position: 9 },
  };
  const api = new RcordApi(
    new RestClient({
      baseUrl: "http://127.0.0.1:1",
      token: "t",
      rateLimit: false,
      fetch: async (url) => {
        const path = url.replace("http://127.0.0.1:1/api/v1", "");
        fetched.push(path);
        return json(bodies[path] ?? {});
      },
    }),
  );
  const cache = new BotCache(api, { maxChannels: 3 });
  cache.reset({
    session_id: "s",
    user: { id: "100", username: "bot" },
    guilds: [{ id: "1", name: "G", owner_id: "2" }],
    channels: [
      { id: "10", guild_id: "1", name: "cat", kind: "category", parent_id: null, position: 0 },
      { id: "11", guild_id: "1", name: "general", kind: "text", parent_id: "10", position: 1 },
    ],
    application: { id: "100", intents: Intents.GUILDS | Intents.GUILD_MEMBERS },
  });
  assert.equal(cache.tracksMembers, true);
  assert.equal((await cache.guild("1")).name, "G");
  assert.equal((await cache.guildChannels("1")).length, 2);
  cache.apply("CHANNEL_DELETE", { id: "10", guild_id: "1" });
  assert.equal(cache.getChannel("11")?.parent_id, null);
  for (const id of ["12", "13", "14"]) {
    cache.apply("CHANNEL_CREATE", { id, guild_id: "1", name: id, kind: "text", parent_id: null, position: Number(id) });
  }
  assert.equal(cache.channels.size, 3);
  assert.equal(cache.getChannel("11"), undefined);
  assert.equal((await cache.channel("99")).name, "loin");
  assert.equal((await cache.guildRoles("1")).length, 2);
  await cache.guildRoles("1");
  assert.equal(fetched.filter((path) => path === "/guilds/1/roles").length, 1);
  assert.deepEqual((await cache.member("1", "5")).role_ids, ["7"]);
  cache.apply("GUILD_MEMBER_UPDATE", { guild_id: "1", user_id: "5", role_ids: [], communication_disabled_until: 50 });
  assert.deepEqual(cache.getMember("1", "5"), { user: { id: "5", username: "eve" }, role_ids: [], timed_out_until: 50 });
  cache.apply("GUILD_ROLE_UPDATE", { id: "7", guild_id: "1", name: "Modérateur", permissions: 512, position: 2 });
  assert.equal(cache.getRole("7")?.name, "Modérateur");
  assert.equal(await cache.memberPermissions("1", "2"), ALL_PERMISSIONS);
  assert.equal(await cache.memberPermissions("1", "5"), 3);
  cache.apply("GUILD_MEMBER_REMOVE", { guild_id: "1", user_id: "5" });
  assert.equal(cache.getMember("1", "5"), undefined);
  cache.apply("GUILD_DELETE", { id: "1" });
  assert.equal(cache.getGuild("1"), undefined);
  assert.equal(cache.channels.size, 0);
  assert.ok(cache.stats.hits >= 3 && cache.stats.misses >= 3);
  const off = new BotCache(api, { enabled: false });
  off.apply("CHANNEL_CREATE", { id: "20", guild_id: "1", name: "x", kind: "text", parent_id: null, position: 0 });
  assert.equal(off.getChannel("20"), undefined);
});

test("the router dispatches commands, subcommands, prefixes, modals and cooldowns", async () => {
  const answers: unknown[] = [];
  const rest = new RestClient({
    baseUrl: "http://127.0.0.1:1",
    token: "t",
    rateLimit: false,
    fetch: async (_url, init) => {
      answers.push(JSON.parse(String(init?.body ?? "{}")));
      return json({});
    },
  });
  const calls: string[] = [];
  const router = new InteractionRouter<string>();
  router.addCog({
    name: "demo",
    commands: [
      {
        data: new SlashCommandBuilder()
          .setName("ticket")
          .setDescription("T")
          .addSubcommand((sub) => sub.setName("ouvrir").setDescription("O")),
        subcommands: { ouvrir: (_interaction, bot) => calls.push(`ouvrir:${bot}`) },
        cooldownMs: 60_000,
      },
      {
        data: { name: "boom", description: "B" },
        run: () => {
          throw new Error("boom");
        },
      },
    ],
    buttons: [
      { prefix: "ticket:", run: () => calls.push("ticket:*") },
      { prefix: "ticket:close:", run: (interaction) => calls.push(`close:${interaction.customIdParts[2]}`) },
    ],
    modals: [{ prefix: "form", run: (interaction) => calls.push(`form:${interaction.field("a")}`) }],
  });
  const host = { logger: { error: () => undefined, warn: () => undefined } };
  const base = { token: "k", application_id: "1", guild_id: "2", channel_id: "3", user: { id: "5", username: "eve" } };
  const make = (id: string, data: unknown): Interaction => new Interaction({ ...base, id, data } as never, rest);
  const opened = { type: "command", command_id: "9", name: "ticket", options: [{ name: "ouvrir", type: "subcommand", value: null, options: [] }] };
  assert.equal(await router.dispatch(make("1", opened), "bot", host), true);
  assert.equal(await router.dispatch(make("2", opened), "bot", host), true);
  assert.equal(await router.dispatch(make("3", { type: "component", custom_id: "ticket:close:77", component_type: "button", values: [] }), "bot", host), true);
  assert.equal(await router.dispatch(make("4", { type: "component", custom_id: "ticket:open", component_type: "button", values: [] }), "bot", host), true);
  assert.equal(await router.dispatch(make("5", { type: "modal_submit", custom_id: "form:1", fields: [{ custom_id: "a", value: "x" }] }), "bot", host), true);
  assert.equal(await router.dispatch(make("6", { type: "component", custom_id: "other", component_type: "select", values: ["1"] }), "bot", host), false);
  assert.equal(await router.dispatch(make("7", { type: "command", command_id: "8", name: "boom", options: [] }), "bot", host), true);
  assert.deepEqual(calls, ["ouvrir:bot", "close:77", "ticket:*", "form:x"]);
  assert.match(JSON.stringify(answers[0]), /Patientez encore 60 s/);
  assert.match(JSON.stringify(answers[1]), /Une erreur est survenue/);
  assert.deepEqual([...router.specs().keys()], [null]);
  assert.throws(() => router.button("ticket:", () => undefined), /already registered/);
  router.removeCog("demo");
  assert.equal(router.size, 0);
});

test("Ogg Opus pages demux across chunk boundaries and round-trip through the muxer", async () => {
  const large = new Uint8Array(600).fill(7);
  large[0] = 0xfc;
  const packets = [OPUS_SILENCE, large, new Uint8Array([0xf8, 1, 2, 3])];
  const file = encodeOggOpus(packets, { packetsPerPage: 2 });
  const parsed = readOggOpus(file);
  assert.equal(parsed.head.channels, 2);
  assert.equal(parsed.head.sampleRate, 48_000);
  assert.deepEqual(
    parsed.packets.map((packet) => packet.length),
    [3, 600, 4],
  );
  const pieces: Uint8Array[] = [];
  for (let start = 0; start < file.length; start += 7) {
    pieces.push(file.slice(start, start + 7));
  }
  const streamed: number[] = [];
  for await (const packet of oggOpusPackets(pieces)) {
    streamed.push(packet.length);
  }
  assert.deepEqual(streamed, [3, 600, 4]);
  const corrupted = file.slice();
  corrupted[corrupted.length - 1] = (corrupted[corrupted.length - 1] as number) ^ 0xff;
  assert.throws(() => readOggOpus(corrupted), VoiceError);
  assert.throws(() => new OggOpusDemuxer().push(new TextEncoder().encode("ID3 not ogg at all, sorry")), /not an Ogg container/);
  const truncated = new OggOpusDemuxer();
  truncated.push(file.slice(0, file.length - 3));
  assert.throws(() => truncated.end(), /middle of a page/);
  const melody = readOggOpus(new Uint8Array(readFileSync(new URL("../examples/assets/melody.opus", import.meta.url))));
  assert.equal(melody.packets.length, 101);
  assert.ok(melody.packets.every(isBotOpusPacket));
  const pcm = [...sineWave({ seconds: 0.1, chunkMs: 20 })];
  assert.equal(pcm.length, 5);
  assert.equal(pcm[0]?.length, 960 * 2 * 2);
});

function voiceDriver(states: Array<[string | null, boolean]>, sessions: Array<{ drop: () => void; sent: number }>, gateway: { up: boolean }) {
  return {
    logger: silent,
    sendState: (_guild: string, channel: string | null, mute: boolean) => {
      states.push([channel, mute]);
      return gateway.up;
    },
    gatewayConnected: () => gateway.up,
    forget: () => undefined,
    open: async (update: VoiceServerUpdate) => {
      let closeListener: (byClient: boolean) => void = () => undefined;
      let open = true;
      const fake = {
        sent: 0,
        channelId: update.channel_id,
        mode: update.mode,
        listeners: 0,
        get open() {
          return open;
        },
        onListeners: () => fake,
        onClose: (listener: (byClient: boolean) => void) => {
          closeListener = listener;
          return fake;
        },
        send: () => {
          fake.sent += 1;
          return open;
        },
        close: () => {
          open = false;
          closeListener(true);
        },
        drop: () => {
          open = false;
          closeListener(false);
        },
      };
      sessions.push(fake);
      return fake as never;
    },
  };
}

function ticket(channel: string): VoiceServerUpdate {
  return {
    guild_id: "1",
    channel_id: channel,
    endpoint: "/api/v1/voice/bot",
    ticket: "t",
    expires_in_secs: 60,
    mode: "p2p",
    frame_ms: 20,
    packet_max_bytes: 1276,
    frames_per_second: 50,
  };
}

test("a voice connection reconnects after a drop, follows a move and stops on terminal refusals", async () => {
  const states: Array<[string | null, boolean]> = [];
  const sessions: Array<{ drop: () => void; sent: number }> = [];
  const gateway = { up: true };
  const connection = new VoiceConnection("1", "10", voiceDriver(states, sessions, gateway), { moveGraceMs: 20, timeoutMs: 500 });
  const events: string[] = [];
  connection
    .on("reconnecting", () => events.push("reconnecting"))
    .on("move", (move) => events.push(`move:${move.to}`))
    .on("disconnect", (info) => events.push(`disconnect:${info.reason}`));
  const ready = connection.waitUntilReady();
  connection.request();
  await connection.accept(ticket("10"));
  assert.equal((await ready).ready, true);
  assert.deepEqual(await connection.play(silence(3)), { frames: 3, sent: 3, dropped: 0, aborted: false, interruptions: 0 });
  await assert.rejects(connection.play([new Uint8Array([0x50, 1])]), VoiceError);
  sessions[0]?.drop();
  await new Promise((resolve) => setTimeout(resolve, 60));
  assert.deepEqual(states.at(-1), ["10", false]);
  await connection.accept(ticket("10"));
  assert.equal(connection.ready, true);
  sessions[1]?.drop();
  await connection.accept(ticket("20"));
  assert.equal(connection.channelId, "20");
  assert.equal(connection.ready, true);
  gateway.up = false;
  connection.gatewayLost();
  sessions[2]?.drop();
  await new Promise((resolve) => setTimeout(resolve, 60));
  assert.equal(connection.status, "reconnecting");
  gateway.up = true;
  connection.gatewayRestored();
  assert.deepEqual(states.at(-1), ["20", false]);
  connection.refuse({ guild_id: "1", channel_id: "20", code: 40087, message: "no SPEAK" });
  assert.equal(connection.status, "disconnected");
  assert.deepEqual(events, ["reconnecting", "reconnecting", "move:20", "reconnecting", "reconnecting", "disconnect:refused"]);
  const removed = new VoiceConnection("1", "10", voiceDriver(states, sessions, gateway), { moveGraceMs: 10 });
  removed.request();
  await removed.accept(ticket("10"));
  removed.observeRemoval();
  sessions.at(-1)?.drop();
  await new Promise((resolve) => setTimeout(resolve, 40));
  assert.equal(removed.status, "disconnected");
  const bounded = new VoiceConnection("1", "10", voiceDriver(states, sessions, gateway), { moveGraceMs: 5, maxReconnects: 1 });
  bounded.request();
  await bounded.accept(ticket("10"));
  sessions.at(-1)?.drop();
  await new Promise((resolve) => setTimeout(resolve, 30));
  await bounded.accept(ticket("10"));
  sessions.at(-1)?.drop();
  await new Promise((resolve) => setTimeout(resolve, 30));
  assert.equal(bounded.status, "disconnected");
});

test("a voice connection asks again while the server cannot read its rights and never gives up for that", async () => {
  const states: Array<[string | null, boolean]> = [];
  const sessions: Array<{ drop: () => void; sent: number }> = [];
  const unread = { guild_id: "1", channel_id: "10", code: 50005, message: "voice rights could not be read" };
  const options = { moveGraceMs: 5, unreadRetryMs: 5, maxReconnects: 1 };
  const connection = new VoiceConnection("1", "10", voiceDriver(states, sessions, { up: true }), options);
  connection.request();
  await connection.accept(ticket("10"));
  sessions[0]?.drop();
  await new Promise((resolve) => setTimeout(resolve, 40));
  for (let round = 0; round < 4; round += 1) {
    const asked = states.length;
    connection.refuse(unread);
    assert.equal(connection.status, "reconnecting");
    await new Promise((resolve) => setTimeout(resolve, 40));
    assert.equal(states.length, asked + 1);
  }
  await connection.accept(ticket("10"));
  assert.equal(connection.ready, true);
  connection.disconnect();
  const first = new VoiceConnection("1", "10", voiceDriver(states, sessions, { up: true }), options);
  first.request();
  first.refuse(unread);
  assert.equal(first.status, "disconnected");
});

test("ffmpeg opens only the protocols its source calls for", async () => {
  const web = "http,https,tcp,tls,crypto,httpproxy,data";
  const local = "file,pipe,crypto,data";
  for (const [source, protocols, expected] of [
    ["https://radio.example/flux", undefined, web],
    ["HTTP://radio.example/flux", undefined, web],
    ["musique.mp3", undefined, local],
    ["concat:http://127.0.0.1/a|b", undefined, local],
    ["rtsp://camera.example/", ["rtsp", "tcp"], "rtsp,tcp"],
  ] as const) {
    let given: readonly string[] = [];
    const packets = ffmpegOpus(
      (_command, args) => {
        given = args;
        return { stdout: null, stdin: null, kill: () => true };
      },
      source,
      protocols === undefined ? {} : { protocols },
    );
    await assert.rejects(packets.next());
    const at = given.indexOf("-protocol_whitelist");
    assert.equal(given[at + 1], expected, source);
    assert.ok(at >= 0 && at < given.indexOf("-i"));
  }
});

const FFMPEG = spawnSync("ffmpeg", ["-version"], { stdio: "ignore", windowsHide: true }).status === 0;

test("ffmpeg turns generated PCM and any audio file into 20 ms Opus packets", { skip: FFMPEG ? false : "ffmpeg is not installed" }, async () => {
  const fromPcm: Uint8Array[] = [];
  for await (const packet of ffmpegOpus(spawn, sineWave({ frequency: 523, seconds: 0.5 }))) {
    fromPcm.push(packet);
  }
  assert.ok(fromPcm.length >= 25, `${fromPcm.length} packets from PCM`);
  assert.ok(fromPcm.every(isBotOpusPacket));
  let fromFile = 0;
  for await (const packet of ffmpegOpus(spawn, fileURLToPath(new URL("../examples/assets/melody.opus", import.meta.url)))) {
    assert.ok(isBotOpusPacket(packet));
    fromFile += 1;
  }
  assert.ok(fromFile >= 100, `${fromFile} packets from the file`);
});

test("a bot token never travels in cleartext to a remote host nor follows a redirect", async () => {
  assert.throws(() => new RestClient({ baseUrl: "http://chat.example.org", token: "t" }), TypeError);
  assert.throws(() => new RestClient({ baseUrl: "http://192.168.1.20:8080", token: "t" }), /not loopback/);
  assert.throws(() => new RcordBot({ token: "t", baseUrl: "http://chat.example.org", logger: silent }), TypeError);
  assert.throws(
    () => new RcordBot({ token: "t", baseUrl: "https://chat.example.org", gatewayUrl: "ws://chat.example.org/gateway", logger: silent }),
    TypeError,
  );
  for (const local of ["http://127.0.0.1:8080", "http://127.8.9.10", "http://localhost:8080", "http://rcord.localhost", "http://[::1]:8080"]) {
    assert.doesNotThrow(() => new RestClient({ baseUrl: local, token: "t" }), local);
  }
  assert.doesNotThrow(() => new RestClient({ baseUrl: "http://192.168.1.20:8080", token: "t", allowInsecure: true }));
  const seen: RequestInit[] = [];
  const rest = new RestClient({
    baseUrl: "https://chat.example.org",
    token: "secret",
    rateLimit: false,
    fetch: async (_url, init) => {
      seen.push(init ?? {});
      return json({ ok: true });
    },
  });
  await rest.get("/x");
  assert.equal(seen[0]?.redirect, "error");
});

test("webhook tokens are masked in errors and dot segments never reach another route", async () => {
  const secret = "w3bh00k-s3cr3t-t0k3n";
  const broken = new RestClient({
    baseUrl: "https://chat.example.org",
    token: "t",
    rateLimit: false,
    maxRetries: 0,
    fetch: async (url) => Promise.reject(new TypeError(`could not reach ${url}`)),
  });
  const api = new RcordApi(broken);
  await assert.rejects(api.executeWebhook("42", secret, { content: "hi" }), (error: unknown) => {
    assert.ok(error instanceof RcordNetworkError);
    assert.ok(!error.message.includes(secret), error.message);
    assert.ok(!error.path.includes(secret), error.path);
    assert.match(error.path, /\/webhooks\/42\/\*\*\*/);
    return true;
  });
  const refused = new RestClient({
    baseUrl: "https://chat.example.org",
    token: "t",
    rateLimit: false,
    fetch: async () => json({ code: 10015, message: "unknown webhook" }, 404),
  });
  await assert.rejects(new RcordApi(refused).executeWebhook("42", secret, { content: "hi" }), (error: unknown) => {
    assert.ok(error instanceof RcordApiError);
    assert.ok(!String(error.path).includes(secret));
    return true;
  });
  const calls: string[] = [];
  const recorder = new RcordApi(
    new RestClient({
      baseUrl: "https://chat.example.org",
      token: "t",
      rateLimit: false,
      fetch: async (url) => {
        calls.push(String(url));
        return json({});
      },
    }),
  );
  await assert.rejects(recorder.removeRole("1", "..", "2"), TypeError);
  await assert.rejects(recorder.removeRole("1", "2", "."), TypeError);
  await assert.rejects(recorder.removeRole("1", "../roles", "2"), TypeError);
  await assert.rejects(recorder.revokeInvite("1", ".."), TypeError);
  assert.throws(() => recorder.rest.url("/guilds/1/members/%2e%2e/roles/2"), TypeError);
  assert.throws(() => recorder.rest.url("/guilds/1/members/./roles/2"), TypeError);
  assert.deepEqual(calls, []);
  await recorder.removeRole("1", "2", "3");
  assert.deepEqual(calls, ["https://chat.example.org/api/v1/guilds/1/members/2/roles/3"]);
});

