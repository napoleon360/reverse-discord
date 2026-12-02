import assert from "node:assert/strict";
import { spawn } from "node:child_process";
import type { ChildProcess } from "node:child_process";
import { randomBytes } from "node:crypto";
import { copyFileSync, mkdirSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { connect as tcpConnect, createServer } from "node:net";
import { dirname, join, resolve } from "node:path";
import test from "node:test";
import { fileURLToPath, pathToFileURL } from "node:url";
import { SNIPPET_TOPICS, quickstart, snippet } from "../../../apps/desktop/ui/src/lib/devDocs.ts";
import type { DocLanguage, SnippetTopic } from "../../../apps/desktop/ui/src/lib/devDocs.ts";
import {
  ActionRowBuilder,
  BOT_ROUTES,
  ButtonBuilder,
  EmbedBuilder,
  Intents,
  Permissions,
  RcordBot,
  SelectMenuBuilder,
  listen,
  oggOpusPackets,
  readOggOpus,
  silence,
  silentLogger,
} from "../src/index.ts";
import type { Cog, Interaction, RcordApi, VoiceConnection } from "../src/index.ts";

type Json = Record<string, any>;

const here = dirname(fileURLToPath(import.meta.url));
const sdkRoot = resolve(here, "..");
const repoRoot = resolve(sdkRoot, "..", "..");
const suffix = process.platform === "win32" ? ".exe" : "";
const serverBin = process.env.RCORD_SERVER_BIN ?? join(repoRoot, "target", "debug", `rcord-server${suffix}`);
const voiceBin = process.env.RCORD_VOICE_BIN ?? join(repoRoot, "target", "debug", `rcord-voice${suffix}`);
const python = process.env.RCORD_PYTHON ?? (process.platform === "win32" ? "python" : "python3");
const melodyFile = join(sdkRoot, "examples", "assets", "melody.opus");
const melody = readOggOpus(new Uint8Array(readFileSync(melodyFile))).packets;
const VIEW_CHANNEL = 1 << 0;
const SEND_MESSAGES = 1 << 1;
const HEARTBEAT_MS = 1_000;
const IDLE_MS = 3_500;
const RECONNECT_TRACES = [/gateway closed/i, /heartbeat not acknowledged/i, /reconnect/i, /unreachable/i];
const MANAGE_ROLES = 1 << 22;
const COMMUNITY_PERMISSIONS =
  Permissions.VIEW_CHANNEL |
  Permissions.SEND_MESSAGES |
  Permissions.MANAGE_MESSAGES |
  Permissions.CONNECT |
  Permissions.SPEAK |
  Permissions.MANAGE_CHANNELS |
  MANAGE_ROLES |
  Permissions.MANAGE_GUILD |
  Permissions.KICK_MEMBERS |
  Permissions.MODERATE_MEMBERS;
const SWEEP_PERMISSIONS =
  COMMUNITY_PERMISSIONS |
  Permissions.BAN_MEMBERS |
  Permissions.ADD_REACTIONS |
  Permissions.MUTE_MEMBERS |
  Permissions.MOVE_MEMBERS |
  Permissions.DEAFEN_MEMBERS |
  Permissions.VIEW_AUDIT_LOG |
  Permissions.MANAGE_WEBHOOKS |
  Permissions.MANAGE_NICKNAMES;
const COMMUNITY_INTENTS = Intents.GUILDS | Intents.GUILD_MEMBERS | Intents.GUILD_MESSAGES | Intents.GUILD_VOICE_STATES;
const ONLY = process.env.RCORD_LIVE_ONLY === undefined ? null : new RegExp(process.env.RCORD_LIVE_ONLY, "i");

function skipped(name: string): { skip: boolean } {
  return { skip: ONLY !== null && !ONLY.test(name) };
}

function sleep(ms: number): Promise<void> {
  return new Promise((done) => setTimeout(done, ms));
}

function freePort(): Promise<number> {
  return new Promise((done, fail) => {
    const probe = createServer();
    probe.once("error", fail);
    probe.listen(0, "127.0.0.1", () => {
      const address = probe.address();
      const port = typeof address === "object" && address !== null ? address.port : 0;
      probe.close(() => done(port));
    });
  });
}

function reachable(port: number): Promise<boolean> {
  return new Promise((done) => {
    const socket = tcpConnect(port, "127.0.0.1");
    socket.once("connect", () => {
      socket.destroy();
      done(true);
    });
    socket.once("error", () => done(false));
  });
}

async function until<T>(label: string, probe: () => Promise<T | null>, timeoutMs = 20_000): Promise<T> {
  const deadline = Date.now() + timeoutMs;
  while (Date.now() < deadline) {
    const found = await probe().catch(() => null);
    if (found !== null) {
      return found;
    }
    await sleep(150);
  }
  throw new Error(`timed out waiting for ${label}`);
}

function sameBytes(left: Uint8Array, right: Uint8Array): boolean {
  return left.length === right.length && left.every((byte, index) => byte === right[index]);
}

function followsMelody(heard: Uint8Array[]): number {
  let cursor = 0;
  for (const frame of heard) {
    const payload = frame.slice(18);
    while (cursor < melody.length && !sameBytes(melody[cursor] as Uint8Array, payload)) {
      cursor += 1;
    }
    if (cursor === melody.length) {
      return -1;
    }
    cursor += 1;
  }
  return heard.length;
}

class Watcher {
  readonly socket: WebSocket;
  #frames: Json[] = [];
  #cursor = 0;
  #sequence: number | null = null;
  #beat: ReturnType<typeof setInterval> | null = null;

  constructor(socket: WebSocket) {
    this.socket = socket;
    socket.addEventListener("message", (event: MessageEvent) => {
      const frame = JSON.parse(String(event.data)) as Json;
      if (typeof frame.s === "number") {
        this.#sequence = frame.s;
      }
      if (frame.op === 10 && this.#beat === null) {
        this.#beat = setInterval(() => socket.send(JSON.stringify({ op: 1, d: this.#sequence })), frame.d.heartbeat_interval as number);
      }
      this.#frames.push(frame);
    });
    socket.addEventListener("close", () => this.close());
  }

  close(): void {
    if (this.#beat !== null) {
      clearInterval(this.#beat);
      this.#beat = null;
    }
  }

  async next(event: string, check: (data: Json) => boolean, timeoutMs = 30_000): Promise<Json> {
    const deadline = Date.now() + timeoutMs;
    while (Date.now() < deadline) {
      while (this.#cursor < this.#frames.length) {
        const frame = this.#frames[this.#cursor] as Json;
        this.#cursor += 1;
        if (frame.op === 0 && frame.t === event && check(frame.d as Json)) {
          return frame.d as Json;
        }
      }
      await sleep(50);
    }
    throw new Error(`timed out waiting for ${event}`);
  }

  async seek(event: string, check: (data: Json) => boolean, timeoutMs = 15_000): Promise<Json> {
    const deadline = Date.now() + timeoutMs;
    while (Date.now() < deadline) {
      const found = this.#frames.find((frame) => frame.op === 0 && frame.t === event && check(frame.d as Json));
      if (found !== undefined) {
        return found.d as Json;
      }
      await sleep(50);
    }
    throw new Error(`timed out seeking ${event}`);
  }
}

type Account = { name: string; id: string; auth: string; watcher: Watcher };
type App = { id: string; token: string; name: string; botId: string; roleId: string };
type Guild = { id: string; text: string; voice: string };

class Harness {
  readonly label: string;
  readonly sfu: boolean;
  base = "";
  readonly dataDir: string;
  readonly children: ChildProcess[] = [];
  readonly watchers: Watcher[] = [];
  readonly output: string[] = [];
  readonly secret = randomBytes(32).toString("hex");
  voiceEnv: Record<string, string> = {};

  constructor(label: string, sfu: boolean) {
    this.label = label;
    this.sfu = sfu;
    this.dataDir = join(repoRoot, "target", `sdk-live-${process.pid}-${label}`);
  }

  async start(): Promise<void> {
    rmSync(this.dataDir, { recursive: true, force: true });
    mkdirSync(join(this.dataDir, "attachments"), { recursive: true });
    const port = await freePort();
    this.base = `http://127.0.0.1:${port}`;
    let control = "";
    if (this.sfu) {
      const media = await freePort();
      const controlPort = await freePort();
      control = `127.0.0.1:${controlPort}`;
      this.voiceEnv = {
        RCORD_VOICE_BIND: `127.0.0.1:${media}`,
        RCORD_VOICE_CONTROL_BIND: control,
        RCORD_VOICE_PUBLIC_ADDR: `127.0.0.1:${media}`,
        RCORD_VOICE_TOKEN_SECRET: this.secret,
      };
      this.launch("voice", voiceBin, [], { ...this.voiceEnv, RUST_LOG: "warn" }, this.dataDir);
      await until("rcord-voice control port", async () => ((await reachable(controlPort)) ? true : null));
    }
    const database = `sqlite://${this.dataDir.replace(/\\/g, "/")}/rcord.db?mode=rwc`;
    this.launch(
      "server",
      serverBin,
      [],
      {
        DATABASE_URL: database,
        RCORD_DATA_DIR: this.dataDir,
        RCORD_ATTACHMENT_DIR: join(this.dataDir, "attachments"),
        RCORD_HTTP_BIND: `127.0.0.1:${port}`,
        RCORD_PUBLIC_HOST: "127.0.0.1",
        RCORD_VOICE_TOKEN_SECRET: this.secret,
        RCORD_VOICE_CONTROL_ADDR: control,
        RCORD_GATEWAY_HEARTBEAT_MS: String(HEARTBEAT_MS),
        RUST_LOG: "warn",
      },
      this.dataDir,
    );
    await until("rcord-server /health", async () => {
      const response = await fetch(`${this.base}/health`);
      return response.ok ? true : null;
    });
  }

  launch(label: string, command: string, args: string[], env: Record<string, string>, cwd = repoRoot): ChildProcess {
    const child = spawn(command, args, {
      cwd,
      env: { ...process.env, PYTHONUTF8: "1", PYTHONDONTWRITEBYTECODE: "1", PYTHONUNBUFFERED: "1", ...env },
      stdio: ["ignore", "pipe", "pipe"],
    });
    child.stdout?.on("data", (chunk: Buffer) => this.output.push(`[${label}] ${chunk.toString()}`));
    child.stderr?.on("data", (chunk: Buffer) => this.output.push(`[${label}] ${chunk.toString()}`));
    this.children.push(child);
    return child;
  }

  async sfuStatus(): Promise<Json> {
    const child = spawn(voiceBin, ["status"], { cwd: this.dataDir, env: { ...process.env, ...this.voiceEnv, RUST_LOG: "off" }, stdio: ["ignore", "pipe", "pipe"] });
    let text = "";
    child.stdout.on("data", (chunk: Buffer) => {
      text += chunk.toString();
    });
    const code = await new Promise<number | null>((done) => child.once("exit", (exit) => done(exit)));
    assert.equal(code, 0, `rcord-voice status failed: ${text}`);
    return JSON.parse(text) as Json;
  }

  async api(method: string, path: string, authorization: string | null, body?: unknown): Promise<{ status: number; body: any }> {
    const headers: Record<string, string> = {};
    if (authorization !== null) {
      headers.Authorization = authorization;
    }
    if (body !== undefined) {
      headers["Content-Type"] = "application/json";
    }
    const init: RequestInit = { method, headers };
    if (body !== undefined) {
      init.body = JSON.stringify(body);
    }
    const response = await fetch(`${this.base}/api/v1${path}`, init);
    const text = await response.text();
    let parsed: unknown = text;
    try {
      parsed = JSON.parse(text);
    } catch {
      parsed = text;
    }
    return { status: response.status, body: parsed };
  }

  async ok(method: string, path: string, authorization: string | null, body?: unknown): Promise<any> {
    const answered = await this.api(method, path, authorization, body);
    assert.ok(answered.status >= 200 && answered.status < 300, `${method} ${path} → ${answered.status} ${JSON.stringify(answered.body)}`);
    return answered.body;
  }

  async watch(token: string): Promise<Watcher> {
    const socket = new WebSocket(`${this.base.replace(/^http/, "ws")}/gateway`);
    const watcher = new Watcher(socket);
    this.watchers.push(watcher);
    await new Promise<void>((done, fail) => {
      socket.addEventListener("open", () => done(), { once: true });
      socket.addEventListener("error", () => fail(new Error("gateway refused the connection")), { once: true });
    });
    socket.send(JSON.stringify({ op: 2, d: { token } }));
    await watcher.next("READY", () => true);
    return watcher;
  }

  async register(username: string): Promise<Account> {
    const registered = await this.ok("POST", "/auth/register", null, { username, password: "sdk live correct horse battery" });
    const auth = `Bearer ${registered.token as string}`;
    const me = await this.ok("GET", "/users/me", auth);
    return { name: username, id: me.id as string, auth, watcher: await this.watch(registered.token as string) };
  }

  async guild(owner: Account, name: string): Promise<Guild> {
    const created = await this.ok("POST", "/guilds", owner.auth, { name });
    const channels = (await this.ok("GET", `/guilds/${created.id as string}/channels`, owner.auth)) as Json[];
    return {
      id: created.id as string,
      text: channels.find((channel) => channel.kind === "text")?.id as string,
      voice: channels.find((channel) => channel.kind === "voice")?.id as string,
    };
  }

  async join(owner: Account, guildId: string, member: Account): Promise<void> {
    const invite = await this.ok("POST", `/guilds/${guildId}/invites`, owner.auth, {});
    await this.ok("POST", `/invites/${invite.code as string}`, member.auth, {});
  }

  async application(owner: Account, guildId: string, name: string, permissions: number, intents: number | null = null): Promise<App> {
    const created = await this.ok("POST", "/applications", owner.auth, { name, description: "Robot d'exemple" });
    const id = created.application.id as string;
    if (intents !== null) {
      await this.ok("PUT", `/applications/${id}/intents`, owner.auth, { intents });
    }
    const installed = await this.ok("POST", `/applications/${id}/install`, owner.auth, { guild_id: guildId, permissions });
    return { id, token: created.token as string, name, botId: created.application.bot.id as string, roleId: installed.role_id as string };
  }

  async interact(account: Account, body: Json): Promise<Json> {
    for (let attempt = 0; attempt < 15; attempt += 1) {
      const answered = await this.api("POST", "/interactions", account.auth, body);
      if (answered.status === 429) {
        await sleep(1_100);
        continue;
      }
      assert.ok(answered.status === 202 || answered.status === 200, `interaction → ${answered.status} ${JSON.stringify(answered.body)}`);
      return answered.body as Json;
    }
    throw new Error("interactions stayed rate limited");
  }

  async stopChild(child: ChildProcess): Promise<void> {
    if (child.exitCode !== null || child.signalCode !== null) {
      return;
    }
    const exited = new Promise<void>((done) => child.once("exit", () => done()));
    child.kill();
    await Promise.race([exited, sleep(5_000)]);
  }

  async stop(): Promise<void> {
    for (const watcher of this.watchers) {
      watcher.close();
      watcher.socket.close();
    }
    for (const child of [...this.children].reverse()) {
      await this.stopChild(child);
    }
    for (let attempt = 0; attempt < 20; attempt += 1) {
      try {
        rmSync(this.dataDir, { recursive: true, force: true });
        return;
      } catch {
        await sleep(250);
      }
    }
  }
}

type Scene = {
  harness: Harness;
  owner: string;
  account: Account;
  watcher: Watcher;
  guildId: string;
  channelId: string;
  starter: App;
  quickstart: App;
};

async function prepare(harness: Harness): Promise<Scene> {
  const account = await harness.register("sdk_owner");
  const guild = await harness.guild(account, "Banc SDK");
  const starter = await harness.application(account, guild.id, "Starter", VIEW_CHANNEL | SEND_MESSAGES);
  const quick = await harness.application(account, guild.id, "Quickstart", VIEW_CHANNEL | SEND_MESSAGES);
  return { harness, owner: account.auth, account, watcher: account.watcher, guildId: guild.id, channelId: guild.text, starter, quickstart: quick };
}

async function build(harness: Harness): Promise<void> {
  const compiler = harness.launch("tsc", process.execPath, [join(sdkRoot, "node_modules", "typescript", "bin", "tsc"), "-p", join(sdkRoot, "tsconfig.build.json")], {});
  const code = await new Promise<number | null>((done) => compiler.once("exit", (exit) => done(exit)));
  assert.equal(code, 0, `npm run build failed: ${harness.output.join("")}`);
}

function lines(harness: Harness, flavour: string): string {
  return harness.output.filter((line) => line.startsWith(`[${flavour}]`)).join("");
}

async function commandsOf(harness: Harness, auth: string, guildId: string, app: App): Promise<Map<string, string>> {
  const listed = (await harness.ok("GET", `/guilds/${guildId}/commands`, auth)) as Json[];
  return new Map(listed.filter((entry) => entry.application_id === app.id).map((entry) => [entry.name as string, entry.id as string]));
}

async function online(scene: Scene, app: App, flavour: string, command: string, args: string[], env: Record<string, string> = {}): Promise<{ bot: ChildProcess; ping: Json }> {
  const { harness, owner, guildId } = scene;
  const bot = harness.launch(flavour, command, args, { RCORD_BOT_TOKEN: app.token, RCORD_URL: harness.base, ...env });
  await until(`${flavour} bot online`, async () => (lines(harness, flavour).includes("prêt") ? true : null), 30_000);
  await sleep(IDLE_MS);
  const commands = await harness.api("GET", `/guilds/${guildId}/commands`, owner);
  const ping = (commands.body as Json[]).find((entry) => entry.name === "ping" && entry.application_id === app.id);
  assert.ok(ping !== undefined, `/ping registered by the ${flavour} bot: ${JSON.stringify(commands.body)}`);
  assert.equal(ping.application_name, app.name);
  return { bot, ping };
}

async function press(scene: Scene, messageId: string, customId: string): Promise<Json> {
  return scene.harness.interact(scene.account, { type: "component", channel_id: scene.channelId, message_id: messageId, custom_id: customId });
}

async function runPing(scene: Scene, ping: Json): Promise<Json> {
  const accepted = await scene.harness.interact(scene.account, { type: "command", channel_id: scene.channelId, command_id: ping.id });
  const reply = await scene.watcher.next("MESSAGE_CREATE", (message) => message.app?.interaction?.id === accepted.id);
  assert.equal(reply.author_bot, true);
  assert.equal(reply.app.interaction.name, "ping");
  return reply;
}

function steady(scene: Scene, flavour: string): void {
  const output = lines(scene.harness, flavour);
  for (const trace of RECONNECT_TRACES) {
    assert.doesNotMatch(output, trace, `${flavour} bot reconnected while heartbeating every ${HEARTBEAT_MS} ms`);
  }
}

async function command(scene: Scene, name: string, options: Json[] = []): Promise<Json> {
  const commands = await scene.harness.api("GET", `/guilds/${scene.guildId}/commands`, scene.owner);
  const found = (commands.body as Json[]).find((entry) => entry.name === name && entry.application_id === scene.starter.id);
  assert.ok(found !== undefined, `/${name} registered: ${JSON.stringify(commands.body)}`);
  return scene.harness.interact(scene.account, { type: "command", channel_id: scene.channelId, command_id: found.id, options });
}

async function ticketFlow(scene: Scene): Promise<void> {
  const { harness, watcher } = scene;
  const opened = await command(scene, "ticket");
  const modal = await watcher.next("INTERACTION_MODAL_CREATE", (data) => data.interaction_id === opened.id);
  assert.equal(modal.title, "Nouveau ticket");
  assert.equal(modal.components[0].custom_id, "subject");
  const submitted = await harness.interact(scene.account, { type: "modal_submit", modal_id: modal.id, values: [{ custom_id: "subject", value: "Remboursement" }] });
  const thinking = await watcher.next("MESSAGE_CREATE", (message) => message.app?.interaction?.id === submitted.id);
  assert.equal(thinking.app.interaction.deferred, true);
  const filled = await watcher.next("MESSAGE_UPDATE", (message) => message.id === thinking.id);
  assert.equal(filled.content, "Ticket « Remboursement » enregistré.");
  const whisper = await watcher.next("MESSAGE_CREATE", (message) => message.app?.ephemeral === true && message.app?.interaction?.id === submitted.id);
  assert.equal(whisper.content, "Merci sdk_owner, un modérateur arrive.");
}

async function listenRelay(harness: Harness, account: Account): Promise<{ relay: WebSocket; heard: Uint8Array[] }> {
  const relay = new WebSocket(`${harness.base.replace(/^http/, "ws")}/api/v1/voice/relay`);
  relay.binaryType = "arraybuffer";
  const heard: Uint8Array[] = [];
  relay.addEventListener("message", (event: MessageEvent) => {
    if (event.data instanceof ArrayBuffer) {
      heard.push(new Uint8Array(event.data));
    }
  });
  await new Promise<void>((done, fail) => {
    relay.addEventListener("open", () => done(), { once: true });
    relay.addEventListener("error", () => fail(new Error("relay refused the connection")), { once: true });
  });
  relay.send(JSON.stringify({ op: "hello", token: account.auth.replace(/^Bearer /, "") }));
  return { relay, heard };
}

async function radioFlow(scene: Scene): Promise<void> {
  const { harness } = scene;
  const channels = await harness.api("GET", `/guilds/${scene.guildId}/channels`, scene.owner);
  const voice = (channels.body as Json[]).find((channel) => channel.kind === "voice")?.id as string;
  await harness.ok("POST", "/voice/join", scene.owner, { guild_id: scene.guildId, channel_id: voice });
  const { relay, heard } = await listenRelay(harness, scene.account);
  try {
    await command(scene, "radio", [{ name: "salon", value: voice }]);
    await until("bot audio over the relay", async () => (heard.length >= 5 ? true : null), 20_000);
    const frame = heard[0] as Uint8Array;
    assert.equal(frame[0], 1);
    assert.deepEqual([...frame.slice(18)], [0xf8, 0xff, 0xfe]);
    const sender = new DataView(frame.buffer, frame.byteOffset + 2, 8).getBigUint64(0);
    assert.equal(sender.toString(), scene.starter.botId);
  } finally {
    relay.close();
    await harness.api("POST", "/voice/leave", scene.owner, {});
  }
}

async function exercise(scene: Scene, flavour: string, commandLine: string, args: string[]): Promise<void> {
  const { harness, watcher } = scene;
  let bot: ChildProcess | null = null;
  try {
    const started = await online(scene, scene.starter, flavour, commandLine, args);
    bot = started.bot;
    const reply = await runPing(scene, started.ping);
    const embed = reply.app.embeds[0] as Json;
    assert.equal(embed.title, "Pong !");
    assert.match(embed.description as string, /Latence de l'aller-retour : \d+ ms/);
    assert.equal(embed.color, 0x5865f2);
    assert.equal(embed.footer.text, `rcord-bot · starter ${flavour}`);
    assert.deepEqual(
      (embed.fields as Json[]).map((field) => [field.name, field.inline]),
      [
        ["Demandé par", true],
        ["Essai", true],
      ],
    );
    const buttons = reply.app.components[0].components as Json[];
    assert.deepEqual(buttons[0], { type: "button", style: "primary", label: "Relancer", custom_id: "ping:again:2" });
    assert.equal(buttons[1]?.custom_id, "ping:thanks");
    await press(scene, reply.id as string, "ping:again:2");
    const updated = await watcher.next("MESSAGE_UPDATE", (message) => message.id === reply.id);
    assert.equal(updated.edited, true);
    assert.equal(updated.app.embeds[0].fields[1].value, "2");
    assert.equal(updated.app.components[0].components[0].custom_id, "ping:again:3");
    const thanked = await press(scene, reply.id as string, "ping:thanks");
    const whisper = await watcher.next("MESSAGE_CREATE", (message) => message.app?.interaction?.id === thanked.id);
    assert.equal(whisper.app.ephemeral, true);
    assert.equal(whisper.content, "Avec plaisir, sdk_owner !");
    await ticketFlow(scene);
    await radioFlow(scene);
    steady(scene, flavour);
  } catch (error) {
    console.error(harness.output.join(""));
    throw error;
  } finally {
    if (bot !== null) {
      await harness.stopChild(bot);
    }
    await sleep(500);
  }
}

async function exerciseQuickstart(scene: Scene, flavour: string, commandLine: string, args: string[], env: Record<string, string>): Promise<void> {
  const { harness, watcher } = scene;
  let bot: ChildProcess | null = null;
  try {
    const started = await online(scene, scene.quickstart, flavour, commandLine, args, env);
    bot = started.bot;
    const reply = await runPing(scene, started.ping);
    assert.deepEqual(
      { title: reply.app.embeds[0].title, description: reply.app.embeds[0].description, color: reply.app.embeds[0].color },
      { title: "Pong !", description: "Le robot répond.", color: 0x5865f2 },
    );
    assert.deepEqual(reply.app.components[0].components[0], { type: "button", style: "primary", label: "Relancer", custom_id: "ping:again" });
    const pressed = await press(scene, reply.id as string, "ping:again");
    const whisper = await watcher.next("MESSAGE_CREATE", (message) => message.app?.interaction?.id === pressed.id);
    assert.equal(whisper.app.ephemeral, true);
    assert.equal(whisper.content, "Encore là, sdk_owner !");
    steady(scene, flavour);
  } catch (error) {
    console.error(harness.output.join(""));
    throw error;
  } finally {
    if (bot !== null) {
      await harness.stopChild(bot);
    }
    await sleep(500);
  }
}

type Cast = { owner: Account; alice: Account; mallory: Account; target: Account };

async function sweep(harness: Harness, cast: Cast): Promise<void> {
  const { owner, alice, target } = cast;
  const guild = await harness.guild(owner, "Balayage");
  await harness.join(owner, guild.id, alice);
  await harness.join(owner, guild.id, target);
  const app = await harness.application(owner, guild.id, "Balayage", SWEEP_PERMISSIONS, COMMUNITY_INTENTS);
  await harness.ok("PATCH", `/guilds/${guild.id}/roles/${app.roleId}`, owner.auth, { position: 10 });
  let limited = 0;
  const bot = new RcordBot({
    token: app.token,
    baseUrl: harness.base,
    intents: COMMUNITY_INTENTS,
    logger: silentLogger,
    rest: { onRateLimit: () => (limited += 1) },
  });
  const called = new Set<string>();
  const api = new Proxy(bot.api, {
    get(target: RcordApi, property: string | symbol): unknown {
      const value: unknown = Reflect.get(target, property);
      if (typeof value === "function" && typeof property === "string") {
        called.add(property);
        return (value as (...args: unknown[]) => unknown).bind(target);
      }
      return value;
    },
  });
  try {
    await bot.start();
    assert.equal(bot.cache.getGuild(guild.id)?.name, "Balayage");
    assert.equal(bot.cache.getChannel(guild.text)?.kind, "text");
    assert.equal(bot.cache.tracksMembers, true);
    assert.equal((await api.me()).id, app.botId);
    assert.ok((await api.guilds()).some((entry) => entry.id === guild.id));
    assert.equal((await api.guild(guild.id)).owner_id, owner.id);
    assert.ok((await api.members(guild.id)).some((member) => member.id === alice.id));
    assert.deepEqual((await api.member(guild.id, alice.id)).role_ids, []);
    assert.ok((await api.memberRoles(guild.id)).some((entry) => entry.user_id === app.botId && entry.role_ids.includes(app.roleId)));
    assert.ok((await api.channels(guild.id)).length >= 2);
    assert.ok((await api.roles(guild.id)).some((entry) => entry.id === app.roleId));
    assert.equal((await api.channel(guild.text)).id, guild.text);
    assert.equal(((await api.channelPermissions(guild.text)).permissions & Permissions.MANAGE_CHANNELS) !== 0, true);
    assert.ok(Array.isArray(await api.overwrites(guild.text)));
    const createdCategory = bot.waitFor("CHANNEL_CREATE", (channel) => channel.name === "balayage");
    const category = await api.createChannel(guild.id, { name: "balayage", kind: "category" });
    await createdCategory;
    assert.equal(bot.cache.getChannel(category.id)?.kind, "category");
    const room = await api.createChannel(guild.id, { name: "salle", kind: "text", parent_id: category.id });
    assert.equal((await api.editChannel(room.id, { topic: "Banc du SDK", slowmode_secs: 0 })).topic, "Banc du SDK");
    assert.equal((await api.setOverwrite(room.id, alice.id, { target_kind: "member", allow: Permissions.VIEW_CHANNEL })).target_id, alice.id);
    assert.ok((await api.guildOverwrites(guild.id)).some((entry) => entry.channel_id === room.id));
    await api.deleteOverwrite(room.id, alice.id);
    await api.setOverwrite(room.id, alice.id, { target_kind: "member", allow: Permissions.VIEW_CHANNEL });
    assert.ok(Array.isArray(await api.syncPermissions(room.id)));
    const posted = await api.sendMessage(room.id, {
      content: "Balayage des routes",
      embeds: [new EmbedBuilder().setTitle("Balayage").setColor(0x123456).toJSON()],
      components: [new ActionRowBuilder(ButtonBuilder.primary("sweep:a", "A")).toJSON(), new ActionRowBuilder(new SelectMenuBuilder("sweep:m").addOption({ label: "Un", value: "1" })).toJSON()],
    });
    assert.equal(posted.app?.embeds?.[0]?.title, "Balayage");
    assert.equal((await api.message(room.id, posted.id)).content, "Balayage des routes");
    assert.equal((await api.editMessage(room.id, posted.id, { content: "Balayage modifié", components: [] })).content, "Balayage modifié");
    await api.typing(room.id);
    assert.ok((await api.react(room.id, posted.id, "👍")).some((reaction) => reaction.emoji === "👍"));
    assert.equal((await api.reactionUsers(room.id, posted.id, "👍")).users[0]?.id, app.botId);
    assert.equal((await api.reactions(room.id, posted.id)).length, 1);
    await api.unreact(room.id, posted.id, "👍");
    await api.react(room.id, posted.id, "🎉");
    assert.deepEqual(await api.clearReactions(room.id, posted.id), []);
    await api.pin(room.id, posted.id);
    assert.ok((await api.pins(room.id)).some((message) => message.id === posted.id));
    await api.unpin(room.id, posted.id);
    const thread = await api.createThread(room.id, posted.id, "Fil du balayage");
    assert.ok((await api.threads(room.id)).some((entry) => entry.id === thread.id));
    assert.equal((await api.thread(thread.id)).name, "Fil du balayage");
    assert.equal((await api.editThread(thread.id, { name: "Fil renommé" })).name, "Fil renommé");
    await api.sendThreadMessage(thread.id, { content: "Dans le fil" });
    assert.ok((await api.threadMessages(thread.id)).some((message) => message.content === "Dans le fil"));
    const first = await api.sendMessage(room.id, { content: "premier" });
    const second = await api.sendMessage(room.id, { content: "second" });
    const third = await api.sendMessage(room.id, { content: "troisième" });
    assert.ok((await api.messages(room.id, { limit: 5 })).some((message) => message.id === third.id));
    await api.deleteMessage(room.id, third.id);
    assert.deepEqual((await api.bulkDelete(room.id, [first.id, second.id])).ids.sort(), [first.id, second.id].sort());
    const createdRole = bot.waitFor("GUILD_ROLE_CREATE", (role) => role.name === "Balayeur");
    const role = await api.createRole(guild.id, { name: "Balayeur", permissions: 0, position: 2, color: 0x00ff00 });
    await createdRole;
    assert.equal(bot.cache.getRole(role.id)?.name, "Balayeur");
    assert.equal((await api.editRole(guild.id, role.id, { name: "Balayeuse" })).name, "Balayeuse");
    await bot.cache.member(guild.id, alice.id);
    const hits = bot.cache.stats.hits;
    await bot.cache.member(guild.id, alice.id);
    assert.equal(bot.cache.stats.hits, hits + 1);
    const memberUpdated = bot.waitFor("GUILD_MEMBER_UPDATE", (update) => update.user_id === alice.id && update.role_ids.includes(role.id));
    await api.addRole(guild.id, alice.id, role.id);
    await memberUpdated;
    assert.ok(bot.cache.getMember(guild.id, alice.id)?.role_ids.includes(role.id));
    await api.removeRole(guild.id, alice.id, role.id);
    await api.deleteRole(guild.id, role.id);
    assert.equal((await api.setNickname(guild.id, alice.id, "Alice la balayeuse")).nick, "Alice la balayeuse");
    const silenced = await api.timeout(guild.id, target.id, 60, "balayage");
    assert.ok((silenced.communication_disabled_until ?? 0) > 0);
    assert.ok((await api.timeouts(guild.id)).some((entry) => entry.user_id === target.id));
    const lifted = await api.editMember(guild.id, target.id, { communicationDisabledUntil: null });
    assert.equal(lifted.communication_disabled_until, undefined);
    await harness.ok("POST", "/voice/join", alice.auth, { guild_id: guild.id, channel_id: guild.voice });
    assert.equal((await api.moderateVoice(guild.id, alice.id, { server_mute: true })).server_mute, true);
    await harness.ok("POST", "/voice/leave", alice.auth, {});
    assert.ok((await api.auditLogs(guild.id, { limit: 10 })).entries.length > 0);
    const hook = await api.createWebhook(guild.id, { channelId: room.id, name: "Crochet" });
    assert.ok((await api.webhooks(guild.id)).some((entry) => entry.id === hook.id));
    assert.equal((await api.executeWebhook(hook.id, hook.token ?? "", { content: "Par le crochet" })).content, "Par le crochet");
    await api.deleteWebhook(hook.id);
    const invite = await api.createInvite(guild.id, { maxUses: 5, ttlSecs: 3_600 });
    assert.ok((await api.invites(guild.id)).some((entry) => entry.code === invite.code));
    await api.kick(guild.id, target.id, "balayage");
    await harness.ok("POST", `/invites/${invite.code}`, target.auth, {});
    await api.revokeInvite(guild.id, invite.code);
    assert.equal((await api.ban(guild.id, target.id, { reason: "balayage", deleteMessageSeconds: 0 })).user.id, target.id);
    assert.ok((await api.bans(guild.id)).some((ban) => ban.user.id === target.id));
    await api.unban(guild.id, target.id);
    assert.equal((await api.setCommands(app.id, [{ name: "balayage", description: "Balayage" }], guild.id))[0]?.name, "balayage");
    assert.equal((await api.commands(app.id, guild.id))[0]?.name, "balayage");
    const deleted = bot.waitFor("CHANNEL_DELETE", (channel) => channel.id === room.id);
    await api.deleteChannel(room.id);
    await deleted;
    assert.equal(bot.cache.getChannel(room.id), undefined);
    await api.deleteChannel(category.id);
    const gone = bot.waitFor("GUILD_DELETE", (entry) => entry.id === guild.id);
    await api.leaveGuild(guild.id);
    await gone.catch(() => undefined);
    await until("cache forgets the guild", async () => (bot.cache.getGuild(guild.id) === undefined ? true : null), 5_000);
    assert.deepEqual(
      BOT_ROUTES.map((route) => route.helper).filter((helper) => !called.has(helper)),
      [],
    );
    assert.equal(limited, 0, "the REST gate kept the bot under 20 requests per 10 seconds");
  } finally {
    bot.stop();
  }
}

async function cogFlow(harness: Harness, cast: Cast): Promise<void> {
  const { owner } = cast;
  const guild = await harness.guild(owner, "Cogs TypeScript");
  const app = await harness.application(owner, guild.id, "Suivi TS", VIEW_CHANNEL | SEND_MESSAGES, COMMUNITY_INTENTS);
  const arrivals: string[] = [];
  const steps: string[] = [];
  const cog: Cog<RcordBot> = {
    name: "suivi",
    commands: [
      {
        data: { name: "suivi", description: "Parcourt les routes à jeton d'interaction" },
        run: async (interaction: Interaction) => {
          await interaction.defer();
          await interaction.editReply("Étape 1");
          const follow = await interaction.followUp("Suivi");
          await interaction.editFollowUp(follow.id, "Suivi modifié");
          steps.push(follow.id);
          await interaction.deleteFollowUp(follow.id);
          await interaction.deleteReply();
        },
      },
    ],
    events: [listen<RcordBot, "GUILD_MEMBER_ADD">("GUILD_MEMBER_ADD", (member) => void arrivals.push(member.user.id))],
  };
  const bot = new RcordBot({ token: app.token, baseUrl: harness.base, intents: COMMUNITY_INTENTS, logger: silentLogger, syncCommands: true });
  try {
    await bot.addCog(cog);
    await assert.rejects(bot.addCog({ ...cog, name: "copie" }), /already registered/);
    assert.deepEqual(bot.cogs, ["suivi"]);
    await bot.start();
    assert.equal(bot.setPresence({ status: "dnd", activities: [{ kind: "playing", name: "rcord" }], activities_in_guilds: true }), true);
    const presence = await owner.watcher.seek("PRESENCE_UPDATE", (update) => update.user_id === app.botId && update.status === "dnd");
    assert.equal((presence.activities as Json[] | undefined)?.[0]?.name, "rcord");
    const known = await commandsOf(harness, owner.auth, guild.id, app);
    const accepted = await harness.interact(owner, { type: "command", channel_id: guild.text, command_id: known.get("suivi") });
    const placeholder = await owner.watcher.next("MESSAGE_CREATE", (message) => message.app?.interaction?.id === accepted.id && message.app?.interaction?.deferred === true);
    assert.equal((await owner.watcher.next("MESSAGE_UPDATE", (message) => message.id === placeholder.id)).content, "Étape 1");
    const follow = await owner.watcher.next("MESSAGE_CREATE", (message) => message.app?.interaction?.id === accepted.id && message.content === "Suivi");
    assert.equal((await owner.watcher.next("MESSAGE_UPDATE", (message) => message.id === follow.id)).content, "Suivi modifié");
    await owner.watcher.next("MESSAGE_DELETE", (message) => message.id === follow.id);
    await owner.watcher.next("MESSAGE_DELETE", (message) => message.id === placeholder.id);
    assert.deepEqual(steps, [follow.id]);
    await harness.join(owner, guild.id, cast.target);
    await until("cog listener", async () => (arrivals.includes(cast.target.id) ? true : null));
    assert.equal(await bot.removeCog("suivi"), true);
    assert.equal(bot.commands.size, 0);
    await harness.join(owner, guild.id, cast.mallory);
    await owner.watcher.seek("GUILD_MEMBER_ADD", (member) => member.user.id === cast.mallory.id && member.guild_id === guild.id);
    await sleep(500);
    assert.deepEqual(arrivals, [cast.target.id]);
  } finally {
    bot.stop();
  }
}

async function communityFlow(harness: Harness, cast: Cast, flavour: string, commandLine: string, args: string[]): Promise<void> {
  const { mallory } = cast;
  const owner = await harness.register(`chef_${flavour.toLowerCase()}`);
  const alice = await harness.register(`membre_${flavour.toLowerCase()}`);
  const guild = await harness.guild(owner, `Communauté ${flavour}`);
  const welcome = await harness.ok("POST", `/guilds/${guild.id}/channels`, owner.auth, { name: "bienvenue", kind: "text" });
  const staff = await harness.ok("POST", `/guilds/${guild.id}/channels`, owner.auth, { name: "candidatures", kind: "text" });
  await harness.join(owner, guild.id, alice);
  const app = await harness.application(owner, guild.id, `Communauté ${flavour}`, COMMUNITY_PERMISSIONS, COMMUNITY_INTENTS);
  await harness.ok("PATCH", `/guilds/${guild.id}/roles/${app.roleId}`, owner.auth, { position: 10 });
  const announces = await harness.ok("POST", `/guilds/${guild.id}/roles`, owner.auth, { name: "Annonces", permissions: 0 });
  await harness.ok("POST", `/guilds/${guild.id}/roles`, owner.auth, { name: "Événements", permissions: 0 });
  const label = `community-${flavour}`;
  const bot = harness.launch(label, commandLine, args, { RCORD_BOT_TOKEN: app.token, RCORD_URL: harness.base });
  let commands: Promise<Map<string, string>> = Promise.resolve(new Map());
  const ask = (account: Account, name: string, options: Json[] = [], channel = guild.text): Promise<Json> =>
    commands.then((known) => harness.interact(account, { type: "command", channel_id: channel, command_id: known.get(name), options }));
  const click = (account: Account, message: Json, customId: string, values: string[] = []): Promise<Json> =>
    harness.interact(account, { type: "component", channel_id: message.channel_id, message_id: message.id, custom_id: customId, values });
  const reply = async (account: Account, accepted: Json, ephemeral = false): Promise<Json> => {
    const created = await account.watcher.next("MESSAGE_CREATE", (message) => message.app?.interaction?.id === accepted.id && (message.app?.ephemeral === true) === ephemeral);
    if (created.app?.interaction?.deferred !== true) {
      return created;
    }
    const completed = await account.watcher.next("MESSAGE_UPDATE", (message) => message.id === created.id, 20_000);
    return { ...created, ...completed, channel_id: created.channel_id };
  };
  try {
    await until(`${label} online`, async () => (lines(harness, label).includes("prêt") ? true : null), 40_000);
    commands = commandsOf(harness, owner.auth, guild.id, app);
    assert.deepEqual([...(await commands).keys()].sort(), ["mod", "ping", "radio", "roles", "serveur", "ticket"]);
    const pong = await reply(alice, await ask(alice, "ping"));
    assert.equal(pong.app.embeds[0].title, "Pong !");
    assert.match(pong.app.embeds[0].description as string, /Aller-retour : \d+ ms · gateway : (\d+|\?) ms/);
    assert.deepEqual(pong.app.components[0].components[0], { type: "button", style: "primary", label: "Relancer", custom_id: "ping:again:2" });
    await click(alice, pong, "ping:again:2");
    const again = await alice.watcher.next("MESSAGE_UPDATE", (message) => message.id === pong.id);
    assert.equal(again.app.embeds[0].fields[1].value, "2");
    const server = await reply(owner, await ask(owner, "serveur"));
    assert.equal(server.app.embeds[0].title, `Communauté ${flavour}`);
    assert.ok(Number(server.app.embeds[0].fields[0].value) >= 4);
    const cooled = await reply(owner, await ask(owner, "serveur"), true);
    assert.match(cooled.content as string, /Patientez encore \d s/);
    await harness.join(owner, guild.id, mallory);
    const greeted = await owner.watcher.next("MESSAGE_CREATE", (message) => message.channel_id === welcome.id && message.author_id === app.botId);
    assert.equal(greeted.app.embeds[0].title, "Bienvenue !");
    assert.match(greeted.app.embeds[0].description as string, new RegExp(`<@${mallory.id}>`));
    const panel = await reply(owner, await ask(owner, "ticket", [{ name: "panneau", options: [] }]));
    assert.deepEqual(
      (panel.app.components[0].components as Json[]).map((button) => button.custom_id),
      ["ticket:open", "ticket:apply"],
    );
    const opening = await click(alice, panel, "ticket:open");
    const form = await alice.watcher.next("INTERACTION_MODAL_CREATE", (modal) => modal.interaction_id === opening.id);
    assert.equal(form.custom_id, "ticket:form");
    assert.deepEqual(
      (form.components as Json[]).map((input) => [input.custom_id, input.style, input.required]),
      [
        ["subject", "short", true],
        ["details", "paragraph", false],
      ],
    );
    const submitted = await harness.interact(alice, { type: "modal_submit", modal_id: form.id, values: [{ custom_id: "subject", value: "Remboursement" }, { custom_id: "details", value: "Commande 42" }] });
    const ticketChannel = await owner.watcher.next("CHANNEL_CREATE", (channel) => channel.guild_id === guild.id && String(channel.name).startsWith("ticket-"));
    const ticketMessage = await owner.watcher.next("MESSAGE_CREATE", (message) => message.channel_id === ticketChannel.id, 20_000);
    assert.equal(ticketMessage.app.embeds[0].title, "Ticket : Remboursement");
    assert.equal(ticketMessage.app.embeds[0].description, "Commande 42");
    assert.equal(ticketMessage.app.components[0].components[0].custom_id, `ticket:close:${ticketChannel.id}`);
    const confirmed = await alice.watcher.next("MESSAGE_UPDATE", (message) => message.app?.interaction?.id === submitted.id);
    assert.equal(confirmed.content, `Ticket ouvert : <#${ticketChannel.id}>`);
    const overwrites = (await harness.ok("GET", `/channels/${ticketChannel.id}/overwrites`, owner.auth)) as Json[];
    assert.deepEqual(
      overwrites.map((entry) => [entry.target_id, entry.target_kind, entry.allow, entry.deny]).sort(),
      [
        [app.botId, "member", VIEW_CHANNEL | SEND_MESSAGES, 0],
        [alice.id, "member", VIEW_CHANNEL | SEND_MESSAGES, 0],
        [guild.id, "role", 0, VIEW_CHANNEL],
      ].sort(),
    );
    assert.notEqual((await harness.api("GET", `/channels/${ticketChannel.id}`, mallory.auth)).status, 200);
    await click(alice, ticketMessage, `ticket:close:${ticketChannel.id}`);
    await owner.watcher.next("CHANNEL_DELETE", (channel) => channel.id === ticketChannel.id);
    const applying = await click(alice, panel, "ticket:apply");
    const application = await alice.watcher.next("INTERACTION_MODAL_CREATE", (modal) => modal.interaction_id === applying.id);
    assert.equal(application.custom_id, "ticket:application");
    const applied = await harness.interact(alice, {
      type: "modal_submit",
      modal_id: application.id,
      values: [
        { custom_id: "pseudo", value: "Alice" },
        { custom_id: "age", value: "27" },
        { custom_id: "motivation", value: "Je modère déjà deux serveurs." },
      ],
    });
    const filed = await owner.watcher.next("MESSAGE_CREATE", (message) => message.channel_id === staff.id && message.author_id === app.botId);
    assert.equal(filed.app.embeds[0].title, "Candidature de Alice");
    const thanked = await reply(alice, applied, true);
    assert.equal(thanked.content, "Candidature envoyée, merci !");
    const menu = await reply(alice, await ask(alice, "roles"), true);
    const options = menu.app.components[0].components[0].options as Json[];
    assert.deepEqual(options.map((option) => option.label).sort(), ["Annonces", "Événements"]);
    await click(alice, menu, "roles:pick", [announces.id as string]);
    await owner.watcher.next("GUILD_MEMBER_UPDATE", (update) => update.user_id === alice.id && (update.role_ids as string[]).includes(announces.id as string));
    const denied = await reply(alice, await ask(alice, "mod", [{ name: "avertir", options: [{ name: "membre", value: mallory.id }, { name: "raison", value: "Spam" }] }]));
    assert.equal(denied.content, "Vous n'avez pas la permission nécessaire pour cette commande.");
    const warned = await reply(owner, await ask(owner, "mod", [{ name: "avertir", options: [{ name: "membre", value: mallory.id }, { name: "raison", value: "Spam" }] }]));
    assert.equal(warned.app.embeds[0].title, "Avertissement");
    assert.deepEqual(
      (warned.app.embeds[0].fields as Json[]).map((field) => [field.name, field.value]),
      [
        ["Raison", "Spam"],
        ["Total", "1"],
      ],
    );
    const excluded = await reply(owner, await ask(owner, "mod", [{ name: "exclure", options: [{ name: "membre", value: mallory.id }, { name: "duree", value: 600 }] }]));
    assert.equal(excluded.content, `<@${mallory.id}> est exclu pour 10 min.`);
    const muted = await owner.watcher.seek("GUILD_MEMBER_UPDATE", (update) => update.user_id === mallory.id && typeof update.communication_disabled_until === "number");
    assert.ok((muted.communication_disabled_until as number) > Date.now() / 1000);
    const purging = await ask(owner, "mod", [{ name: "purge", options: [{ name: "nombre", value: 3 }] }]);
    const purged = await reply(owner, purging, true);
    assert.equal(purged.content, "3 message(s) supprimé(s).");
    const bulk = await owner.watcher.seek("MESSAGE_DELETE_BULK", (event) => event.channel_id === guild.text);
    assert.equal((bulk.ids as string[]).length, 3);
    await ask(owner, "mod", [{ name: "expulser", options: [{ name: "membre", value: mallory.id }] }]);
    await owner.watcher.next("GUILD_MEMBER_REMOVE", (event) => event.user_id === mallory.id && event.guild_id === guild.id);
    const known = await commands;
    const suggestions = await harness.api("POST", "/interactions", owner.auth, {
      type: "autocomplete",
      channel_id: guild.text,
      command_id: known.get("radio"),
      options: [{ name: "jouer", options: [{ name: "salon", value: guild.voice }, { name: "piste", value: "mél" }] }],
      focused: "piste",
    });
    assert.equal(suggestions.status, 200, JSON.stringify(suggestions.body));
    assert.deepEqual(suggestions.body.choices, [{ name: "Mélodie (fichier Ogg Opus)", value: "melodie" }]);
    await harness.ok("POST", "/voice/join", owner.auth, { guild_id: guild.id, channel_id: guild.voice });
    const { relay, heard } = await listenRelay(harness, owner);
    try {
      const playing = await ask(owner, "radio", [{ name: "jouer", options: [{ name: "salon", value: guild.voice }, { name: "piste", value: "melodie" }] }]);
      const finished = await owner.watcher.next("MESSAGE_CREATE", (message) => message.app?.interaction?.id === playing.id && String(message.content).startsWith("Piste terminée"), 30_000);
      assert.match(finished.content as string, /^Piste terminée : 101 trame\(s\) envoyée\(s\), \d+ auditeur\(s\)\.$/);
      await until("melody over the relay", async () => (heard.length >= 95 ? true : null), 10_000);
      assert.equal(followsMelody(heard), heard.length, "the relay delivered the melody packets in order, byte for byte");
      const sender = new DataView((heard[0] as Uint8Array).buffer, 2, 8).getBigUint64(0);
      assert.equal(sender.toString(), app.botId);
      const leaving = await reply(owner, await ask(owner, "radio", [{ name: "quitter", options: [] }]), true);
      assert.equal(leaving.content, "Le robot quitte le salon vocal.");
      await owner.watcher.seek("VOICE_STATE_UPDATE", (state) => state.user_id === app.botId && state.channel_id === null);
    } finally {
      relay.close();
      await harness.api("POST", "/voice/leave", owner.auth, {});
    }
    assert.doesNotMatch(lines(harness, label), /Traceback|failed:|Error:/);
  } catch (error) {
    console.error(harness.output.join(""));
    throw error;
  } finally {
    await harness.stopChild(bot);
    await sleep(500);
  }
}

async function snippetFlow(harness: Harness, owner: Account, guild: Guild, topic: SnippetTopic, language: DocLanguage, app: App): Promise<void> {
  const label = `snippet-${topic}-${language}`;
  const folder = join(harness.dataDir, label);
  mkdirSync(folder, { recursive: true });
  copyFileSync(melodyFile, join(folder, "musique.opus"));
  const source = snippet(topic, language, harness.base);
  let bot: ChildProcess;
  if (language === "ts") {
    const entry = pathToFileURL(join(sdkRoot, "dist", "index.js")).href;
    const file = join(folder, "bot.ts");
    writeFileSync(file, source.replaceAll('from "rcord-bot"', `from "${entry}"`));
    bot = harness.launch(label, process.execPath, [file], { RCORD_BOT_TOKEN: app.token, RCORD_URL: harness.base }, folder);
  } else {
    const file = join(folder, "bot.py");
    writeFileSync(file, source);
    bot = harness.launch(label, python, ["-B", file], { RCORD_BOT_TOKEN: app.token, RCORD_URL: harness.base, PYTHONPATH: join(repoRoot, "sdk", "python") }, folder);
  }
  const ask = async (name: string, options: Json[] = []): Promise<Json> => {
    const known = await commandsOf(harness, owner.auth, guild.id, app);
    return harness.interact(owner, { type: "command", channel_id: guild.text, command_id: known.get(name), options });
  };
  const answer = (accepted: Json, ephemeral = false): Promise<Json> =>
    owner.watcher.next("MESSAGE_CREATE", (message) => message.app?.interaction?.id === accepted.id && (message.app?.ephemeral === true) === ephemeral);
  const click = (message: Json, customId: string, values: string[] = []): Promise<Json> =>
    harness.interact(owner, { type: "component", channel_id: guild.text, message_id: message.id, custom_id: customId, values });
  try {
    await until(`${label} online`, async () => (lines(harness, label).includes("prêt") ? true : null), 30_000);
    await sleep(IDLE_MS);
    if (topic === "builders") {
      const posted = await answer(await ask("annonce", [{ name: "titre", value: "Soirée jeux" }, { name: "couleur", value: "vert" }]));
      assert.equal(posted.app.embeds[0].title, "Soirée jeux");
      assert.equal(posted.app.embeds[0].color, 0x57f287);
      assert.deepEqual(posted.app.embeds[0].fields[0], { name: "Auteur", value: owner.name, inline: true });
      assert.equal(posted.app.components[0].components[1].url, "https://example.org/programme");
      assert.equal(posted.app.components[1].components[0].type, "select");
      assert.equal((await answer(await click(posted, "annonce:oui"), true)).content, "Inscription notée !");
      assert.equal((await answer(await click(posted, "annonce:creneau", ["soir"]), true)).content, "Créneau choisi : soir");
    } else if (topic === "modal") {
      const opened = await ask("candidature");
      const form = await owner.watcher.next("INTERACTION_MODAL_CREATE", (modal) => modal.interaction_id === opened.id);
      assert.equal(form.title, "Candidature");
      assert.equal(form.components[1].placeholder, "Pourquoi nous rejoindre ?");
      const submitted = await harness.interact(owner, {
        type: "modal_submit",
        modal_id: form.id,
        values: [
          { custom_id: "pseudo", value: "Alice" },
          { custom_id: "motivation", value: "Passionnée de modération" },
        ],
      });
      const completed = await owner.watcher.next("MESSAGE_UPDATE", (message) => message.app?.interaction?.id === submitted.id);
      assert.equal(completed.content, "Merci, votre candidature est enregistrée.");
      assert.equal(completed.app.embeds[0].title, "Candidature de Alice");
      assert.equal(completed.app.embeds[0].description, "Passionnée de modération");
    } else if (topic === "cogs") {
      const shown = await answer(await ask("compteur"));
      assert.equal(shown.content, "Compteur : 0");
      await click(shown, "compteur:plus");
      assert.equal((await owner.watcher.next("MESSAGE_UPDATE", (message) => message.id === shown.id)).content, "Compteur : 1");
      assert.match((await answer(await ask("compteur"), true)).content as string, /Patientez encore/);
    } else {
      await harness.ok("POST", "/voice/join", owner.auth, { guild_id: guild.id, channel_id: guild.voice });
      const { relay, heard } = await listenRelay(harness, owner);
      try {
        const playing = await ask("musique", [{ name: "salon", value: guild.voice }]);
        const done = await owner.watcher.next("MESSAGE_CREATE", (message) => message.app?.interaction?.id === playing.id && String(message.content).endsWith("trames envoyées."), 30_000);
        assert.equal(done.content, "101 trames envoyées.");
        assert.ok(heard.length >= 95, `${heard.length} frames heard`);
        assert.equal(followsMelody(heard), heard.length);
        await until("voice closed", async () => (lines(harness, label).includes("voix fermée : left") ? true : null), 10_000);
      } finally {
        relay.close();
        await harness.api("POST", "/voice/leave", owner.auth, {});
      }
    }
  } catch (error) {
    console.error(harness.output.join(""));
    throw error;
  } finally {
    await harness.stopChild(bot);
    await sleep(500);
  }
}

async function sfuFlow(harness: Harness): Promise<void> {
  const owner = await harness.register("sfu_owner");
  const guild = await harness.guild(owner, "Scène SFU");
  const second = await harness.ok("POST", `/guilds/${guild.id}/channels`, owner.auth, { name: "Scène 2", kind: "voice" });
  const app = await harness.application(owner, guild.id, "Radio SFU", Permissions.VIEW_CHANNEL | Permissions.SEND_MESSAGES | Permissions.CONNECT | Permissions.SPEAK, Intents.GUILDS | Intents.GUILD_VOICE_STATES);
  const sockets: WebSocket[] = [];
  const bot = new RcordBot({
    token: app.token,
    baseUrl: harness.base,
    intents: Intents.GUILDS | Intents.GUILD_VOICE_STATES,
    logger: silentLogger,
    backoff: { baseMs: 200, maxMs: 400 },
    createSocket: (url) => {
      const socket = new WebSocket(url);
      sockets.push(socket);
      return socket;
    },
  });
  const injected = async (channelId: string): Promise<Json | null> => {
    const status = await harness.sfuStatus();
    assert.equal(status.op, "STATUS");
    const found = (status.participants as Json[]).find((entry) => entry.user_id === app.botId && entry.injected === true && entry.channel_id === channelId);
    return found ?? null;
  };
  try {
    await bot.start();
    const connection: VoiceConnection = await bot.joinVoice(guild.id, guild.voice);
    assert.equal(connection.mode, "sfu");
    const events: string[] = [];
    connection.on("move", (move) => events.push(`move:${move.to}`));
    connection.on("reconnecting", () => events.push("reconnecting"));
    connection.on("disconnect", (info) => events.push(`disconnect:${info.reason}`));
    const playing = connection.play(oggOpusPackets(readFileSync(melodyFile)));
    const feed = await until("injected bot feed", async () => {
      const entry = await injected(guild.voice);
      return entry !== null && (entry.frames_in as number) > 0 ? entry : null;
    }, 10_000);
    assert.equal(feed.injected, true);
    const played = await playing;
    assert.equal(played.sent, melody.length);
    assert.equal(connection.setMute(true), true);
    await owner.watcher.seek("VOICE_STATE_UPDATE", (state) => state.user_id === app.botId && state.self_mute === true);
    assert.equal(connection.setMute(false), true);
    await owner.watcher.seek("VOICE_STATE_UPDATE", (state) => state.user_id === app.botId && state.self_mute === false && state.channel_id === guild.voice);
    await harness.ok("PATCH", `/guilds/${guild.id}/voice-states/${app.botId}`, owner.auth, { channel_id: second.id });
    await until("bot follows the move", async () => (connection.channelId === second.id && connection.ready ? true : null), 10_000);
    assert.equal(connection.mode, "sfu");
    const moved = connection.play(silence(500));
    await until("feed in the second channel", () => injected(second.id as string), 10_000);
    connection.stop();
    assert.equal((await moved).aborted, true);
    const before = sockets.length;
    sockets.at(-1)?.close(4000, "test drop");
    await until("gateway resumed", async () => (sockets.length > before && bot.connected ? true : null), 10_000);
    await until("voice rejoined after the gateway drop", async () => (connection.ready ? true : null), 15_000);
    assert.equal(connection.channelId, second.id);
    const resumed = connection.play(silence(500));
    await until("feed back after the drop", () => injected(second.id as string), 10_000);
    connection.stop();
    const replayed = await resumed;
    assert.ok(replayed.sent > 0 && replayed.dropped === 0, JSON.stringify(replayed));
    await connection.move(guild.voice);
    assert.equal(connection.channelId, guild.voice);
    const back = connection.play(silence(500));
    await until("feed back in the first channel", () => injected(guild.voice), 10_000);
    connection.stop();
    await back;
    await harness.ok("PATCH", `/guilds/${guild.id}/voice-states/${app.botId}`, owner.auth, { disconnect: true });
    await until("removal noticed", async () => (connection.status === "disconnected" ? true : null), 10_000);
    assert.ok(events.includes(`move:${second.id as string}`));
    assert.equal(events.at(-1), "disconnect:removed");
    await until("feed closed", async () => ((await injected(guild.voice)) === null ? true : null), 10_000);
    assert.equal(bot.voiceConnection(guild.id), null);
  } catch (error) {
    console.error(harness.output.join(""));
    console.error(`rcord-voice status: ${JSON.stringify(await harness.sfuStatus().catch((failure: unknown) => String(failure)))}`);
    throw error;
  } finally {
    bot.stop();
  }
}

test("the SDKs drive a real rcord-server: starters, quickstarts, route sweep, community bots and documented snippets", { timeout: 1_200_000 }, async (context) => {
  const harness = new Harness("p2p", false);
  try {
    await harness.start();
    await build(harness);
    const scene = await prepare(harness);
    await context.test("TypeScript starter bot", skipped("TypeScript starter bot"), async () => {
      await exercise(scene, "TypeScript", process.execPath, [join(sdkRoot, "examples", "starter-bot.ts")]);
    });
    await context.test("Python starter bot", skipped("Python starter bot"), async () => {
      await sleep(10_000);
      await exercise(scene, "Python", python, ["-B", join(repoRoot, "sdk", "python", "examples", "starter_bot.py")]);
    });
    await context.test("documented TypeScript quickstart, built package", skipped("documented TypeScript quickstart"), async () => {
      const file = join(harness.dataDir, "quickstart-bot.ts");
      const entry = pathToFileURL(join(sdkRoot, "dist", "index.js")).href;
      writeFileSync(file, quickstart("ts", harness.base).replace('from "rcord-bot"', `from "${entry}"`));
      await exerciseQuickstart(scene, "QuickstartTS", process.execPath, [file], {});
    });
    await context.test("documented Python quickstart", skipped("documented Python quickstart"), async () => {
      const file = join(harness.dataDir, "quickstart_bot.py");
      writeFileSync(file, quickstart("python", harness.base));
      await exerciseQuickstart(scene, "QuickstartPython", python, ["-B", file], { PYTHONPATH: join(repoRoot, "sdk", "python") });
    });
    const cast: Cast = {
      owner: scene.account,
      alice: await harness.register("alice"),
      mallory: await harness.register("mallory"),
      target: await harness.register("cible"),
    };
    await context.test("every bot route through RcordApi, with the cache and the REST gate", skipped("route sweep"), async () => {
      await sweep(harness, cast);
    });
    await context.test("an in-process cog: interaction token routes, presence, listeners removed with the cog", skipped("in-process cog"), async () => {
      await cogFlow(harness, cast);
    });
    await context.test("TypeScript community bot: cogs, tickets, modals, role menu, moderation and radio", skipped("TypeScript community"), async () => {
      await communityFlow(harness, cast, "TS", process.execPath, [join(sdkRoot, "examples", "community-bot.ts")]);
    });
    await context.test("Python community bot: cogs, tickets, modals, role menu, moderation and radio", skipped("Python community"), async () => {
      await communityFlow(harness, cast, "Python", python, ["-B", join(repoRoot, "sdk", "python", "examples", "community_bot.py")]);
    });
    await context.test("documented SDK snippets run as written", skipped("documented snippets"), async () => {
      const writer = await harness.register("docs_owner");
      const guild = await harness.guild(writer, "Documentation");
      for (const language of ["ts", "python"] as const) {
        for (const topic of SNIPPET_TOPICS) {
          const app = await harness.application(writer, guild.id, `Doc ${topic.id} ${language}`, VIEW_CHANNEL | SEND_MESSAGES | Permissions.CONNECT | Permissions.SPEAK);
          await snippetFlow(harness, writer, guild, topic.id, language, app);
        }
      }
    });
  } catch (error) {
    console.error(harness.output.join(""));
    throw error;
  } finally {
    await harness.stop();
    rmSync(join(sdkRoot, "dist"), { recursive: true, force: true });
  }
});

test("a TypeScript bot streams through rcord-voice, follows a move, survives a gateway drop and stops when disconnected", { timeout: 300_000 }, async () => {
  const harness = new Harness("sfu", true);
  try {
    await harness.start();
    await sfuFlow(harness);
  } finally {
    await harness.stop();
  }
});
