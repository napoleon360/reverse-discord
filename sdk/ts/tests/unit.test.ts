import assert from "node:assert/strict";
import test from "node:test";
import {
  ActionRowBuilder,
  ButtonBuilder,
  EmbedBuilder,
  GatewayConnection,
  Intents,
  Opcode,
  RcordApi,
  RcordApiError,
  RestClient,
  SelectMenuBuilder,
  EntitySelectBuilder,
  Interaction,
  ModalBuilder,
  OPUS_SILENCE,
  TextInputBuilder,
  VoiceLimits,
  backoffDelay,
  isBotOpusPacket,
  opusPacketDurationUs,
  voiceUrlOf,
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
  assert.equal(new RestClient({ baseUrl: "http://127.0.0.1:1", token: "t" }).url("/guilds", { guild_id: "9", skip: undefined }), "http://127.0.0.1:1/api/v1/guilds?guild_id=9");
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
    baseUrl: "http://127.0.0.1:2",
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

test("reaction users ask for super reactions only when told to", async () => {
  const urls: string[] = [];
  const api = new RcordApi(
    new RestClient({
      baseUrl: "http://127.0.0.1:3",
      token: "secret",
      fetch: async (url) => {
        urls.push(url);
        return new Response(JSON.stringify({ emoji: "🔥", count: 1, users: [], burst: urls.length > 1 }), {
          status: 200,
          headers: { "content-type": "application/json" },
        });
      },
    }),
  );
  assert.equal((await api.reactionUsers("1", "2", "🔥")).burst, false);
  assert.equal((await api.reactionUsers("1", "2", "🔥", { burst: true })).burst, true);
  assert.deepEqual(
    urls.map((url) => url.replace("http://127.0.0.1:3/api/v1", "")),
    ["/channels/1/messages/2/reactions/%F0%9F%94%A5", "/channels/1/messages/2/reactions/%F0%9F%94%A5?burst=true"],
  );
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
    this.dispatchEvent(Object.assign(new Event("close"), { code, reason }));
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

test("modals, text inputs, entity menus and rich embeds build the J45 wire shapes", () => {
  const modal = new ModalBuilder("ticket", "Nouveau ticket")
    .addInput(TextInputBuilder.short("subject", "Sujet").setLength(3, 40).setPlaceholder("Résumé"))
    .addInput(TextInputBuilder.paragraph("details", "Détails").setRequired(false))
    .toJSON();
  assert.deepEqual(modal.components[0], {
    custom_id: "subject",
    label: "Sujet",
    style: "short",
    required: true,
    min_length: 3,
    max_length: 40,
    placeholder: "Résumé",
  });
  assert.equal(modal.components[1]?.style, "paragraph");
  assert.throws(() => new ModalBuilder("x", "y".repeat(46)), RangeError);
  assert.throws(() => new ModalBuilder("x", "X").toJSON(), RangeError);
  const crowded = new ModalBuilder("x", "X");
  for (let index = 0; index < 5; index += 1) {
    crowded.addInput(TextInputBuilder.short(`f${index}`, `F${index}`));
  }
  assert.throws(() => crowded.addInput(TextInputBuilder.short("f9", "F9")), RangeError);
  assert.throws(() => TextInputBuilder.short("a", "A").setLength(5, 2), RangeError);
  const picker = EntitySelectBuilder.users("assignee").setPlaceholder("Membre").setRange(1, 3).toJSON();
  assert.deepEqual(picker, { type: "user_select", custom_id: "assignee", placeholder: "Membre", min_values: 1, max_values: 3 });
  assert.deepEqual(EntitySelectBuilder.mentionables("cibles").setRange(1, 3).toJSON(), { type: "mentionable_select", custom_id: "cibles", min_values: 1, max_values: 3 });
  assert.throws(() => new ActionRowBuilder().addComponents(picker, ButtonBuilder.primary("a", "A")).toJSON(), RangeError);
  const logs = EntitySelectBuilder.channels("logs").setRange(0, 1).setChannelTypes("text").setDefaultValues("42").toJSON();
  assert.deepEqual(logs, { type: "channel_select", custom_id: "logs", min_values: 0, max_values: 1, channel_types: ["text"], default_values: ["42"] });
  assert.throws(() => EntitySelectBuilder.roles("r").setChannelTypes("text"), RangeError);
  assert.throws(() => EntitySelectBuilder.channels("c").setChannelTypes("text", "text"), RangeError);
  assert.throws(() => EntitySelectBuilder.users("u").setDefaultValues("bob"), RangeError);
  assert.throws(() => EntitySelectBuilder.users("u").setDefaultValues("1", "2").toJSON(), RangeError);
  const panel = new SelectMenuBuilder("categorie")
    .addOptions({ label: "Journal", value: "logs", emoji: "📋", default: true }, { label: "Langue", value: "langue" })
    .toJSON();
  assert.deepEqual(panel.options[0], { label: "Journal", value: "logs", emoji: "📋", default: true });
  assert.equal(panel.options[1]?.emoji, undefined);
  assert.throws(() => new SelectMenuBuilder("x").addOption({ label: "A", value: "a", emoji: "e".repeat(33) }), RangeError);
  assert.throws(
    () => new SelectMenuBuilder("x").setRange(1, 1).addOptions({ label: "A", value: "a", default: true }, { label: "B", value: "b", default: true }).toJSON(),
    RangeError,
  );
  const embed = new EmbedBuilder()
    .setAuthor("Modération", { url: "https://example.org", iconUrl: "https://example.org/i.png" })
    .setImage("https://example.org/big.png")
    .setTimestamp(1_795_000_000_000)
    .setFooter("rcord", "https://example.org/f.png")
    .toJSON();
  assert.equal(embed.author?.name, "Modération");
  assert.equal(embed.timestamp, 1_795_000_000_000);
  assert.equal(embed.footer?.icon_url, "https://example.org/f.png");
  assert.throws(() => new EmbedBuilder().setAuthor("a\nb"), RangeError);
});

test("opus packets are checked like the server before they leave the bot", () => {
  assert.equal(opusPacketDurationUs(OPUS_SILENCE), 20_000);
  assert.equal(isBotOpusPacket(OPUS_SILENCE), true);
  assert.equal(isBotOpusPacket(new Uint8Array([0x50, 1, 2])), false);
  assert.equal(isBotOpusPacket(new Uint8Array([0xf8, ...new Array(VoiceLimits.PACKET_MAX_BYTES).fill(1)])), false);
  assert.equal(isBotOpusPacket(new Uint8Array([(29 << 3) | 3, 4, 1])), true);
  assert.equal(isBotOpusPacket(new Uint8Array([])), false);
  assert.equal(voiceUrlOf("https://chat.example.org/api/v1", "/api/v1/voice/bot"), "wss://chat.example.org/api/v1/voice/bot");
  assert.equal(voiceUrlOf("http://127.0.0.1:8080", "/api/v1/voice/bot"), "ws://127.0.0.1:8080/api/v1/voice/bot");
});

test("interactions defer, open modals, follow up and edit their reply through the token routes", async () => {
  const calls: Array<{ method: string; url: string; body: unknown; auth: string | null }> = [];
  const rest = new RestClient({
    baseUrl: "http://127.0.0.1:9",
    token: "secret",
    fetch: async (input, init) => {
      const headers = (init?.headers ?? {}) as Record<string, string>;
      calls.push({
        method: init?.method ?? "GET",
        url: input,
        body: init?.body === undefined ? undefined : JSON.parse(String(init.body)),
        auth: headers.Authorization ?? null,
      });
      return new Response(JSON.stringify({ id: "9", content: "" }), { status: 200, headers: { "content-type": "application/json" } });
    },
  });
  const user = { id: "5", username: "bob" };
  const command = new Interaction(
    {
      id: "77",
      token: "tok/en",
      application_id: "1",
      guild_id: "2",
      channel_id: "3",
      user,
      app_permissions: 3,
      data: {
        type: "command",
        command_id: "4",
        name: "ticket",
        options: [{ name: "open", type: "subcommand", value: null, options: [{ name: "topic", type: "string", value: "aide" }] }],
      },
    },
    rest,
  );
  assert.deepEqual(command.subcommand, ["open"]);
  assert.equal(command.option("topic"), "aide");
  assert.equal(command.appPermissions, 3);
  await command.showModal(new ModalBuilder("ticket", "Ticket").addInput(TextInputBuilder.short("subject", "Sujet")));
  await assert.rejects(command.defer(), /already been answered/);
  const submitted = new Interaction(
    {
      id: "78",
      token: "t2",
      application_id: "1",
      guild_id: "2",
      channel_id: "3",
      user,
      data: { type: "modal_submit", custom_id: "ticket", fields: [{ custom_id: "subject", value: "Aide" }] },
    },
    rest,
  );
  assert.equal(submitted.field("subject"), "Aide");
  assert.deepEqual(submitted.fields, { subject: "Aide" });
  await assert.rejects(submitted.showModal(new ModalBuilder("x", "X").addInput(TextInputBuilder.short("a", "A"))));
  await submitted.defer({ ephemeral: true });
  await submitted.editReply("Ticket ouvert");
  await submitted.followUp("Seul toi vois ceci", { ephemeral: true });
  await submitted.deleteFollowUp("90");
  await submitted.deleteReply();
  const typing = new Interaction(
    {
      id: "79",
      token: "t3",
      application_id: "1",
      guild_id: "2",
      channel_id: "3",
      user,
      data: { type: "autocomplete", command_id: "4", name: "play", options: [{ name: "song", type: "string", value: "bea", focused: true }] },
    },
    rest,
  );
  assert.deepEqual(typing.focused, { name: "song", value: "bea" });
  await typing.autocomplete([{ name: "Beatles", value: "beatles" }]);
  assert.deepEqual(
    calls.map((call) => [call.method, call.url.replace("http://127.0.0.1:9/api/v1", ""), call.auth]),
    [
      ["POST", "/interactions/77/tok%2Fen/callback", null],
      ["POST", "/interactions/78/t2/callback", null],
      ["PATCH", "/interactions/78/t2/messages/@original", null],
      ["POST", "/interactions/78/t2/followups", null],
      ["DELETE", "/interactions/78/t2/messages/90", null],
      ["DELETE", "/interactions/78/t2/messages/@original", null],
      ["POST", "/interactions/79/t3/callback", null],
    ],
  );
  assert.equal((calls[0]?.body as { type: string }).type, "modal");
  assert.deepEqual(calls[1]?.body, { type: "deferred_channel_message", data: { ephemeral: true } });
  assert.deepEqual(calls[3]?.body, { content: "Seul toi vois ceci", embeds: [], components: [], ephemeral: true });
  assert.deepEqual(calls[6]?.body, { type: "autocomplete_result", data: { choices: [{ name: "Beatles", value: "beatles" }] } });
});
