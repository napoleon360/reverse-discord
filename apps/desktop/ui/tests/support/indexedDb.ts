type Key = string | number;
type Path = string | string[];
type Row = Record<string, unknown>;
type Shape = { keyPath: string | null; indexes: Map<string, Path>; rows: Map<string, Row> };
type Handler = (() => void) | null;
type Contents = Map<string, { version: number; stores: Map<string, Shape> }>;

export type DiskCommit = { database: string; stores: string[]; writes: number; durability: string };

export type TabLife = { closed: boolean };

function encoded(key: unknown): string {
  return JSON.stringify(key);
}

function pathOf(row: Row, path: Path): unknown {
  return Array.isArray(path) ? path.map((part) => row[part]) : row[path];
}

function refusal(name: string, message: string): DOMException {
  return new DOMException(message, name);
}

function afterMicrotasks(run: () => void): void {
  queueMicrotask(() => process.nextTick(run));
}

function copied(contents: Contents): Contents {
  return new Map(
    [...contents].map(([name, database]) => [
      name,
      {
        version: database.version,
        stores: new Map([...database.stores].map(([store, shape]) => [store, { ...shape, rows: new Map(shape.rows) }])),
      },
    ]),
  );
}

export class FakeDisk {
  databases: Contents = new Map();
  readonly commits: DiskCommit[] = [];
  refusePut: ((store: string, row: Row) => boolean) | null = null;
  refuseCommit: ((stores: readonly string[]) => boolean) | null = null;
  refuseOpen: ((database: string) => boolean) | null = null;
  refuseDelete: ((database: string) => boolean) | null = null;
  readonly holders = new Map<string, number>();
  generation = 0;
  steps = 0;
  private cutAt: number | null = null;
  private stopAt: number | null = null;
  private onStop: (() => void) | null = null;
  private flushed: Contents = new Map();

  cutAfter(commits: number): void {
    this.cutAt = this.commits.length + commits;
    this.settleCut();
  }

  stopBefore(step: number, onStop: () => void = () => this.powerOff()): void {
    this.stopAt = this.steps + step;
    this.onStop = onStop;
  }

  resume(): void {
    this.stopAt = null;
    this.onStop = null;
  }

  stepped(): void {
    if (this.stopAt !== null && this.steps >= this.stopAt) {
      const stop = this.onStop;
      this.resume();
      stop?.();
      return;
    }
    this.steps += 1;
  }

  powerOff(): void {
    this.generation += 1;
    this.holders.clear();
    this.cutAt = null;
    this.resume();
  }

  copy(): FakeDisk {
    const made = new FakeDisk();
    made.databases = copied(this.databases);
    made.flush();
    return made;
  }

  flush(): void {
    this.flushed = copied(this.databases);
  }

  losePower(): void {
    this.databases = copied(this.flushed);
    this.powerOff();
  }

  committed(entry: DiskCommit): void {
    this.commits.push(entry);
    if (entry.durability === "strict") {
      this.flush();
    }
    this.settleCut();
  }

  rows(database: string, store: string): Row[] {
    return [...(this.databases.get(database)?.stores.get(store)?.rows.values() ?? [])].map((row) => structuredClone(row));
  }

  seed(database: string, version: number, stores: Record<string, { keyPath: string | null; indexes?: Record<string, Path>; rows: Row[] }>): void {
    this.databases.set(database, {
      version,
      stores: new Map(
        Object.entries(stores).map(([name, store]) => [
          name,
          {
            keyPath: store.keyPath,
            indexes: new Map(Object.entries(store.indexes ?? {})),
            rows: new Map(store.rows.map((row) => (store.keyPath === null ? [encoded(row.key), row.value as Row] : [encoded(row[store.keyPath]), structuredClone(row)]))),
          },
        ]),
      ),
    });
  }

  private settleCut(): void {
    if (this.cutAt !== null && this.commits.length >= this.cutAt) {
      this.powerOff();
    }
  }
}

class FakeRequest {
  result: unknown = undefined;
  error: DOMException | null = null;
  onsuccess: Handler = null;
  onerror: Handler = null;
  onblocked: Handler = null;
  onupgradeneeded: Handler = null;
  transaction: { abort: () => void } | null = null;
}

class FakeTransaction {
  oncomplete: Handler = null;
  onerror: Handler = null;
  onabort: Handler = null;
  error: DOMException | null = null;
  active = true;
  done = false;
  started = false;
  writes = 0;
  readonly staged = new Map<string, Map<string, Row>>();
  readonly database: FakeDatabase;
  readonly names: string[];
  readonly mode: string;
  readonly durability: string;
  private readonly waiting: { request: FakeRequest; run: () => unknown }[] = [];

  constructor(database: FakeDatabase, names: string[], mode: string, durability: string) {
    this.database = database;
    this.names = names;
    this.mode = mode;
    this.durability = durability;
    afterMicrotasks(() => {
      this.active = false;
      database.pump();
    });
  }

  objectStore(name: string): FakeStore {
    if (!this.names.includes(name)) {
      throw refusal("NotFoundError", `store ${name} outside the transaction scope`);
    }
    if (this.done) {
      throw refusal("InvalidStateError", "the transaction has finished");
    }
    return new FakeStore(this, name);
  }

  abort(): void {
    this.fail(refusal("AbortError", "aborted"));
  }

  rows(name: string): Map<string, Row> {
    return this.staged.get(name) ?? this.database.shape(name).rows;
  }

  writable(name: string): Map<string, Row> {
    if (this.mode !== "readwrite") {
      throw refusal("ReadOnlyError", "the transaction is read-only");
    }
    let rows = this.staged.get(name);
    if (rows === undefined) {
      rows = new Map(this.database.shape(name).rows);
      this.staged.set(name, rows);
    }
    this.writes += 1;
    return rows;
  }

  place(run: () => unknown): FakeRequest {
    if (!this.active || this.done) {
      throw refusal("TransactionInactiveError", "the transaction is inactive or finished");
    }
    const request = new FakeRequest();
    this.waiting.push({ request, run });
    return request;
  }

  step(): void {
    if (this.done || !this.database.alive()) {
      return;
    }
    const next = this.waiting.shift();
    if (next === undefined) {
      this.commit();
      return;
    }
    setImmediate(() => {
      if (this.done || !this.database.alive()) {
        return;
      }
      this.database.disk.stepped();
      if (!this.database.alive()) {
        return;
      }
      let failed = false;
      try {
        next.request.result = next.run();
      } catch (failure) {
        next.request.error = failure as DOMException;
        failed = true;
      }
      this.active = true;
      (failed ? next.request.onerror : next.request.onsuccess)?.();
      if (failed) {
        this.onerror?.();
      }
      afterMicrotasks(() => {
        this.active = false;
        if (failed) {
          this.fail(next.request.error);
        } else {
          this.step();
        }
      });
    });
  }

  private commit(): void {
    setImmediate(() => {
      if (this.done || !this.database.alive()) {
        return;
      }
      if (this.writes > 0) {
        this.database.disk.stepped();
      }
      if (!this.database.alive()) {
        return;
      }
      if (this.writes > 0 && this.database.disk.refuseCommit?.(this.names) === true) {
        this.fail(refusal("QuotaExceededError", "quota exceeded"));
        return;
      }
      this.done = true;
      for (const [name, rows] of this.staged) {
        this.database.shape(name).rows = rows;
      }
      if (this.writes > 0) {
        this.database.disk.committed({ database: this.database.name, stores: [...this.staged.keys()], writes: this.writes, durability: this.durability });
      }
      this.database.finish(this);
      if (this.database.alive()) {
        this.oncomplete?.();
      }
    });
  }

  private fail(error: DOMException | null): void {
    if (this.done) {
      return;
    }
    this.done = true;
    this.error = error;
    this.database.finish(this);
    setImmediate(() => {
      if (this.database.alive()) {
        this.onabort?.();
      }
    });
  }
}

class FakeIndex {
  private readonly store: FakeStore;
  private readonly path: Path;

  constructor(store: FakeStore, path: Path) {
    this.store = store;
    this.path = path;
  }

  private matching(query: unknown): Row[] {
    return this.store.all().filter((row) => encoded(pathOf(row, this.path)) === encoded(query));
  }

  getAll(query: unknown): FakeRequest {
    return this.store.transaction.place(() => this.matching(query).map((row) => structuredClone(row)));
  }

  getAllKeys(query: unknown): FakeRequest {
    return this.store.transaction.place(() => this.matching(query).map((row) => row[this.store.shape.keyPath ?? ""]));
  }
}

class FakeStore {
  readonly transaction: FakeTransaction;
  readonly name: string;
  readonly shape: Shape;

  constructor(transaction: FakeTransaction, name: string) {
    this.transaction = transaction;
    this.name = name;
    this.shape = transaction.database.shape(name);
  }

  all(): Row[] {
    return [...this.transaction.rows(this.name).entries()].sort(([left], [right]) => (left < right ? -1 : 1)).map(([, row]) => row);
  }

  createIndex(name: string, path: Path): void {
    this.shape.indexes.set(name, path);
  }

  index(name: string): FakeIndex {
    const path = this.shape.indexes.get(name);
    if (path === undefined) {
      throw refusal("NotFoundError", `no index ${name}`);
    }
    return new FakeIndex(this, path);
  }

  get(key: Key): FakeRequest {
    return this.transaction.place(() => {
      const row = this.transaction.rows(this.name).get(encoded(key));
      return row === undefined ? undefined : structuredClone(row);
    });
  }

  getAll(): FakeRequest {
    return this.transaction.place(() => this.all().map((row) => structuredClone(row)));
  }

  get keyPath(): string | null {
    return this.shape.keyPath;
  }

  getAllKeys(): FakeRequest {
    return this.transaction.place(() => [...this.transaction.rows(this.name).keys()].sort().map((key) => JSON.parse(key) as Key));
  }

  put(value: Row, at?: Key): FakeRequest {
    return this.keep(value, true, at);
  }

  add(value: Row): FakeRequest {
    return this.keep(value, false);
  }

  private keep(value: Row, replace: boolean, at?: Key): FakeRequest {
    const row = structuredClone(value);
    return this.transaction.place(() => {
      if (this.transaction.database.disk.refusePut?.(this.name, row) === true) {
        throw refusal("QuotaExceededError", "quota exceeded");
      }
      const key = this.shape.keyPath === null ? at : row[this.shape.keyPath];
      const rows = this.transaction.writable(this.name);
      if (!replace && rows.has(encoded(key))) {
        throw refusal("ConstraintError", "the key already exists");
      }
      rows.set(encoded(key), row);
      return key;
    });
  }

  delete(key: Key): FakeRequest {
    return this.transaction.place(() => {
      this.transaction.writable(this.name).delete(encoded(key));
      return undefined;
    });
  }
}

class FakeDatabase {
  onversionchange: Handler = null;
  readonly disk: FakeDisk;
  readonly name: string;
  readonly life: TabLife;
  private readonly generation: number;
  private readonly open: FakeTransaction[];

  constructor(disk: FakeDisk, name: string, generation: number, open: FakeTransaction[], life: TabLife) {
    this.disk = disk;
    this.name = name;
    this.generation = generation;
    this.open = open;
    this.life = life;
  }

  alive(): boolean {
    return this.disk.generation === this.generation && !this.life.closed;
  }

  shape(name: string): Shape {
    const shape = this.disk.databases.get(this.name)?.stores.get(name);
    if (shape === undefined) {
      throw refusal("NotFoundError", `no store ${name}`);
    }
    return shape;
  }

  get objectStoreNames(): string[] & { contains: (name: string) => boolean } {
    const names = [...(this.disk.databases.get(this.name)?.stores.keys() ?? [])];
    return Object.assign(names, { contains: (name: string) => names.includes(name) });
  }

  createObjectStore(name: string, options?: { keyPath: string }): { createIndex: (index: string, path: Path) => void } {
    const shape: Shape = { keyPath: options?.keyPath ?? null, indexes: new Map(), rows: new Map() };
    this.disk.databases.get(this.name)?.stores.set(name, shape);
    return { createIndex: (index, path) => void shape.indexes.set(index, path) };
  }

  transaction(names: string | string[], mode = "readonly", options: { durability?: string } = {}): FakeTransaction {
    const scope = Array.isArray(names) ? [...names] : [names];
    for (const name of scope) {
      this.shape(name);
    }
    const transaction = new FakeTransaction(this, scope, mode, options.durability ?? "default");
    if (this.alive()) {
      this.open.push(transaction);
    }
    return transaction;
  }

  pump(): void {
    for (const [index, transaction] of this.open.entries()) {
      const blocked = this.open
        .slice(0, index)
        .some((earlier) => (earlier.mode === "readwrite" || transaction.mode === "readwrite") && earlier.names.some((name) => transaction.names.includes(name)));
      if (!transaction.started && !transaction.active && !blocked) {
        transaction.started = true;
        transaction.step();
      }
    }
  }

  finish(transaction: FakeTransaction): void {
    const index = this.open.indexOf(transaction);
    if (index >= 0) {
      this.open.splice(index, 1);
    }
    this.pump();
  }

  close(): void {
    this.onversionchange = null;
    this.disk.holders.set(this.name, (this.disk.holders.get(this.name) ?? 1) - 1);
  }
}

const queues = new WeakMap<FakeDisk, Map<string, FakeTransaction[]>>();

function queueOf(disk: FakeDisk, name: string, generation: number): FakeTransaction[] {
  const all = queues.get(disk) ?? new Map<string, FakeTransaction[]>();
  queues.set(disk, all);
  const key = `${generation}:${name}`;
  const queue = all.get(key) ?? [];
  all.set(key, queue);
  return queue;
}

export function closeTab(disk: FakeDisk, life: TabLife): void {
  life.closed = true;
  for (const queue of queues.get(disk)?.values() ?? []) {
    const left = queue.filter((transaction) => transaction.database.life !== life);
    queue.splice(0, queue.length, ...left);
    left[0]?.database.pump();
  }
}

type FakeFactory = {
  open: (name: string, version?: number) => FakeRequest;
  deleteDatabase: (name: string) => FakeRequest;
  databases: () => Promise<{ name: string; version: number }[]>;
};

export function fakeIndexedDb(disk: FakeDisk, life: TabLife = { closed: false }): FakeFactory {
  const generation = disk.generation;
  return {
    async databases() {
      return [...disk.databases].map(([name, { version }]) => ({ name, version }));
    },
    deleteDatabase(name) {
      const request = new FakeRequest();
      const attempt = (): void => {
        if (disk.generation !== generation || life.closed) {
          return;
        }
        if (disk.refuseDelete?.(name) === true) {
          request.error = refusal("UnknownError", "refused");
          request.onerror?.();
          return;
        }
        if ((disk.holders.get(name) ?? 0) > 0) {
          setImmediate(attempt);
          return;
        }
        disk.databases.delete(name);
        disk.flush();
        request.onsuccess?.();
      };
      setImmediate(attempt);
      return request;
    },
    open(name, wanted) {
      const request = new FakeRequest();
      setImmediate(() => {
        if (disk.generation !== generation || life.closed) {
          return;
        }
        if (disk.refuseOpen?.(name) === true) {
          request.error = refusal("UnknownError", "refused");
          request.onerror?.();
          return;
        }
        const known = disk.databases.get(name);
        const version = wanted ?? known?.version ?? 1;
        if (known !== undefined && known.version > version) {
          request.error = refusal("VersionError", "the stored version is higher");
          request.onerror?.();
          return;
        }
        request.result = new FakeDatabase(disk, name, generation, queueOf(disk, name, generation), life);
        if (known === undefined || known.version < version) {
          disk.databases.set(name, { version, stores: known?.stores ?? new Map() });
          let aborted = false;
          request.transaction = { abort: () => (aborted = true) };
          request.onupgradeneeded?.();
          if (aborted) {
            disk.databases.delete(name);
            request.error = refusal("AbortError", "aborted");
            setImmediate(() => request.onerror?.());
            return;
          }
        }
        disk.holders.set(name, (disk.holders.get(name) ?? 0) + 1);
        afterMicrotasks(() => setImmediate(() => request.onsuccess?.()));
      });
      return request;
    },
  };
}

export function mountIndexedDb(disk: FakeDisk, life?: TabLife): void {
  Object.defineProperty(globalThis, "indexedDB", { configurable: true, value: fakeIndexedDb(disk, life) });
}
