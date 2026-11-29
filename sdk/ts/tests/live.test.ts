import assert from "node:assert/strict";
import { spawn } from "node:child_process";
import type { ChildProcess } from "node:child_process";
import { randomBytes } from "node:crypto";
import { mkdirSync, rmSync, writeFileSync } from "node:fs";
import { createServer } from "node:net";
import { dirname, join, resolve } from "node:path";
import test from "node:test";
import { fileURLToPath, pathToFileURL } from "node:url";
import { quickstart } from "../../../apps/desktop/ui/src/lib/devDocs.ts";

type Json = Record<string, any>;

const here = dirname(fileURLToPath(import.meta.url));
const sdkRoot = resolve(here, "..");
const repoRoot = resolve(sdkRoot, "..", "..");
const suffix = process.platform === "win32" ? ".exe" : "";
const serverBin = process.env.RCORD_SERVER_BIN ?? join(repoRoot, "target", "debug", `rcord-server${suffix}`);
const python = process.env.RCORD_PYTHON ?? (process.platform === "win32" ? "python" : "python3");
const VIEW_CHANNEL = 1 << 0;
const SEND_MESSAGES = 1 << 1;
const HEARTBEAT_MS = 1_000;
const IDLE_MS = 3_500;
const RECONNECT_TRACES = [/gateway closed/i, /heartbeat not acknowledged/i, /reconnect/i, /unreachable/i];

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

  async next(event: string, check: (data: Json) => boolean, timeoutMs = 15_000): Promise<Json> {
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
}

class Harness {
  base = "";
  readonly dataDir = join(repoRoot, "target", `sdk-live-${process.pid}`);
  readonly children: ChildProcess[] = [];
  readonly watchers: Watcher[] = [];
  readonly output: string[] = [];

  async start(): Promise<void> {
    rmSync(this.dataDir, { recursive: true, force: true });
    mkdirSync(join(this.dataDir, "attachments"), { recursive: true });
    const port = await freePort();
    this.base = `http://127.0.0.1:${port}`;
    const database = `sqlite://${this.dataDir.replace(/\\/g, "/")}/rcord.db?mode=rwc`;
    this.launch("server", serverBin, [], {
      DATABASE_URL: database,
      RCORD_DATA_DIR: this.dataDir,
      RCORD_ATTACHMENT_DIR: join(this.dataDir, "attachments"),
      RCORD_HTTP_BIND: `127.0.0.1:${port}`,
      RCORD_PUBLIC_HOST: "127.0.0.1",
      RCORD_VOICE_TOKEN_SECRET: randomBytes(32).toString("hex"),
      RCORD_GATEWAY_HEARTBEAT_MS: String(HEARTBEAT_MS),
      RUST_LOG: "warn",
    });
    await until("rcord-server /health", async () => {
      const response = await fetch(`${this.base}/health`);
      return response.ok ? true : null;
    });
  }

  launch(label: string, command: string, args: string[], env: Record<string, string>): ChildProcess {
    const child = spawn(command, args, {
      cwd: label === "server" ? this.dataDir : repoRoot,
      env: { ...process.env, PYTHONUTF8: "1", PYTHONDONTWRITEBYTECODE: "1", PYTHONUNBUFFERED: "1", ...env },
      stdio: ["ignore", "pipe", "pipe"],
    });
    child.stdout?.on("data", (chunk: Buffer) => this.output.push(`[${label}] ${chunk.toString()}`));
    child.stderr?.on("data", (chunk: Buffer) => this.output.push(`[${label}] ${chunk.toString()}`));
    this.children.push(child);
    return child;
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

type App = { id: string; token: string; name: string };

type Scene = {
  harness: Harness;
  owner: string;
  watcher: Watcher;
  guildId: string;
  channelId: string;
  starter: App;
  quickstart: App;
};

async function application(harness: Harness, owner: string, guildId: string, name: string): Promise<App> {
  const created = await harness.api("POST", "/applications", owner, { name, description: "Robot d'exemple" });
  assert.equal(created.status, 200, JSON.stringify(created.body));
  const id = created.body.application.id as string;
  const installed = await harness.api("POST", `/applications/${id}/install`, owner, {
    guild_id: guildId,
    permissions: VIEW_CHANNEL | SEND_MESSAGES,
  });
  assert.equal(installed.status, 200, JSON.stringify(installed.body));
  return { id, token: created.body.token as string, name };
}

async function prepare(harness: Harness): Promise<Scene> {
  const registered = await harness.api("POST", "/auth/register", null, {
    username: "sdk_owner",
    password: "sdk live correct horse battery",
  });
  assert.equal(registered.status, 200, JSON.stringify(registered.body));
  const owner = `Bearer ${registered.body.token as string}`;
  const guild = await harness.api("POST", "/guilds", owner, { name: "Banc SDK" });
  assert.equal(guild.status, 200, JSON.stringify(guild.body));
  const guildId = guild.body.id as string;
  const channels = await harness.api("GET", `/guilds/${guildId}/channels`, owner);
  const channelId = (channels.body as Json[]).find((channel) => channel.kind === "text")?.id as string;
  const starter = await application(harness, owner, guildId, "Starter");
  const quickstart = await application(harness, owner, guildId, "Quickstart");
  const watcher = await harness.watch(registered.body.token as string);
  return { harness, owner, watcher, guildId, channelId, starter, quickstart };
}

async function build(harness: Harness): Promise<void> {
  const compiler = harness.launch("tsc", process.execPath, [join(sdkRoot, "node_modules", "typescript", "bin", "tsc"), "-p", join(sdkRoot, "tsconfig.build.json")], {});
  const code = await new Promise<number | null>((done) => compiler.once("exit", (exit) => done(exit)));
  assert.equal(code, 0, `npm run build failed: ${harness.output.join("")}`);
}

function lines(harness: Harness, flavour: string): string {
  return harness.output.filter((line) => line.startsWith(`[${flavour}]`)).join("");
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
  const pressed = await scene.harness.api("POST", "/interactions", scene.owner, {
    type: "component",
    channel_id: scene.channelId,
    message_id: messageId,
    custom_id: customId,
  });
  assert.equal(pressed.status, 202, JSON.stringify(pressed.body));
  return pressed.body as Json;
}

async function runPing(scene: Scene, ping: Json): Promise<Json> {
  const accepted = await scene.harness.api("POST", "/interactions", scene.owner, {
    type: "command",
    channel_id: scene.channelId,
    command_id: ping.id,
  });
  assert.equal(accepted.status, 202, JSON.stringify(accepted.body));
  const reply = await scene.watcher.next("MESSAGE_CREATE", (message) => message.app?.interaction?.id === accepted.body.id);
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
  const accepted = await scene.harness.api("POST", "/interactions", scene.owner, {
    type: "command",
    channel_id: scene.channelId,
    command_id: found.id,
    options,
  });
  assert.equal(accepted.status, 202, JSON.stringify(accepted.body));
  return accepted.body as Json;
}

async function ticketFlow(scene: Scene): Promise<void> {
  const { harness, watcher } = scene;
  const opened = await command(scene, "ticket");
  const modal = await watcher.next("INTERACTION_MODAL_CREATE", (data) => data.interaction_id === opened.id);
  assert.equal(modal.title, "Nouveau ticket");
  assert.equal(modal.components[0].custom_id, "subject");
  const submitted = await harness.api("POST", "/interactions", scene.owner, {
    type: "modal_submit",
    modal_id: modal.id,
    values: [{ custom_id: "subject", value: "Remboursement" }],
  });
  assert.equal(submitted.status, 202, JSON.stringify(submitted.body));
  const thinking = await watcher.next("MESSAGE_CREATE", (message) => message.app?.interaction?.id === submitted.body.id);
  assert.equal(thinking.app.interaction.deferred, true);
  const filled = await watcher.next("MESSAGE_UPDATE", (message) => message.id === thinking.id);
  assert.equal(filled.content, "Ticket « Remboursement » enregistré.");
  const whisper = await watcher.next("MESSAGE_CREATE", (message) => message.app?.ephemeral === true && message.app?.interaction?.id === submitted.body.id);
  assert.equal(whisper.content, "Merci sdk_owner, un modérateur arrive.");
}

async function radioFlow(scene: Scene): Promise<void> {
  const { harness } = scene;
  const channels = await harness.api("GET", `/guilds/${scene.guildId}/channels`, scene.owner);
  const voice = (channels.body as Json[]).find((channel) => channel.kind === "voice")?.id as string;
  const joined = await harness.api("POST", "/voice/join", scene.owner, { guild_id: scene.guildId, channel_id: voice });
  assert.equal(joined.status, 200, JSON.stringify(joined.body));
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
  relay.send(JSON.stringify({ op: "hello", token: scene.owner.replace(/^Bearer /, "") }));
  try {
    await command(scene, "radio", [{ name: "salon", value: voice }]);
    await until("bot audio over the relay", async () => (heard.length >= 5 ? true : null), 20_000);
    const frame = heard[0] as Uint8Array;
    assert.equal(frame[0], 1);
    assert.deepEqual([...frame.slice(18)], [0xf8, 0xff, 0xfe]);
    const sender = new DataView(frame.buffer, frame.byteOffset + 2, 8).getBigUint64(0);
    const bot = await harness.api("GET", `/applications/${scene.starter.id}`, scene.owner);
    assert.equal(sender.toString(), bot.body.bot.id);
  } finally {
    relay.close();
    await harness.api("POST", "/voice/leave", scene.owner, {});
  }
}

async function exercise(scene: Scene, flavour: string, command: string, args: string[]): Promise<void> {
  const { harness, watcher } = scene;
  let bot: ChildProcess | null = null;
  try {
    const started = await online(scene, scene.starter, flavour, command, args);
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

async function exerciseQuickstart(scene: Scene, flavour: string, command: string, args: string[], env: Record<string, string>): Promise<void> {
  const { harness, watcher } = scene;
  let bot: ChildProcess | null = null;
  try {
    const started = await online(scene, scene.quickstart, flavour, command, args, env);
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

test("the starter bots answer /ping with an embed and buttons against a real rcord-server", { timeout: 240_000 }, async (context) => {
  const harness = new Harness();
  try {
    await harness.start();
    await build(harness);
    const scene = await prepare(harness);
    await context.test("TypeScript starter bot", async () => {
      await exercise(scene, "TypeScript", process.execPath, [join(sdkRoot, "examples", "starter-bot.ts")]);
    });
    await context.test("Python starter bot", async () => {
      await sleep(10_000);
      await exercise(scene, "Python", python, ["-B", join(repoRoot, "sdk", "python", "examples", "starter_bot.py")]);
    });
    await context.test("documented TypeScript quickstart, built package", async () => {
      const file = join(harness.dataDir, "quickstart-bot.ts");
      const entry = pathToFileURL(join(sdkRoot, "dist", "index.js")).href;
      writeFileSync(file, quickstart("ts", harness.base).replace('from "rcord-bot"', `from "${entry}"`));
      await exerciseQuickstart(scene, "QuickstartTS", process.execPath, [file], {});
    });
    await context.test("documented Python quickstart", async () => {
      const file = join(harness.dataDir, "quickstart_bot.py");
      writeFileSync(file, quickstart("python", harness.base));
      await exerciseQuickstart(scene, "QuickstartPython", python, ["-B", file], { PYTHONPATH: join(repoRoot, "sdk", "python") });
    });
  } catch (error) {
    console.error(harness.output.join(""));
    throw error;
  } finally {
    await harness.stop();
    rmSync(join(sdkRoot, "dist"), { recursive: true, force: true });
  }
});
