import assert from "node:assert/strict";
import test from "node:test";
import {
  ActionRowBuilder,
  ButtonBuilder,
  EmbedBuilder,
  GatewayConnection,
  Intents,
  Opcode,
  RcordApiError,
  RestClient,
  SelectMenuBuilder,
  backoffDelay,
  closeDecision,
  gatewayUrlOf,
  isCleartextRemote,
  messageBody,
  normalizeBaseUrl,
  parseColor,
  retryDelayMs,
  snowflakeTime,
} from "../src/index.ts";
import type { Logger } from "../src/index.ts";

const silent: Logger = { info: () => {}, warn: () => {}, error: () => {} };

test("embeds and buttons build the wire shapes of rcord", () => {
  const embed = new EmbedBuilder()
    .setTitle("Pong !")
    .setDescription("12 ms")
    .setColor("#5865F2")
    .addField("Essai", "1", true)
    .setFooter("starter")
    .toJSON();
  assert.deepEqual(embed, {
    title: "Pong !",
    description: "12 ms",
    color: 0x5865f2,
    fields: [{ name: "Essai", value: "1", inline: true }],
    footer: { text: "starter" },
  });
  const row = new ActionRowBuilder()
    .addComponents(ButtonBuilder.primary("ping:again", "Relancer"), ButtonBuilder.link("https://example.org", "Docs"))
    .toJSON();
  assert.deepEqual(row.components[0], { type: "button", style: "primary", custom_id: "ping:again", label: "Relancer" });
  assert.equal(row.components[1]?.type, "button");
  assert.throws(() => new EmbedBuilder().setTitle(""), RangeError);
  assert.throws(() => new EmbedBuilder().setTitle("x".repeat(257)), RangeError);
  assert.throws(() => parseColor(0x1000000), RangeError);
  assert.throws(() => new ButtonBuilder("primary").setLabel("Sans identifiant").toJSON(), RangeError);
  assert.throws(() => ButtonBuilder.link("http://example.org", "Docs"), RangeError);
  const menu = new SelectMenuBuilder("couleur").addOption({ label: "Vert", value: "green" }).toJSON();
  assert.throws(() => new ActionRowBuilder().addComponents(menu, ButtonBuilder.primary("a", "A")).toJSON(), RangeError);
  const crowded = new ActionRowBuilder();
  for (let index = 0; index < 6; index += 1) {
    crowded.addComponents(ButtonBuilder.secondary(`b${index}`, `B${index}`));
  }
  assert.throws(() => crowded.toJSON(), RangeError);
  assert.deepEqual(messageBody("salut"), { content: "salut", embeds: [], components: [] });
  assert.equal(messageBody({ embeds: [new EmbedBuilder().setTitle("T")] }).embeds[0]?.title, "T");
});

test("addresses, snowflakes and intents follow the protocol", () => {
  assert.equal(normalizeBaseUrl("https://pi.local/"), "https://pi.local");
  assert.equal(normalizeBaseUrl("http://127.0.0.1:8080/api/v1"), "http://127.0.0.1:8080");
  assert.throws(() => normalizeBaseUrl("ftp://pi.local"), TypeError);
  assert.equal(gatewayUrlOf("https://pi.local"), "wss://pi.local/gateway");
  assert.equal(gatewayUrlOf("http://127.0.0.1:8080/"), "ws://127.0.0.1:8080/gateway");
  assert.equal(isCleartextRemote("http://192.168.1.20:8080"), true);
  assert.equal(isCleartextRemote("http://127.0.0.1:8080"), false);
  assert.equal(isCleartextRemote("https://pi.local"), false);
  assert.equal(snowflakeTime(String((5000n << 22n) | 7n)), 1_767_225_605_000);
  assert.equal(Intents.GUILDS | Intents.GUILD_MESSAGES, 513);
  assert.equal(Intents.MESSAGE_CONTENT, 32_768);
  assert.equal(new RestClient({ baseUrl: "http://h:1", token: "t" }).url("/guilds", { guild_id: "9", skip: undefined }), "http://h:1/api/v1/guilds?guild_id=9");
});

test("reconnection waits grow, honour retry_after and stop on fatal codes", () => {
  assert.equal(backoffDelay(0, {}, () => 0), 500);
  assert.equal(backoffDelay(0, {}, () => 1), 1_000);
  assert.equal(backoffDelay(3, {}, () => 1), 8_000);
  assert.equal(backoffDelay(20, { maxMs: 60_000 }, () => 1), 60_000);
  assert.deepEqual(closeDecision(4014, ""), { kind: "fatal", reason: "two gateway sessions are already open for this bot (close 4014)" });
  assert.deepEqual(closeDecision(4013, "reconnecting too fast, retry_after=8"), { kind: "identify", waitMs: 8_000 });
  assert.deepEqual(closeDecision(4013, "reconnecting too fast"), { kind: "identify", waitMs: null });
  assert.deepEqual(closeDecision(4009, ""), { kind: "resume" });
  assert.deepEqual(closeDecision(1006, ""), { kind: "resume" });
  assert.equal(retryDelayMs(0, { code: 40031, retry_after: 7 }, null), 7_000);
  assert.equal(retryDelayMs(0, { code: 40029 }, "3"), 3_000);
  assert.equal(retryDelayMs(2, { code: 40029 }, null), 2_000);
  assert.equal(retryDelayMs(0, {}, "999"), 30_000);
});

test("the REST client retries a 429 and reports API errors with their code", async () => {
  const calls: Array<{ url: string; auth: string | null }> = [];
  const answers = [
    new Response(JSON.stringify({ code: 40029, message: "rate limited", retry_after: 0 }), {
      status: 429,
      headers: { "content-type": "application/json" },
    }),
    new Response(JSON.stringify([{ id: "1", name: "ping" }]), { status: 200, headers: { "content-type": "application/json" } }),
    new Response(JSON.stringify({ code: 40047, message: "an application cannot register more than 50 commands" }), {
      status: 400,
      headers: { "content-type": "application/json" },
    }),
  ];
  const rest = new RestClient({
    baseUrl: "http://pi.local",
    token: "secret",
    fetch: async (url, init) => {
      calls.push({ url, auth: new Headers(init?.headers).get("authorization") });
      const next = answers.shift();
      assert.ok(next !== undefined);
      return next;
    },
  });
  const listed = await rest.put<Array<{ name: string }>>("/applications/5/commands", [{ name: "ping", description: "Pong" }]);
  assert.equal(listed[0]?.name, "ping");
  assert.equal(calls.length, 2);
  assert.equal(calls[0]?.auth, "Bot secret");
  await assert.rejects(rest.get("/x", { auth: false }), (error: unknown) => {
    assert.ok(error instanceof RcordApiError);
    assert.equal(error.status, 400);
    assert.equal(error.code, 40047);
    return true;
  });
  assert.equal(calls[2]?.auth, null);
});

class FakeSocket extends EventTarget {
  static created: FakeSocket[] = [];
  readyState = 1;
  sent: Array<{ op: number; d?: unknown }> = [];
  closedWith: number | null = null;
  readonly url: string;

  constructor(url: string) {
    super();
    this.url = url;
    FakeSocket.created.push(this);
  }

  send(raw: string): void {
    this.sent.push(JSON.parse(raw) as { op: number; d?: unknown });
  }

  close(code = 1000): void {
    this.closedWith = code;
    this.readyState = 3;
  }

  frame(value: unknown): void {
    this.dispatchEvent(new MessageEvent("message", { data: JSON.stringify(value) }));
  }

  drop(code: number, reason = ""): void {
    this.readyState = 3;
    this.dispatchEvent(new CloseEvent("close", { code, reason }));
  }
}

test("the gateway identifies, resumes after a drop and stops on a refused token", async () => {
  FakeSocket.created = [];
  const events: string[] = [];
  const fatal: string[] = [];
  const gateway = new GatewayConnection({
    url: "ws://pi.local/gateway",
    token: "secret",
    intents: 513,
    logger: silent,
    backoff: { baseMs: 1, maxMs: 2 },
    createSocket: (url) => new FakeSocket(url) as unknown as WebSocket,
    onDispatch: (event) => events.push(event),
    onFatal: (error) => fatal.push(error.message),
  });
  gateway.connect();
  const first = FakeSocket.created[0];
  assert.ok(first !== undefined);
  first.frame({ op: Opcode.HELLO, d: { heartbeat_interval: 60_000 } });
  assert.deepEqual(first.sent[0], { op: Opcode.IDENTIFY, d: { token: "Bot secret", intents: 513 } });
  first.frame({ op: Opcode.DISPATCH, t: "READY", s: 1, d: { session_id: "abc", user: { id: "1", username: "bot" }, guilds: [] } });
  first.frame({ op: Opcode.DISPATCH, t: "MESSAGE_CREATE", s: 2, d: {} });
  assert.equal(gateway.sessionId, "abc");
  assert.equal(gateway.sequence, 2);
  first.drop(4009);
  await new Promise((resolve) => setTimeout(resolve, 20));
  const second = FakeSocket.created[1];
  assert.ok(second !== undefined);
  second.frame({ op: Opcode.HELLO, d: { heartbeat_interval: 60_000 } });
  assert.deepEqual(second.sent[0], { op: Opcode.RESUME, d: { token: "Bot secret", session_id: "abc", seq: 2 } });
  second.frame({ op: Opcode.DISPATCH, t: "RESUMED", s: 3, d: {} });
  second.frame({ op: Opcode.HEARTBEAT });
  assert.deepEqual(second.sent[1], { op: Opcode.HEARTBEAT, d: 3 });
  second.drop(4014);
  assert.equal(fatal.length, 1);
  assert.equal(FakeSocket.created.length, 2);
  assert.deepEqual(events, ["READY", "MESSAGE_CREATE", "RESUMED"]);
  gateway.connect();
  const third = FakeSocket.created[2];
  assert.ok(third !== undefined);
  third.frame({ op: Opcode.HELLO, d: { heartbeat_interval: 60_000 } });
  assert.equal(third.sent[0]?.op, Opcode.RESUME);
  third.frame({ op: Opcode.INVALID_SESSION, d: false });
  third.frame({ op: Opcode.HELLO, d: { heartbeat_interval: 60_000 } });
  gateway.stop();
  assert.equal(third.closedWith, 1000);
  gateway.connect();
  const fourth = FakeSocket.created[3];
  assert.ok(fourth !== undefined);
  fourth.frame({ op: Opcode.HELLO, d: { heartbeat_interval: 60_000 } });
  assert.equal(fourth.sent[0]?.op, Opcode.IDENTIFY);
  fourth.frame({ op: Opcode.INVALID_SESSION, d: false });
  assert.equal(fatal.length, 2);
  assert.equal(fourth.closedWith, 1000);
});
