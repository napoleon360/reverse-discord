import * as kit from "../../src/lib/e2ee.ts";
import { readSealedV3 } from "../../src/lib/e2ee.ts";
import type { DeviceList, SealedV3 } from "../../src/lib/e2ee.ts";
import type { Engine, OwnDeviceRecord, ServerStock, V3Api } from "../../src/lib/secretEngine.ts";
import { FakeDisk, closeTab, mountIndexedDb } from "./indexedDb.ts";
import type { TabLife } from "./indexedDb.ts";
import { moduleOf } from "./modules.ts";
import { DM } from "./secretServer.ts";
import type { Clock, FakeServer, Person } from "./secretServer.ts";

type EngineModule = typeof import("../../src/lib/secretEngine.ts");
type StoreModule = typeof import("../../src/lib/secretStore.ts");
type Waiting = { life: TabLife; start: () => void };

export type Code = "current" | "previous";
export type Message = { id: string; author: Person; sealed: SealedV3; digest: string };
export type Row = Record<string, unknown>;

export const BASE = "rcord-e2ee-v3";

let opened = 0;
let sent = 0n;

type LockTask<T> = (lock: { name: string } | null) => T | Promise<T>;
type LockRequest = <T>(name: string, ...rest: [LockTask<T>] | [{ ifAvailable?: boolean }, LockTask<T>]) => Promise<T>;

export class FakeLocks {
  private readonly queues = new Map<string, Waiting[]>();

  readonly names = new Set<string>();

  forTab(life: TabLife): { request: LockRequest; query: () => Promise<{ held: { name: string; mode: string }[] }> } {
    return {
      query: async () => ({ held: [...this.queues].filter(([, queue]) => queue.length > 0).map(([name]) => ({ name, mode: "exclusive" })) }),
      request: <T>(name: string, ...[second, third]: [LockTask<T>] | [{ ifAvailable?: boolean }, LockTask<T>]) =>
        new Promise<T>((resolve, reject) => {
          if (life.closed) {
            return;
          }
          const work = (typeof second === "function" ? second : third) as LockTask<T>;
          if (typeof second !== "function" && second.ifAvailable === true && (this.queues.get(name)?.length ?? 0) > 0) {
            void Promise.resolve(null).then(work).then(resolve, reject);
            return;
          }
          this.names.add(name);
          const queue = this.queues.get(name) ?? [];
          this.queues.set(name, queue);
          const entry: Waiting = {
            life,
            start: () => {
              void Promise.resolve({ name })
                .then(work)
                .then(resolve, reject)
                .finally(() => {
                  if (queue[0] === entry) {
                    queue.shift();
                    queue[0]?.start();
                  }
                });
            },
          };
          queue.push(entry);
          if (queue[0] === entry) {
            entry.start();
          }
        }),
    };
  }

  close(life: TabLife): void {
    for (const queue of this.queues.values()) {
      const holder = queue[0];
      const left = queue.filter((entry) => entry.life !== life);
      queue.splice(0, queue.length, ...left);
      if (holder !== queue[0]) {
        queue[0]?.start();
      }
    }
  }
}

export class Browser {
  readonly disk: FakeDisk;
  readonly server: FakeServer;
  readonly owner: Person;
  readonly clock: Clock;
  locks = new FakeLocks();

  constructor(server: FakeServer, owner: Person, clock: Clock, disk: FakeDisk = new FakeDisk()) {
    this.server = server;
    this.owner = owner;
    this.clock = clock;
    this.disk = disk;
  }

  rows(store: string): Row[] {
    return this.disk.rows(BASE, store);
  }

  texts(): Record<string, unknown> {
    return Object.fromEntries(this.rows("opened").map((row) => [String(row.key).slice(this.owner.userId.length + 1), (row.value as Row).text]));
  }

  restart(): void {
    this.disk.powerOff();
    this.locks = new FakeLocks();
  }

  async tab(code: Code = "current"): Promise<SecretTab> {
    opened += 1;
    const name = `secret-${opened}`;
    const engine =
      code === "current"
        ? await moduleOf<EngineModule>("secretEngine", name)
        : ((await import(`../fixtures/secretEngineBefore.ts?tab=${name}`)) as unknown as EngineModule);
    const store =
      code === "current"
        ? await moduleOf<StoreModule>("secretStore", name)
        : ((await import(`../fixtures/secretStoreBefore.ts?tab=${name}`)) as unknown as StoreModule);
    return new SecretTab(this, code, engine, store);
  }
}

export class SecretTab {
  readonly browser: Browser;
  readonly code: Code;
  readonly life: TabLife = { closed: false };
  readonly engine: Engine;
  device: OwnDeviceRecord | null = null;
  replyLost = false;
  private readonly modules: EngineModule;
  private readonly generation: number;

  constructor(browser: Browser, code: Code, modules: EngineModule, store: StoreModule) {
    this.browser = browser;
    this.code = code;
    this.modules = modules;
    this.generation = browser.disk.generation;
    const lock = store.browserLock(browser.owner.userId);
    this.engine = {
      kit,
      store: store.browserStore,
      api: this.network(browser.server.api(browser.owner.userId)),
      userId: browser.owner.userId,
      lock: (task) => {
        this.front();
        return lock(task);
      },
      now: () => browser.clock.now,
    };
  }

  close(): void {
    closeTab(this.browser.disk, this.life);
    this.browser.locks.close(this.life);
  }

  async setUp(readd = false): Promise<OwnDeviceRecord> {
    this.front();
    const { signing, identityKeyId } = this.browser.owner;
    this.device = (await this.modules.setUpDevice(this.engine, signing, identityKeyId, readd)).device;
    return this.device;
  }

  topUp(): Promise<ServerStock> {
    this.front();
    return this.modules.maintainPrekeys(this.engine, this.own(), this.browser.owner.signing);
  }

  listFrom(server: FakeServer, owner: Person): Promise<DeviceList | null> {
    this.front();
    return this.modules.verifiedList(this.engine, owner.userId, server.lists.get(owner.userId) ?? null, owner.signing.publicJwk);
  }

  async list(owner: Person): Promise<DeviceList> {
    const list = await this.listFrom(this.browser.server, owner);
    if (list === null) {
      throw new Error(`the list of ${owner.userId} is refused`);
    }
    return list;
  }

  async seal(peer: Person, text: string, ttlSecs: number | null = null): Promise<Message> {
    const author = this.browser.owner;
    const outcome = await this.modules.sealV3(this.engine, {
      dmId: DM,
      text,
      files: [],
      senderKeyId: author.identityKeyId,
      own: this.own(),
      participants: [
        { userId: author.userId, list: await this.list(author), signing: author.signing.publicJwk },
        { userId: peer.userId, list: await this.list(peer), signing: peer.signing.publicJwk },
      ],
      ttlSecs,
    });
    if (outcome.status !== "sealed") {
      throw new Error("the send is blocked");
    }
    const sealed = readSealedV3(JSON.parse(JSON.stringify(outcome.sealed)));
    if (sealed === null) {
      throw new Error("the sealed message is malformed");
    }
    sent += 1n;
    return { id: String(sent << 22n), author, sealed, digest: outcome.digest };
  }

  async send(peer: Person, text: string, expiresAt: number | null = null): Promise<Message> {
    const message = await this.seal(peer, text);
    await this.modules.recordSent(this.engine, message.digest, message.id, expiresAt);
    return message;
  }

  record(message: Message, expiresAt: number | null = null): Promise<void> {
    return this.modules.recordSent(this.engine, message.digest, message.id, expiresAt);
  }

  doubt(message: Message): Promise<void> {
    return this.modules.doubtSent(this.engine, message.digest);
  }

  drop(message: Message): Promise<void> {
    return this.modules.dropSent(this.engine, message.digest);
  }

  forget(messages: Message[]): Promise<void> {
    return this.modules.forgetMessages(this.engine, messages.map((message) => message.id));
  }

  async prune(peer: Person): Promise<void> {
    await this.modules.pruneSessions(this.engine, peer.userId, await this.list(peer));
  }

  async open(message: Message, expiresAt: number | null = null): Promise<string> {
    const authorList = await this.list(message.author);
    const outcome = await this.modules.openV3(this.engine, {
      dmId: DM,
      messageId: message.id,
      authorId: message.author.userId,
      sealed: message.sealed,
      own: this.own(),
      authorList,
      expiresAt,
    });
    return outcome.status === "ok" ? outcome.text : `<${outcome.status}>`;
  }

  async load(): Promise<OwnDeviceRecord> {
    this.front();
    const stored = await this.engine.store.device(this.browser.owner.userId);
    if (stored === null) {
      throw new Error("no device on this disk");
    }
    this.device = stored;
    return stored;
  }

  front(): void {
    mountIndexedDb(this.browser.disk, this.life);
    Object.defineProperty(globalThis, "navigator", { configurable: true, value: { locks: this.browser.locks.forTab(this.life) } });
  }

  private own(): OwnDeviceRecord {
    if (this.device === null) {
      throw new Error("the device is not ready");
    }
    return this.device;
  }

  private network(api: V3Api): V3Api {
    const never = <T>(): Promise<T> => new Promise(() => undefined);
    const gone = (): boolean => this.life.closed || this.browser.disk.generation !== this.generation;
    const over = <A extends unknown[], T>(call: (...args: A) => Promise<T>) => async (...args: A): Promise<T> => {
      if (gone()) {
        return never();
      }
      const reply = await call(...args);
      if (this.replyLost) {
        this.replyLost = false;
        throw new TypeError("Failed to fetch");
      }
      return gone() ? never() : reply;
    };
    return {
      ownList: over(api.ownList),
      peerList: over(api.peerList),
      publishList: over(api.publishList),
      stock: over(api.stock),
      publishPrekeys: over(api.publishPrekeys),
      claim: over(api.claim),
    };
  }
}

export async function cutAt<T>(browser: Browser, step: number, work: () => Promise<T>, cut: () => void = () => browser.disk.powerOff()): Promise<T | "cut"> {
  const interrupted = new Promise<"cut">((resolve) => {
    browser.disk.stopBefore(step, () => {
      cut();
      resolve("cut");
    });
  });
  try {
    return await Promise.race([work(), interrupted]);
  } finally {
    browser.disk.resume();
  }
}

export function mismatched(browser: Browser): number {
  const local = new Map(browser.rows("prekeys").map((row) => [`${String(row.kind)}:${String(row.id)}`, (row.pair as { publicJwk: { x: string } }).publicJwk.x]));
  let wrong = 0;
  for (const device of browser.rows("devices")) {
    const published = browser.server.devices.get(browser.owner.userId)?.get(String(device.id));
    const listed = [
      ...(published?.opks ?? []).map((entry) => [`opk:${entry.id}`, entry.public_key_jwk.x]),
      ...(published?.spk === null || published?.spk === undefined ? [] : [[`spk:${published.spk.id}`, published.spk.public_key_jwk.x]]),
    ];
    wrong += listed.filter(([key, x]) => local.get(key) !== x).length;
  }
  return wrong;
}

export function outline(value: unknown): unknown {
  if (value === null) {
    return "null";
  }
  if (value instanceof Uint8Array) {
    return `bytes:${value.length}`;
  }
  if (value instanceof CryptoKey) {
    return `${value.type} key, extractable ${value.extractable}`;
  }
  if (Array.isArray(value)) {
    return value.length === 0 ? [] : [outline(value[0])];
  }
  if (typeof value === "object") {
    return Object.fromEntries(
      Object.entries(value)
        .sort(([left], [right]) => (left < right ? -1 : 1))
        .map(([key, entry]) => [key, outline(entry)]),
    );
  }
  return typeof value;
}
