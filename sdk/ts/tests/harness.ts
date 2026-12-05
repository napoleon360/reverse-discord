import assert from "node:assert/strict";
import { spawn } from "node:child_process";
import type { ChildProcess } from "node:child_process";
import { randomBytes } from "node:crypto";
import { mkdirSync, readFileSync, rmSync } from "node:fs";
import { connect as tcpConnect, createServer } from "node:net";
import { dirname, join, resolve } from "node:path";
import { fileURLToPath } from "node:url";
import { Intents, Permissions, readOggOpus } from "../src/index.ts";

export type Json = Record<string, any>;

export const here = dirname(fileURLToPath(import.meta.url));
export const sdkRoot = resolve(here, "..");
export const repoRoot = resolve(sdkRoot, "..", "..");
export const suffix = process.platform === "win32" ? ".exe" : "";
export const serverBin = process.env.RCORD_SERVER_BIN ?? join(repoRoot, "target", "debug", `rcord-server${suffix}`);
export const voiceBin = process.env.RCORD_VOICE_BIN ?? join(repoRoot, "target", "debug", `rcord-voice${suffix}`);
export const python = process.env.RCORD_PYTHON ?? (process.platform === "win32" ? "python" : "python3");
export const melodyFile = join(sdkRoot, "examples", "assets", "melody.opus");
export const melody = readOggOpus(new Uint8Array(readFileSync(melodyFile))).packets;
export const VIEW_CHANNEL = 1 << 0;
export const SEND_MESSAGES = 1 << 1;
export const HEARTBEAT_MS = 1_000;
export const IDLE_MS = 3_500;
export const RECONNECT_TRACES = [/gateway closed/i, /heartbeat not acknowledged/i, /reconnect/i, /unreachable/i];
export const MANAGE_ROLES = 1 << 22;
export const COMMUNITY_PERMISSIONS =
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
export const SWEEP_PERMISSIONS =
  COMMUNITY_PERMISSIONS |
  Permissions.BAN_MEMBERS |
  Permissions.ADD_REACTIONS |
  Permissions.MUTE_MEMBERS |
  Permissions.MOVE_MEMBERS |
  Permissions.DEAFEN_MEMBERS |
  Permissions.VIEW_AUDIT_LOG |
  Permissions.MANAGE_WEBHOOKS |
  Permissions.MANAGE_NICKNAMES;
export const COMMUNITY_INTENTS = Intents.GUILDS | Intents.GUILD_MEMBERS | Intents.GUILD_MESSAGES | Intents.GUILD_VOICE_STATES;
export const ONLY = process.env.RCORD_LIVE_ONLY === undefined ? null : new RegExp(process.env.RCORD_LIVE_ONLY, "i");

export function skipped(name: string): { skip: boolean } {
  return { skip: ONLY !== null && !ONLY.test(name) };
}

export function sleep(ms: number): Promise<void> {
  return new Promise((done) => setTimeout(done, ms));
}

export function freePort(): Promise<number> {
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

export function reachable(port: number): Promise<boolean> {
  return new Promise((done) => {
    const socket = tcpConnect(port, "127.0.0.1");
    socket.once("connect", () => {
      socket.destroy();
      done(true);
    });
    socket.once("error", () => done(false));
  });
}

export async function until<T>(label: string, probe: () => Promise<T | null>, timeoutMs = 20_000): Promise<T> {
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

export function sameBytes(left: Uint8Array, right: Uint8Array): boolean {
  return left.length === right.length && left.every((byte, index) => byte === right[index]);
}

export function followsMelody(heard: Uint8Array[]): number {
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

export class Watcher {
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

export type Account = { name: string; id: string; auth: string; watcher: Watcher };
export type App = { id: string; token: string; name: string; botId: string; roleId: string };
export type Guild = { id: string; text: string; voice: string };

export class Harness {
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
        RCORD_OFFICIAL_BOT_PROVISION: "0",
        RCORD_OFFICIAL_BOT_AUTOSTART: "0",
        RUST_LOG: process.env.RCORD_LIVE_RUST_LOG ?? "warn",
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


export function lines(harness: Harness, flavour: string): string {
  return harness.output.filter((line) => line.startsWith(`[${flavour}]`)).join("");
}

export async function commandsOf(harness: Harness, auth: string, guildId: string, app: App): Promise<Map<string, string>> {
  const listed = (await harness.ok("GET", `/guilds/${guildId}/commands`, auth)) as Json[];
  return new Map(listed.filter((entry) => entry.application_id === app.id).map((entry) => [entry.name as string, entry.id as string]));
}


export async function listenRelay(harness: Harness, account: Account): Promise<{ relay: WebSocket; heard: Uint8Array[] }> {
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
