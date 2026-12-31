import { RcordBot } from "./client.ts";
import type { RcordBotOptions } from "./client.ts";
import { CloseCode, Opcode } from "./constants.ts";
import { BuilderError, GatewayFatalError, RateLimitError, RcordNetworkError, ServerError } from "./errors.ts";
import { GatewayConnection, IdentifyGate, backoffDelay, shardIndex } from "./gateway.ts";
import type { GatewayHooks, GatewayLink, LinkOptions } from "./gateway.ts";
import type { GatewayBot, Guild, ReadyPayload, ShardId, Snowflake } from "./types.ts";

export type ShardStatus = "waiting" | "ready" | "reconnecting" | "stopped";

export interface ShardInfo {
  id: number;
  status: ShardStatus;
  latencyMs: number | null;
  guilds: number;
}

export interface ShardedBotOptions extends RcordBotOptions {
  shardCount: number;
  shardIds?: readonly number[];
  identifyIntervalMs?: number;
}

export interface AutoShardedOptions extends RcordBotOptions {
  shardCount?: number;
  identifyIntervalMs?: number;
}

interface Plan {
  count: number | null;
  ids: readonly number[] | null;
  intervalMs: number;
}

interface ShardSlot {
  id: number;
  status: ShardStatus;
  guilds: Set<Snowflake>;
  ready: ReadyPayload | null;
  connection: GatewayConnection;
}

const IDENTIFY_INTERVAL_MS = 5_250;
const LARGE_CACHE = { maxGuilds: 10_000, maxChannels: 100_000, maxRoles: 100_000, maxMembers: 50_000 } as const;

function checkedPlan(count: number, ids: readonly number[] | undefined): readonly number[] {
  if (!Number.isInteger(count) || count < 1) {
    throw new BuilderError("shardCount is a whole number, 1 or more");
  }
  const wanted = ids ?? Array.from({ length: count }, (_, id) => id);
  const valid = wanted.every((id) => Number.isInteger(id) && id >= 0 && id < count);
  if (wanted.length === 0 || !valid || new Set(wanted).size !== wanted.length) {
    throw new BuilderError(`shardIds holds distinct whole numbers from 0 to ${count - 1}`);
  }
  return wanted;
}

class ShardGroup implements GatewayLink {
  #options: LinkOptions;
  #hooks: GatewayHooks;
  #plan: Plan;
  #shards = new Map<number, ShardSlot>();
  #count = 0;
  #running = false;
  #run = 0;
  #announced = false;
  #carrier: number | null = null;

  constructor(options: LinkOptions, hooks: GatewayHooks, plan: Plan) {
    this.#options = options;
    this.#hooks = hooks;
    this.#plan = plan;
  }

  get count(): number {
    return this.#count;
  }

  get infos(): ShardInfo[] {
    return [...this.#shards.values()].map((slot) => ({
      id: slot.id,
      status: slot.status,
      latencyMs: slot.connection.latencyMs,
      guilds: slot.guilds.size,
    }));
  }

  get sessionId(): string | null {
    return null;
  }

  get latencyMs(): number | null {
    const known = this.infos.map((shard) => shard.latencyMs).filter((latency) => latency !== null);
    return known.length === 0 ? null : Math.round(known.reduce((sum, latency) => sum + latency, 0) / known.length);
  }

  get connected(): boolean {
    return [...this.#shards.values()].some((slot) => slot.status === "ready" && slot.connection.connected);
  }

  connectedFor(guildId: Snowflake): boolean {
    const slot = this.#slotOf(guildId);
    return slot !== undefined && slot.status === "ready" && slot.connection.connected;
  }

  #slotOf(guildId: Snowflake): ShardSlot | undefined {
    return this.#count === 0 ? undefined : this.#shards.get(shardIndex(guildId, this.#count));
  }

  send(op: number, data: unknown, guildId?: Snowflake): boolean {
    if (guildId !== undefined) {
      return this.connectedFor(guildId) && this.#slotOf(guildId)?.connection.send(op, data) === true;
    }
    if (op !== Opcode.PRESENCE_UPDATE) {
      return false;
    }
    const current = this.#carrier === null ? undefined : this.#shards.get(this.#carrier);
    const carrier = [current, ...this.#shards.values()].find((slot) => slot?.status === "ready" && slot.connection.connected);
    this.#carrier = carrier?.id ?? null;
    return carrier?.connection.send(op, data) === true;
  }

  connect(): void {
    if (this.#running) {
      return;
    }
    this.#running = true;
    this.#announced = false;
    const run = (this.#run += 1);
    this.#prepare(run).catch((error: unknown) => {
      if (this.#run !== run) {
        return;
      }
      this.stop();
      if (error instanceof GatewayFatalError) {
        this.#hooks.fatal(error);
      } else {
        this.#hooks.refused(error instanceof Error ? error : new Error(String(error)));
      }
    });
  }

  async #advice(run: number): Promise<GatewayBot | null> {
    for (let attempt = 0; this.#run === run; attempt += 1) {
      try {
        const advice = await this.#hooks.advice();
        return this.#run === run ? advice : null;
      } catch (error) {
        if (!(error instanceof RcordNetworkError || error instanceof ServerError || error instanceof RateLimitError)) {
          throw error;
        }
        const delay = backoffDelay(attempt, this.#options.backoff);
        this.#options.logger.warn(`the instance does not say how many shards to start (${error.message}), retrying in ${delay} ms`);
        await new Promise((resolve) => setTimeout(resolve, delay));
      }
    }
    return null;
  }

  async #prepare(run: number): Promise<void> {
    const advice = await this.#advice(run);
    if (advice === null) {
      return;
    }
    const count = this.#plan.count ?? advice.shards;
    const ids = checkedPlan(count, this.#plan.ids ?? undefined);
    this.#checkBudget(advice, ids.length);
    this.#count = count;
    this.#shards.clear();
    const gate = new IdentifyGate(advice.session_start_limit.max_concurrency, this.#plan.intervalMs);
    for (const id of ids) {
      this.#shards.set(id, this.#slot([id, count], gate));
    }
    for (const slot of [...this.#shards.values()]) {
      slot.connection.connect();
    }
  }

  #checkBudget(advice: GatewayBot, wanted: number): void {
    const limit = advice.session_start_limit;
    if (limit.remaining < wanted) {
      const wait = Math.ceil(limit.reset_after / 1_000);
      throw new GatewayFatalError(`${wanted} shard(s) to start but ${limit.remaining} session start(s) left: retry in ${wait} s`, null);
    }
  }

  #slot(shard: ShardId, gate: IdentifyGate): ShardSlot {
    const id = shard[0];
    const connection = new GatewayConnection({
      ...this.#options,
      shard,
      gate,
      onDispatch: (event, data) => this.#dispatch(id, event, data),
      onFatal: (error) => this.#failed(id, error),
      onDisconnect: (code, reason) => this.#lost(id, code, reason),
    });
    return { id, status: "waiting", guilds: new Set(), ready: null, connection };
  }

  #covers(id: number): (guildId: Snowflake) => boolean {
    return (guildId) => shardIndex(guildId, this.#count) === id;
  }

  #dispatch(id: number, event: string, data: unknown): void {
    const slot = this.#shards.get(id);
    if (slot === undefined) {
      return;
    }
    const shard: ShardId = [id, this.#count];
    if (event === "READY") {
      const ready = data as ReadyPayload;
      slot.status = "ready";
      slot.guilds = new Set(ready.guilds.map((guild: Guild) => guild.id));
      if (!this.#announced) {
        slot.ready = ready;
      }
      this.#hooks.shardReady({ ...ready, shard });
      this.#restore(id);
      this.#hooks.emit("SHARD_READY", { shard, ready });
      this.#settle();
      return;
    }
    if (event === "RESUMED") {
      slot.status = "ready";
      this.#restore(id);
      this.#hooks.emit("SHARD_RESUMED", { shard });
      this.#hooks.emit("RESUMED", data);
      return;
    }
    if (event === "GUILD_CREATE") {
      slot.guilds.add((data as { guild: { id: Snowflake } }).guild.id);
    } else if (event === "GUILD_DELETE") {
      slot.guilds.delete((data as { id: Snowflake }).id);
    }
    this.#hooks.dispatch(event, data);
  }

  #restore(id: number): void {
    this.#hooks.restored(this.#covers(id));
    if (this.#carrier === null || this.#carrier === id) {
      this.#hooks.restorePresence();
    }
  }

  #lost(id: number, code: number, reason: string): void {
    const slot = this.#shards.get(id);
    if (slot === undefined) {
      return;
    }
    if (slot.status === "ready") {
      slot.status = "reconnecting";
    }
    this.#hooks.lost(this.#covers(id));
    if (this.#carrier === id) {
      this.#carrier = null;
      this.#hooks.restorePresence();
    }
    this.#hooks.emit("SHARD_DISCONNECT", { shard: [id, this.#count], code, reason });
  }

  #failed(id: number, error: GatewayFatalError): void {
    if (!this.#running) {
      return;
    }
    const slot = this.#shards.get(id);
    if (slot !== undefined) {
      slot.status = "stopped";
      slot.guilds.clear();
      slot.ready = null;
    }
    const alone = error.closeCode === CloseCode.SHARD_REFUSED || error.closeCode === CloseCode.SHARD_REPLACED;
    const remaining = [...this.#shards.values()].some((other) => other.status !== "stopped");
    if (!alone || !remaining) {
      this.stop();
      this.#hooks.fatal(error);
      return;
    }
    this.#options.logger.error(`shard ${id} stopped, the others go on: ${error.message}`);
    this.#hooks.emit("SHARD_ERROR", { shard: [id, this.#count], error });
    this.#settle();
  }

  #settle(): void {
    const slots = [...this.#shards.values()];
    if (this.#announced || slots.some((slot) => slot.ready === null && slot.status !== "stopped")) {
      return;
    }
    const listed = slots.map((slot) => slot.ready).filter((ready) => ready !== null);
    const first = listed[0];
    if (first === undefined) {
      return;
    }
    this.#announced = true;
    for (const slot of slots) {
      slot.ready = null;
    }
    const { shard: _shard, ...whole } = first;
    this.#hooks.ready({
      ...whole,
      guilds: listed.flatMap((ready) => ready.guilds),
      channels: listed.flatMap((ready) => ready.channels ?? []),
      voice_states: listed.flatMap((ready) => ready.voice_states ?? []),
    });
  }

  stop(): void {
    this.#running = false;
    this.#run += 1;
    this.#carrier = null;
    for (const slot of this.#shards.values()) {
      slot.status = "stopped";
      slot.connection.stop();
    }
  }
}

function withLargeCache<T extends RcordBotOptions>(options: T): T {
  return options.cache === false ? options : { ...options, cache: { ...LARGE_CACHE, ...options.cache } };
}

export class ShardedBotClient extends RcordBot {
  #group: ShardGroup;

  constructor(options: ShardedBotOptions | AutoShardedOptions) {
    const count = options.shardCount ?? null;
    const ids = "shardIds" in options && options.shardIds !== undefined ? options.shardIds : null;
    if (count !== null) {
      checkedPlan(count, ids ?? undefined);
    }
    const plan: Plan = { count, ids, intervalMs: options.identifyIntervalMs ?? IDENTIFY_INTERVAL_MS };
    let group: ShardGroup | null = null;
    super(withLargeCache(options), (link, hooks) => {
      group = new ShardGroup(link, hooks, plan);
      return group;
    });
    if (group === null) {
      throw new TypeError("the shards could not be prepared");
    }
    this.#group = group;
  }

  get shardCount(): number {
    return this.#group.count;
  }

  get shards(): ShardInfo[] {
    return this.#group.infos;
  }

  get latencies(): Map<number, number | null> {
    return new Map(this.#group.infos.map((shard) => [shard.id, shard.latencyMs]));
  }

  shardOf(guildId: Snowflake): number {
    if (this.#group.count === 0) {
      throw new Error("the number of shards is known once start() has asked the server");
    }
    return shardIndex(guildId, this.#group.count);
  }
}

export class AutoShardedClient extends ShardedBotClient {
  constructor(options: AutoShardedOptions) {
    super(options);
  }
}
