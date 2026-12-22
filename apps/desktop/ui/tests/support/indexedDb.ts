type Key = string | number;
type Path = string | string[];
type Row = Record<string, unknown>;
type Shape = { keyPath: string; indexes: Map<string, Path>; rows: Map<string, Row> };
type Handler = (() => void) | null;

export type DiskCommit = { database: string; stores: string[]; writes: number; durability: string };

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

export class FakeDisk {
  readonly databases = new Map<string, { version: number; stores: Map<string, Shape> }>();
  readonly commits: DiskCommit[] = [];
  refusePut: ((store: string, row: Row) => boolean) | null = null;
  refuseCommit: ((stores: readonly string[]) => boolean) | null = null;
  refuseOpen: ((database: string) => boolean) | null = null;
  generation = 0;
  private cutAt: number | null = null;

  cutAfter(commits: number): void {
    this.cutAt = this.commits.length + commits;
    this.settleCut();
  }

  powerOff(): void {
    this.generation += 1;
    this.cutAt = null;
  }

  committed(entry: DiskCommit): void {
    this.commits.push(entry);
    this.settleCut();
  }

  rows(database: string, store: string): Row[] {
    return [...(this.databases.get(database)?.stores.get(store)?.rows.values() ?? [])].map((row) => structuredClone(row));
  }

  seed(database: string, version: number, stores: Record<string, { keyPath: string; indexes?: Record<string, Path>; rows: Row[] }>): void {
    this.databases.set(database, {
      version,
      stores: new Map(
        Object.entries(stores).map(([name, store]) => [
          name,
          {
            keyPath: store.keyPath,
            indexes: new Map(Object.entries(store.indexes ?? {})),
            rows: new Map(store.rows.map((row) => [encoded(row[store.keyPath]), structuredClone(row)])),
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
    return this.store.transaction.place(() => this.matching(query).map((row) => row[this.store.shape.keyPath]));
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

  put(value: Row): FakeRequest {
    const row = structuredClone(value);
    return this.transaction.place(() => {
      if (this.transaction.database.disk.refusePut?.(this.name, row) === true) {
        throw refusal("QuotaExceededError", "quota exceeded");
      }
      const key = row[this.shape.keyPath];
      this.transaction.writable(this.name).set(encoded(key), row);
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
  private readonly generation: number;
  private readonly open: FakeTransaction[];

  constructor(disk: FakeDisk, name: string, generation: number, open: FakeTransaction[]) {
    this.disk = disk;
    this.name = name;
    this.generation = generation;
    this.open = open;
  }

  alive(): boolean {
    return this.disk.generation === this.generation;
  }

  shape(name: string): Shape {
    const shape = this.disk.databases.get(this.name)?.stores.get(name);
    if (shape === undefined) {
      throw refusal("NotFoundError", `no store ${name}`);
    }
    return shape;
  }

  get objectStoreNames(): { contains: (name: string) => boolean } {
    return { contains: (name) => this.disk.databases.get(this.name)?.stores.has(name) === true };
  }

  createObjectStore(name: string, options: { keyPath: string }): { createIndex: (index: string, path: Path) => void } {
    const shape: Shape = { keyPath: options.keyPath, indexes: new Map(), rows: new Map() };
    this.disk.databases.get(this.name)?.stores.set(name, shape);
    return { createIndex: (index, path) => void shape.indexes.set(index, path) };
  }

  transaction(names: string | string[], mode = "readonly", options: { durability?: string } = {}): FakeTransaction {
    const scope = Array.isArray(names) ? [...names] : [names];
    for (const name of scope) {
      this.shape(name);
    }
    const transaction = new FakeTransaction(this, scope, mode, options.durability ?? "default");
    this.open.push(transaction);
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

export function fakeIndexedDb(disk: FakeDisk): { open: (name: string, version?: number) => FakeRequest } {
  const generation = disk.generation;
  return {
    open(name, version = 1) {
      const request = new FakeRequest();
      setImmediate(() => {
        if (disk.generation !== generation) {
          return;
        }
        if (disk.refuseOpen?.(name) === true) {
          request.error = refusal("UnknownError", "refused");
          request.onerror?.();
          return;
        }
        const known = disk.databases.get(name);
        if (known !== undefined && known.version > version) {
          request.error = refusal("VersionError", "the stored version is higher");
          request.onerror?.();
          return;
        }
        request.result = new FakeDatabase(disk, name, generation, queueOf(disk, name, generation));
        if (known === undefined || known.version < version) {
          disk.databases.set(name, { version, stores: known?.stores ?? new Map() });
          request.onupgradeneeded?.();
        }
        afterMicrotasks(() => setImmediate(() => request.onsuccess?.()));
      });
      return request;
    },
  };
}

export function mountIndexedDb(disk: FakeDisk): void {
  Object.defineProperty(globalThis, "indexedDB", { configurable: true, value: fakeIndexedDb(disk) });
}
