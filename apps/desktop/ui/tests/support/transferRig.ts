import { createHash } from "node:crypto";
import { get } from "svelte/store";
import { sealedLength } from "../../src/lib/chunkCrypto.ts";
import type { WorkerJob, WorkerReply } from "../../src/lib/transferWorker.ts";
import type { Transfer } from "../../src/lib/transfers.ts";
import { installPage, storageEvent } from "./dom.ts";
import type { FakePage } from "./dom.ts";
import { moduleOf } from "./modules.ts";

export type Engine = typeof import("../../src/lib/transfers.ts");
export type Tabs = typeof import("../../src/lib/transferTabs.ts");
type Store = typeof import("../../src/lib/store.ts");
type Api = typeof import("../../src/lib/api.ts");

export const PIECE = 4 * 1024 * 1024;
export const MEMORY = "rcord.transfers.v1:7";

type Held = { mode: string; free: () => void };
type Waiting = { mode: string; grant: () => void };
type LockWork = (lock: { name: string; mode: string } | null) => unknown;

export class FakeLocks {
  readonly held = new Map<string, Held[]>();
  readonly waiting = new Map<string, Waiting[]>();

  names(): string[] {
    return [...this.held].filter(([, holders]) => holders.some((entry) => entry.mode === "exclusive")).map(([name]) => name);
  }

  free(name: string, mode: string): boolean {
    const holders = this.held.get(name) ?? [];
    return holders.length === 0 || (mode === "shared" && holders.every((entry) => entry.mode === "shared"));
  }

  drop(name: string, holder: Held): void {
    const rest = (this.held.get(name) ?? []).filter((entry) => entry !== holder);
    if (rest.length === 0) {
      this.held.delete(name);
    } else {
      this.held.set(name, rest);
    }
    while (this.waiting.get(name)?.length && this.free(name, this.waiting.get(name)![0].mode)) {
      this.waiting.get(name)!.shift()!.grant();
    }
  }

  closeTab(): void {
    for (const holders of [...this.held.values()]) {
      for (const holder of [...holders]) {
        holder.free();
      }
    }
  }

  request(name: string, second: { mode?: string; ifAvailable?: boolean } | LockWork, third?: LockWork): Promise<unknown> {
    const options = typeof second === "function" ? {} : second;
    const work = typeof second === "function" ? second : third!;
    const mode = options.mode ?? "exclusive";
    return new Promise((resolve, reject) => {
      const grant = (): void => {
        const holder: Held = { mode, free: () => this.drop(name, holder) };
        this.held.set(name, [...(this.held.get(name) ?? []), holder]);
        Promise.resolve(work({ name, mode })).then(resolve, reject).finally(() => {
          if (this.held.get(name)?.includes(holder)) {
            this.drop(name, holder);
          }
        });
      };
      if (this.free(name, mode)) {
        queueMicrotask(() => (this.free(name, mode) ? grant() : options.ifAvailable ? resolve(work(null)) : this.queue(name, mode, grant)));
      } else if (options.ifAvailable) {
        queueMicrotask(() => resolve(work(null)));
      } else {
        this.queue(name, mode, grant);
      }
    });
  }

  queue(name: string, mode: string, grant: () => void): void {
    this.waiting.set(name, [...(this.waiting.get(name) ?? []), { mode, grant }]);
  }

  async query(): Promise<{ held: { name: string; mode: string }[]; pending: never[] }> {
    return { held: [...this.held].flatMap(([name, holders]) => holders.map(({ mode }) => ({ name, mode }))), pending: [] };
  }
}

export type Session = {
  id: string;
  filename: string;
  total_size: number;
  chunk_size: number;
  chunk_count: number;
  sha256: string;
  channel_id: string | null;
  dm_id: string | null;
  encrypted: boolean;
  spoiler: boolean;
  received: number[];
  received_bytes: number;
  state: "open" | "completing" | "done";
  expires_at: number;
  attachment: { id: string; filename: string; spoiler: boolean } | null;
};

type Refusal = { status: number; code: number | null };

export class FakeServer {
  readonly sessions = new Map<string, Session>();
  readonly calls: string[] = [];
  readonly pending = new Set<FakeRequest>();
  readonly puts: string[] = [];
  most = 0;
  reachable = true;
  frozen = false;
  allowance = 1e12;
  refuseSession: Refusal | null = null;
  refuseChunk: Refusal | null = null;
  private next = 100;

  answer(method: string, path: string, body: string): { status: number; body: unknown } {
    this.calls.push(`${method} ${path}`);
    const refused = (status: number, code: number | null): { status: number; body: unknown } => ({ status, body: { code, message: "refus" } });
    if (path === "/uploads/limits") {
      return {
        status: 200,
        body: { max_file_bytes: 1e12, ceiling_bytes: 1e12, direct_max_bytes: 1e8, chunk_min_bytes: 1, chunk_max_bytes: 1e8, allowance_bytes: this.allowance, storage_quota_bytes: null, storage_remaining_bytes: null, open_sessions: 0, sessions_max: 10 },
      };
    }
    if (path === "/uploads/sessions" && method === "GET") {
      return { status: 200, body: [...this.sessions.values()] };
    }
    if (path === "/uploads/sessions" && method === "POST") {
      if (this.refuseSession !== null) {
        return refused(this.refuseSession.status, this.refuseSession.code);
      }
      const asked = JSON.parse(body) as { filename: string; total_size: number; chunk_size: number; sha256: string; channel_id?: string; dm_id?: string; encrypted: boolean; spoiler: boolean };
      this.next += 1;
      const made: Session = {
        id: String(this.next),
        filename: asked.filename,
        total_size: asked.total_size,
        chunk_size: asked.chunk_size,
        chunk_count: Math.max(1, Math.ceil(asked.total_size / asked.chunk_size)),
        sha256: asked.sha256,
        channel_id: asked.channel_id ?? null,
        dm_id: asked.dm_id ?? null,
        encrypted: asked.encrypted,
        spoiler: asked.spoiler,
        received: [],
        received_bytes: 0,
        state: "open",
        expires_at: 0,
        attachment: null,
      };
      this.sessions.set(made.id, made);
      return { status: 201, body: made };
    }
    const [, id, step] = /^\/uploads\/sessions\/(\d+)(\/complete)?$/.exec(path) ?? [];
    const session = id === undefined ? undefined : this.sessions.get(id);
    if (session === undefined) {
      return refused(404, null);
    }
    if (method === "DELETE") {
      this.sessions.delete(session.id);
      return { status: 204, body: null };
    }
    if (step !== undefined) {
      if (session.received.length < session.chunk_count) {
        return refused(409, 40151);
      }
      session.state = "done";
      session.attachment = { id: `9${session.id}`, filename: session.filename, spoiler: session.spoiler };
      this.sessions.delete(session.id);
      return { status: 200, body: session.attachment };
    }
    return { status: 200, body: { ...session, received: [...session.received] } };
  }

  put(request: FakeRequest): void {
    const [, id, index] = /\/uploads\/sessions\/(\d+)\/chunks\/(\d+)$/.exec(request.url) ?? [];
    const session = this.sessions.get(id);
    this.pending.delete(request);
    if (!this.reachable) {
      request.onerror?.();
    } else if (this.refuseChunk !== null) {
      request.settle(this.refuseChunk.status, { code: this.refuseChunk.code, message: "refus" });
    } else if (session === undefined) {
      request.settle(404, { code: null, message: "absent" });
    } else {
      this.puts.push(`${session.filename}#${index}`);
      session.received.push(Number(index));
      session.received_bytes += request.size;
      request.settle(204, null);
    }
  }

  thaw(count = Infinity): void {
    this.frozen = count !== Infinity;
    for (const request of [...this.pending].slice(0, count)) {
      this.put(request);
    }
  }

  cut(): void {
    this.reachable = false;
    this.thaw();
  }

  abandon(): void {
    this.pending.clear();
    this.frozen = false;
  }
}

let server = new FakeServer();

export class FakeRequest {
  readonly upload: { onprogress: ((event: { loaded: number }) => void) | null } = { onprogress: null };
  onload: (() => void) | null = null;
  onerror: (() => void) | null = null;
  onabort: (() => void) | null = null;
  status = 0;
  responseText = "";
  url = "";
  size = 0;

  open(_: string, url: string): void {
    this.url = url;
  }

  setRequestHeader(): void {
    return;
  }

  settle(status: number, body: unknown): void {
    this.status = status;
    this.responseText = JSON.stringify(body);
    this.onload?.();
  }

  send(body: Blob | ArrayBuffer): void {
    this.size = body instanceof ArrayBuffer ? body.byteLength : body.size;
    server.pending.add(this);
    server.most = Math.max(server.most, server.pending.size);
    if (!server.frozen) {
      setImmediate(() => server.pending.has(this) && server.put(this));
    }
  }

  abort(): void {
    if (server.pending.delete(this)) {
      this.onabort?.();
    }
  }
}

class FakeWorker {
  onmessage: ((event: { data: WorkerReply }) => void) | null = null;

  postMessage(job: WorkerJob): void {
    void this.work(job).then((data) => this.onmessage?.({ data }));
  }

  async work(job: WorkerJob): Promise<WorkerReply> {
    if (job.kind === "seal") {
      return { kind: "sealed", id: job.id, bytes: new ArrayBuffer(job.end - job.start) };
    }
    const hex = createHash("sha256").update(new Uint8Array(await job.file.arrayBuffer())).digest("hex");
    this.onmessage?.({ data: { kind: "progress", id: job.id, done: job.file.size } });
    return { kind: "hashed", id: job.id, hex, length: job.plan === null ? job.file.size : sealedLength(job.file.size, job.plan.record) };
  }
}

function define(name: string, value: unknown): void {
  Object.defineProperty(globalThis, name, { configurable: true, writable: true, value });
}

export type World = { page: FakePage; server: FakeServer; locks: FakeLocks | null };

export function openWorld(withLocks = true): World {
  const page = installPage();
  server = new FakeServer();
  const locks = withLocks ? new FakeLocks() : null;
  const { local, window } = page;
  const write = local.setItem.bind(local);
  const erase = local.removeItem.bind(local);
  const tell = (key: string): void => void setImmediate(() => window.dispatchEvent(storageEvent(key)));
  local.setItem = (key, value) => {
    const changed = local.getItem(key) !== value;
    write(key, value);
    if (changed) {
      tell(key);
    }
  };
  local.removeItem = (key) => {
    const changed = local.getItem(key) !== null;
    erase(key);
    if (changed) {
      tell(key);
    }
  };
  define("navigator", { onLine: true, userAgent: "node", language: "fr", ...(locks === null ? {} : { locks }) });
  define("XMLHttpRequest", FakeRequest);
  define("Worker", FakeWorker);
  define("fetch", async (input: string, init: RequestInit = {}) => {
    if (!server.reachable) {
      throw new TypeError("Failed to fetch");
    }
    const { status, body } = server.answer(init.method ?? "GET", input.replace("https://rcord.test/api/v1", ""), typeof init.body === "string" ? init.body : "");
    return new Response(status === 204 ? null : JSON.stringify(body), { status, headers: { "content-type": "application/json" } });
  });
  return { page, server, locks };
}

let opened = 0;
const engines = new Set<EngineTab>();

export function closeWorld(): void {
  for (const tab of engines) {
    tab.tabs.letAllTransfersGo();
  }
  engines.clear();
}

export class EngineTab {
  readonly id = `transfer-${(opened += 1)}`;
  store!: Store;
  engine!: Engine;
  tabs!: Tabs;

  async enter(): Promise<this> {
    const api = await moduleOf<Api>("api", this.id);
    this.store = await moduleOf<Store>("store", this.id);
    api.configure({ baseUrl: "https://rcord.test", token: "jeton" });
    this.store.app.update(
      (state) =>
        ({
          ...state,
          user: { ...(state.user ?? {}), id: "7", username: "alice" },
          activeGuildId: "1",
          channels: [{ id: "20", name: "photos", kind: "text", guild_id: "1" }],
        }) as unknown as typeof state,
    );
    return this;
  }

  async open(): Promise<this> {
    await this.enter();
    this.engine = await moduleOf<Engine>("transfers", this.id);
    this.tabs = await moduleOf<Tabs>("transferTabs", this.id);
    engines.add(this);
    return this;
  }

  list(): Transfer[] {
    return get(this.engine.transfers);
  }

  only(): Transfer {
    const list = this.list();
    if (list.length !== 1) {
      throw new Error(`${list.length} transfers: ${list.map((entry) => `${entry.name} ${entry.state}`).join(", ")}`);
    }
    return list[0];
  }

  start(file: File, spoiler = false): { key: number; done: Promise<string> } {
    const { key, done } = this.engine.startTransfer({ target: { channelId: "20" }, file, spoiler, held: true });
    return { key, done: done.then((outcome) => outcome.attachment.id, (failure: Error) => failure.message) };
  }
}

export function fileOf(name: string, pieces: number, fill = 1): File {
  return new File([new Uint8Array(pieces * PIECE - 5).fill(fill)], name);
}

export async function turns(count = 40): Promise<void> {
  for (let turn = 0; turn < count; turn += 1) {
    await new Promise((next) => setImmediate(next));
  }
}

export async function until(done: () => boolean, label: string): Promise<void> {
  const limit = performance.now() + 5_000;
  while (!done()) {
    if (performance.now() > limit) {
      throw new Error(`never: ${label}`);
    }
    await new Promise((next) => setImmediate(next));
  }
}
