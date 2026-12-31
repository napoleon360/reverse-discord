import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { join } from "node:path";
import test from "node:test";
import {
  AutoShardedClient,
  CloseCode,
  GatewayFatalError,
  IdentifyGate,
  Intents,
  Opcode,
  RcordBot,
  ShardedBotClient,
  UnauthorizedError,
  closeDecision,
  shardIndex,
  silentLogger,
} from "../src/index.ts";
import type { GatewayBot, ShardId } from "../src/index.ts";
import { repoRoot } from "./harness.ts";

type Sent = { op: number; d?: Record<string, unknown> };

const TOKEN = "jeton";
const BOT = { id: "900", username: "robot" };
const EVEN = String(8n << 22n);
const ODD = String(9n << 22n);

class FakeSocket extends EventTarget {
  static created: FakeSocket[] = [];
  readonly openedAt = performance.now();
  readyState = 1;
  sent: Sent[] = [];
  closedWith: number | null = null;

  constructor() {
    super();
    FakeSocket.created.push(this);
  }

  send(raw: string): void {
    this.sent.push(JSON.parse(raw) as Sent);
  }

  close(code = 1000): void {
    this.closedWith = code;
    this.drop(code, "");
  }

  frame(value: unknown): void {
    this.dispatchEvent(new MessageEvent("message", { data: JSON.stringify(value) }));
  }

  event(name: string, data: unknown, seq: number): void {
    this.frame({ op: Opcode.DISPATCH, t: name, s: seq, d: data });
  }

  hello(): Sent {
    this.frame({ op: Opcode.HELLO, d: { heartbeat_interval: 60_000 } });
    return this.sent.at(-1) as Sent;
  }

  drop(code: number, reason = ""): void {
    this.readyState = 3;
    this.dispatchEvent(Object.assign(new Event("close"), { code, reason }));
  }

  get shard(): ShardId {
    const identify = this.sent.find((frame) => frame.op === Opcode.IDENTIFY);
    return identify?.d?.shard as ShardId;
  }

  ready(guilds: string[], extra: Record<string, unknown> = {}): void {
    const shard = this.shard;
    this.event(
      "READY",
      {
        session_id: `s${shard?.[0] ?? "x"}`,
        user: BOT,
        guilds: guilds.map((id) => ({ id, name: `g${id}`, owner_id: "1" })),
        channels: guilds.map((id) => ({ id: `${id}1`, guild_id: id, name: "salon", kind: "text" })),
        application: { id: "7", intents: 513, sessions: 1 },
        ...(shard === undefined ? {} : { shard }),
        ...extra,
      },
      1,
    );
  }
}

function advised(shards: number, limit: Partial<GatewayBot["session_start_limit"]> = {}): GatewayBot {
  return { url: "/gateway", shards, session_start_limit: { total: 1_000, remaining: 1_000, reset_after: 0, max_concurrency: 2, ...limit } };
}

function options(advice: GatewayBot): ConstructorParameters<typeof AutoShardedClient>[0] {
  FakeSocket.created = [];
  return {
    token: TOKEN,
    baseUrl: "http://127.0.0.1:9",
    logger: silentLogger,
    backoff: { baseMs: 1, maxMs: 2 },
    identifyIntervalMs: 40,
    createSocket: () => new FakeSocket() as unknown as WebSocket,
    fetch: async (url) => {
      assert.ok(url.endsWith("/api/v1/gateway/bot"), url);
      return new Response(JSON.stringify(advice), { status: 200, headers: { "content-type": "application/json" } });
    },
  };
}

async function sockets(count: number): Promise<FakeSocket[]> {
  const deadline = performance.now() + 5_000;
  while (FakeSocket.created.length < count) {
    assert.ok(performance.now() < deadline, `${FakeSocket.created.length} of ${count} sockets`);
    await new Promise((resolve) => setTimeout(resolve, 2));
  }
  return FakeSocket.created;
}

const settled = (): Promise<void> => new Promise((resolve) => setImmediate(resolve));

async function pair(): Promise<{ bot: AutoShardedClient; first: FakeSocket; second: FakeSocket; seen: string[] }> {
  const bot = new AutoShardedClient(options(advised(2)));
  const seen: string[] = [];
  for (const event of ["READY", "RESUMED"] as const) {
    bot.on(event, () => void seen.push(event));
  }
  for (const event of ["SHARD_READY", "SHARD_RESUMED", "SHARD_DISCONNECT", "SHARD_ERROR"] as const) {
    bot.on(event, ({ shard }) => void seen.push(`${event}:${shard[0]}`));
  }
  bot.onFatal(() => void seen.push("FATAL"));
  const started = bot.start();
  const [first, second] = (await sockets(2)) as [FakeSocket, FakeSocket];
  first.hello();
  second.hello();
  first.ready([EVEN]);
  second.ready([ODD]);
  await started;
  await settled();
  return { bot, first, second, seen };
}

test("the shard of a server follows the examples shared with the server and the Python SDK", () => {
  const vectors = JSON.parse(readFileSync(join(repoRoot, "docs", "protocol", "sharding-vectors.json"), "utf8")) as {
    cases: Array<{ guild_id: string; num_shards: number; shard_id: number }>;
  };
  assert.ok(vectors.cases.length >= 10);
  for (const { guild_id, num_shards, shard_id } of vectors.cases) {
    assert.equal(shardIndex(guild_id, num_shards), shard_id, `${guild_id} / ${num_shards}`);
  }
  assert.throws(() => shardIndex("1", 0), /whole number/);
  assert.throws(() => shardIndex("1", 1.5), /whole number/);
});

test("a start waits its turn for each half of the shards, before the socket opens", async () => {
  const gate = new IdentifyGate(2, 40);
  const order: number[] = [];
  const at: number[] = [];
  await Promise.all(
    [0, 1, 2, 3].map(async (id) => {
      const release = await gate.acquire(id);
      order.push(id);
      at.push(performance.now());
      release(true);
    }),
  );
  assert.deepEqual(order.slice(0, 2).sort(), [0, 1]);
  assert.deepEqual(order.slice(2).sort(), [2, 3]);
  assert.ok((at[2] as number) - (at[0] as number) >= 38);
  const free = new IdentifyGate(1, 10_000);
  (await free.acquire(0))(false);
  (await free.acquire(1))(false);
});

test("the advised number of shards starts, and READY comes once with every server", async () => {
  const bot = new AutoShardedClient(options(advised(3)));
  const readies: number[] = [];
  bot.on("READY", (ready) => void readies.push(ready.guilds.length));
  const started = bot.start();
  await sockets(2);
  assert.equal(FakeSocket.created.length, 2);
  const first = FakeSocket.created[0] as FakeSocket;
  const second = FakeSocket.created[1] as FakeSocket;
  assert.deepEqual(first.hello(), { op: Opcode.IDENTIFY, d: { token: `Bot ${TOKEN}`, intents: Intents.GUILDS | Intents.GUILD_MESSAGES, shard: [0, 3] } });
  second.hello();
  const identified = performance.now();
  first.ready(["100"]);
  second.ready(["200", "300"]);
  const third = (await sockets(3))[2] as FakeSocket;
  assert.ok(third.openedAt - identified >= 30);
  third.hello();
  assert.deepEqual([first.shard, second.shard, third.shard], [[0, 3], [1, 3], [2, 3]]);
  await settled();
  assert.deepEqual(readies, []);
  third.ready([]);
  await started;
  await settled();
  assert.deepEqual(readies, [3]);
  assert.equal(bot.shardCount, 3);
  assert.equal(bot.applicationId, "7");
  assert.deepEqual(bot.shards.map((shard) => [shard.id, shard.status, shard.guilds]), [[0, "ready", 1], [1, "ready", 2], [2, "ready", 0]]);
  bot.stop();
  assert.deepEqual(FakeSocket.created.map((socket) => socket.closedWith), [1000, 1000, 1000]);
});

test("each shard resumes on its own and tells the others nothing", async () => {
  const { bot, first, second, seen } = await pair();
  assert.deepEqual(seen, ["SHARD_READY:0", "SHARD_READY:1", "READY"]);
  seen.length = 0;
  second.event("GUILD_UPDATE", { id: ODD, name: "avant", owner_id: "1" }, 5);
  second.drop(4009);
  const back = (await sockets(3))[2] as FakeSocket;
  assert.deepEqual(back.hello(), { op: Opcode.RESUME, d: { token: `Bot ${TOKEN}`, session_id: "s1", seq: 5 } });
  assert.deepEqual(bot.shards.map((shard) => shard.status), ["ready", "reconnecting"]);
  assert.equal(first.closedWith, null);
  back.event("RESUMED", {}, 6);
  await settled();
  assert.deepEqual(seen, ["SHARD_DISCONNECT:1", "SHARD_RESUMED:1", "RESUMED"]);
  assert.equal(bot.cache.getGuild(ODD)?.name, "avant");
  bot.stop();
});

test("a session that is too old starts again through the gate and refreshes its own servers only", async () => {
  const { bot, second, seen } = await pair();
  seen.length = 0;
  second.drop(4009);
  const late = (await sockets(3))[2] as FakeSocket;
  assert.equal(late.hello().op, Opcode.RESUME);
  late.frame({ op: Opcode.INVALID_SESSION, d: false });
  assert.notEqual(late.closedWith, null);
  const fresh = (await sockets(4))[3] as FakeSocket;
  assert.equal(fresh.hello().op, Opcode.IDENTIFY);
  const other = String(11n << 22n);
  fresh.ready([other]);
  await settled();
  assert.ok(!seen.includes("READY"));
  assert.ok(seen.includes("SHARD_READY:1"));
  assert.ok(bot.cache.getGuild(EVEN) !== undefined);
  assert.ok(bot.cache.getGuild(ODD) === undefined);
  assert.ok(bot.cache.getGuild(other) !== undefined);
  bot.stop();
});

test("a shard that stops for good leaves the others alone, and the last one stops everything", async () => {
  const { bot, first, second, seen } = await pair();
  const errors: Error[] = [];
  bot.on("SHARD_ERROR", ({ error }) => void errors.push(error));
  first.drop(CloseCode.SHARD_REPLACED, "another connection took this shard");
  await settled();
  assert.deepEqual(bot.shards.map((shard) => shard.status), ["stopped", "ready"]);
  assert.match(errors[0]?.message ?? "", /another connection took this shard/);
  assert.ok(!seen.includes("FATAL"));
  assert.equal(second.closedWith, null);
  await new Promise((resolve) => setTimeout(resolve, 20));
  assert.equal(FakeSocket.created.length, 2);
  second.drop(CloseCode.SHARD_REFUSED, "num_shards must be between 1 and 1 on this instance");
  await settled();
  assert.equal(seen.filter((event) => event === "FATAL").length, 1);
});

test("a revoked token stops every shard and is said once", async () => {
  const { bot, first, second, seen } = await pair();
  seen.length = 0;
  const reasons: string[] = [];
  bot.onFatal((error) => void reasons.push(error.message));
  first.frame({ op: Opcode.INVALID_SESSION, d: false });
  second.frame({ op: Opcode.INVALID_SESSION, d: false });
  await settled();
  assert.deepEqual(seen, ["FATAL"]);
  assert.equal(reasons.length, 1);
  assert.deepEqual([first.closedWith, second.closedWith], [1000, 1000]);
  await new Promise((resolve) => setTimeout(resolve, 20));
  assert.equal(FakeSocket.created.length, 2);
});

test("a shard refused at the start does not hold the others back", async () => {
  const bot = new ShardedBotClient({ ...options(advised(1)), shardCount: 4, shardIds: [0, 1] });
  const refused: number[] = [];
  bot.on("SHARD_ERROR", ({ shard }) => void refused.push(shard[0]));
  const started = bot.start();
  const [first, second] = (await sockets(2)) as [FakeSocket, FakeSocket];
  first.hello();
  second.hello();
  first.drop(CloseCode.SHARD_REFUSED, "no");
  second.ready([ODD]);
  await started;
  await settled();
  assert.deepEqual(refused, [0]);
  assert.equal(bot.shardOf(String(2n << 22n)), 2);
  assert.deepEqual([...bot.latencies.keys()], [0, 1]);
  bot.stop();
});

test("a server that still holds the old number of shards is asked again after the delay it gives", async () => {
  assert.deepEqual(closeDecision(CloseCode.SHARD_CONFLICT, "close them first, retry_after=5"), { kind: "identify", waitMs: 5_000 });
  const bot = new ShardedBotClient({ ...options(advised(1)), shardCount: 1 });
  const started = bot.start();
  const first = (await sockets(1))[0] as FakeSocket;
  first.hello();
  first.drop(CloseCode.SHARD_CONFLICT, "close them first, retry_after=0");
  const second = (await sockets(2))[1] as FakeSocket;
  second.hello();
  assert.deepEqual(second.shard, [0, 1]);
  second.ready([]);
  await started;
  bot.stop();
});

test("too few session starts are told before any connection, with the time to wait", async () => {
  const bot = new AutoShardedClient(options(advised(4, { remaining: 3, reset_after: 61_500 })));
  await assert.rejects(bot.start(), (error) => error instanceof GatewayFatalError && /4 shard\(s\).*3 session start\(s\) left: retry in 62 s/.test(error.message));
  assert.equal(FakeSocket.created.length, 0);
});

test("an instance that does not answer yet is asked again, and a refused token is not", async () => {
  let asked = 0;
  const advice = advised(1);
  const answers = [500, 500, 500, 500, 500, 200];
  const base = options(advice);
  const bot = new AutoShardedClient({
    ...base,
    fetch: async () => {
      const status = answers[asked] ?? 200;
      asked += 1;
      return new Response(JSON.stringify(status === 200 ? advice : {}), { status, headers: { "content-type": "application/json" } });
    },
  });
  const started = bot.start();
  const only = (await sockets(1))[0] as FakeSocket;
  assert.deepEqual((only.hello().d as { shard: ShardId }).shard, [0, 1]);
  only.ready([]);
  await started;
  bot.stop();
  assert.equal(asked, 6);
  const refused = new AutoShardedClient({ ...base, fetch: async () => new Response("{}", { status: 401, headers: { "content-type": "application/json" } }) });
  await assert.rejects(refused.start(), UnauthorizedError);
});

test("a client stopped while its shards wait their turn opens nothing more", async () => {
  const bot = new ShardedBotClient({ ...options(advised(1)), shardCount: 6 });
  void bot.start().catch(() => undefined);
  const [first] = await sockets(2);
  first?.hello();
  bot.stop();
  await new Promise((resolve) => setTimeout(resolve, 120));
  assert.equal(FakeSocket.created.length, 2);
  assert.ok(bot.shards.every((shard) => shard.status === "stopped"));
});

test("voice goes through the shard of the server and the presence through one shard", async () => {
  const { bot, first, second } = await pair();
  const states = (socket: FakeSocket, op: number): unknown[] => socket.sent.filter((frame) => frame.op === op).map((frame) => frame.d);
  bot.joinVoice(ODD, "42").catch(() => undefined);
  assert.equal(states(first, Opcode.VOICE_STATE_UPDATE).length, 0);
  assert.equal((states(second, Opcode.VOICE_STATE_UPDATE)[0] as { guild_id: string }).guild_id, ODD);
  assert.equal(bot.setPresence({ status: "idle" }), true);
  assert.deepEqual(states(first, Opcode.PRESENCE_UPDATE), [{ status: "idle" }]);
  assert.deepEqual(states(second, Opcode.PRESENCE_UPDATE), []);
  first.drop(4009);
  assert.deepEqual(states(second, Opcode.PRESENCE_UPDATE), [{ status: "idle" }]);
  await assert.rejects(bot.joinVoice(EVEN, "41"), /not connected/);
  assert.equal(bot.voiceConnection(ODD)?.status, "connecting");
  bot.stop();
});

test("wrong shard settings are refused before the start", () => {
  const base = options(advised(1));
  assert.throws(() => new ShardedBotClient({ ...base, shardCount: 0 }), /shardCount/);
  assert.throws(() => new ShardedBotClient({ ...base, shardCount: 2, shardIds: [2] }), /0 to 1/);
  assert.throws(() => new ShardedBotClient({ ...base, shardCount: 2, shardIds: [] }), /0 to 1/);
  assert.throws(() => new ShardedBotClient({ ...base, shardCount: 2, shardIds: [1, 1] }), /0 to 1/);
});

test("a robot with one connection sends no shard and keeps its own rules", async () => {
  const bot = new RcordBot(options(advised(1)));
  const started = bot.start();
  const only = FakeSocket.created[0] as FakeSocket;
  assert.deepEqual(only.hello().d, { token: `Bot ${TOKEN}`, intents: Intents.GUILDS | Intents.GUILD_MESSAGES });
  only.ready([EVEN, ODD]);
  await started;
  only.drop(4009);
  const back = (await sockets(2))[1] as FakeSocket;
  assert.equal(back.hello().op, Opcode.RESUME);
  back.frame({ op: Opcode.INVALID_SESSION, d: false });
  assert.equal(back.closedWith, null);
  bot.stop();
  const decision = closeDecision(CloseCode.TOO_MANY_SESSIONS, "this bot already runs with shard: send shard too");
  assert.ok(decision.kind === "fatal" && decision.reason.includes("runs with shard"));
});
