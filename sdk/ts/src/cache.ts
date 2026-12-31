import { ALL_PERMISSIONS, Intents } from "./constants.ts";
import { shardIndex } from "./gateway.ts";
import { channelPermissions, layeredOverwrites } from "./permissions.ts";
import type { RcordApi } from "./routes.ts";
import type {
  Channel,
  ChannelDeletePayload,
  Guild,
  GuildCreatePayload,
  GuildMemberDetail,
  MemberAddPayload,
  MemberRemovePayload,
  MemberUpdate,
  ReadyPayload,
  Role,
  RoleDeletePayload,
  ShardId,
  Snowflake,
  VoiceState,
} from "./types.ts";

export interface CacheOptions {
  enabled?: boolean;
  maxGuilds?: number;
  maxChannels?: number;
  maxRoles?: number;
  maxMembers?: number;
  memberTtlMs?: number;
}

export class LruMap<K, V> {
  readonly max: number;
  #entries = new Map<K, V>();

  constructor(max: number) {
    if (!Number.isInteger(max) || max < 1) {
      throw new RangeError("an LRU map holds at least one entry");
    }
    this.max = max;
  }

  get size(): number {
    return this.#entries.size;
  }

  get(key: K): V | undefined {
    const value = this.#entries.get(key);
    if (value !== undefined) {
      this.#entries.delete(key);
      this.#entries.set(key, value);
    }
    return value;
  }

  peek(key: K): V | undefined {
    return this.#entries.get(key);
  }

  has(key: K): boolean {
    return this.#entries.has(key);
  }

  set(key: K, value: V): this {
    this.#entries.delete(key);
    this.#entries.set(key, value);
    while (this.#entries.size > this.max) {
      const oldest = this.#entries.keys().next();
      if (oldest.done === true) {
        break;
      }
      this.#entries.delete(oldest.value);
    }
    return this;
  }

  delete(key: K): boolean {
    return this.#entries.delete(key);
  }

  clear(): void {
    this.#entries.clear();
  }

  values(): V[] {
    return [...this.#entries.values()];
  }

  keys(): K[] {
    return [...this.#entries.keys()];
  }
}

interface CachedMember {
  detail: GuildMemberDetail;
  cachedAt: number;
}

function memberKey(guildId: Snowflake, userId: Snowflake): string {
  return `${guildId}:${userId}`;
}

export interface CacheStats {
  guilds: number;
  channels: number;
  roles: number;
  members: number;
  hits: number;
  misses: number;
}

export class BotCache {
  readonly enabled: boolean;
  readonly guilds: LruMap<Snowflake, Guild>;
  readonly channels: LruMap<Snowflake, Channel>;
  readonly roles: LruMap<Snowflake, Role>;
  readonly voiceStates: LruMap<string, VoiceState>;
  #members: LruMap<string, CachedMember>;
  #channelLists: LruMap<Snowflake, true>;
  #roleLists: LruMap<Snowflake, true>;
  #memberTtlMs: number;
  #trustMembers = false;
  #api: RcordApi;
  #hits = 0;
  #misses = 0;

  constructor(api: RcordApi, options: CacheOptions = {}) {
    this.#api = api;
    this.enabled = options.enabled !== false;
    const guilds = options.maxGuilds ?? 100;
    this.guilds = new LruMap(guilds);
    this.channels = new LruMap(options.maxChannels ?? 2_000);
    this.roles = new LruMap(options.maxRoles ?? 2_000);
    this.#members = new LruMap(options.maxMembers ?? 10_000);
    this.voiceStates = new LruMap(options.maxMembers ?? 10_000);
    this.#channelLists = new LruMap(guilds);
    this.#roleLists = new LruMap(guilds);
    this.#memberTtlMs = options.memberTtlMs ?? 60_000;
  }

  get stats(): CacheStats {
    return {
      guilds: this.guilds.size,
      channels: this.channels.size,
      roles: this.roles.size,
      members: this.#members.size,
      hits: this.#hits,
      misses: this.#misses,
    };
  }

  get tracksMembers(): boolean {
    return this.#trustMembers;
  }

  clear(): void {
    this.guilds.clear();
    this.channels.clear();
    this.roles.clear();
    this.#members.clear();
    this.voiceStates.clear();
    this.#channelLists.clear();
    this.#roleLists.clear();
  }

  #forgetShard(shard: ShardId): void {
    const guilds = new Set([
      ...this.guilds.keys(),
      ...this.channels.values().map((channel) => channel.guild_id),
      ...this.roles.values().map((role) => role.guild_id),
      ...[...this.#members.keys(), ...this.voiceStates.keys()].map((key) => key.slice(0, key.indexOf(":"))),
    ]);
    for (const guildId of guilds) {
      if (shardIndex(guildId, shard[1]) === shard[0]) {
        this.#dropGuild(guildId);
      }
    }
  }

  reset(ready: ReadyPayload): void {
    if (ready.shard === undefined) {
      this.clear();
    } else {
      this.#forgetShard(ready.shard);
    }
    this.#trustMembers = ((ready.application?.intents ?? 0) & Intents.GUILD_MEMBERS) !== 0;
    if (!this.enabled) {
      return;
    }
    for (const guild of ready.guilds) {
      this.guilds.set(guild.id, guild);
    }
    for (const state of ready.voice_states ?? []) {
      this.#voice(state);
    }
    if (ready.channels !== undefined) {
      for (const channel of ready.channels) {
        this.channels.set(channel.id, channel);
      }
      for (const guild of ready.guilds) {
        this.#channelLists.set(guild.id, true);
      }
    }
  }

  #dropGuild(guildId: Snowflake): void {
    this.guilds.delete(guildId);
    this.#channelLists.delete(guildId);
    this.#roleLists.delete(guildId);
    for (const channel of this.channels.values()) {
      if (channel.guild_id === guildId) {
        this.channels.delete(channel.id);
      }
    }
    for (const role of this.roles.values()) {
      if (role.guild_id === guildId) {
        this.roles.delete(role.id);
      }
    }
    for (const key of this.#members.keys()) {
      if (key.startsWith(`${guildId}:`)) {
        this.#members.delete(key);
      }
    }
    for (const key of this.voiceStates.keys()) {
      if (key.startsWith(`${guildId}:`)) {
        this.voiceStates.delete(key);
      }
    }
  }

  #voice(state: VoiceState): void {
    if (state.guild_id === null || state.guild_id === undefined) {
      return;
    }
    const key = memberKey(state.guild_id, state.user_id);
    if (state.channel_id === null) {
      this.voiceStates.delete(key);
    } else {
      this.voiceStates.set(key, state);
    }
  }

  apply(event: string, data: unknown): void {
    if (!this.enabled || typeof data !== "object" || data === null) {
      return;
    }
    switch (event) {
      case "GUILD_CREATE": {
        const created = data as GuildCreatePayload;
        this.guilds.set(created.guild.id, created.guild);
        if (created.channels !== undefined) {
          for (const channel of created.channels) {
            this.channels.set(channel.id, channel);
          }
          this.#channelLists.set(created.guild.id, true);
        }
        for (const state of created.voice_states ?? []) {
          this.#voice(state);
        }
        return;
      }
      case "VOICE_STATE_UPDATE":
        this.#voice(data as VoiceState);
        return;
      case "GUILD_UPDATE": {
        const guild = data as Guild;
        this.guilds.set(guild.id, guild);
        return;
      }
      case "GUILD_DELETE":
        this.#dropGuild((data as { id: Snowflake }).id);
        return;
      case "CHANNEL_CREATE":
      case "CHANNEL_UPDATE": {
        const channel = data as Channel;
        this.channels.set(channel.id, channel);
        return;
      }
      case "CHANNEL_DELETE": {
        const removed = data as ChannelDeletePayload;
        this.channels.delete(removed.id);
        for (const channel of this.channels.values()) {
          if (channel.parent_id === removed.id) {
            this.channels.set(channel.id, { ...channel, parent_id: null });
          }
        }
        return;
      }
      case "GUILD_ROLE_CREATE":
      case "GUILD_ROLE_UPDATE": {
        const role = data as Role;
        this.roles.set(role.id, role);
        return;
      }
      case "GUILD_ROLE_DELETE": {
        const removed = data as RoleDeletePayload;
        this.roles.delete(removed.role_id);
        for (const key of this.#members.keys()) {
          const cached = this.#members.peek(key);
          if (cached !== undefined && key.startsWith(`${removed.guild_id}:`) && cached.detail.role_ids.includes(removed.role_id)) {
            cached.detail = { ...cached.detail, role_ids: cached.detail.role_ids.filter((id) => id !== removed.role_id) };
          }
        }
        return;
      }
      case "GUILD_MEMBER_ADD": {
        const added = data as MemberAddPayload;
        this.#members.set(memberKey(added.guild_id, added.user.id), { detail: { user: added.user, role_ids: [] }, cachedAt: Date.now() });
        return;
      }
      case "GUILD_MEMBER_UPDATE": {
        const update = data as MemberUpdate;
        const cached = this.#members.peek(memberKey(update.guild_id, update.user_id));
        if (cached !== undefined) {
          const { timed_out_until: _previous, ...rest } = cached.detail;
          cached.detail = {
            ...rest,
            role_ids: [...update.role_ids],
            ...(update.communication_disabled_until === undefined ? {} : { timed_out_until: update.communication_disabled_until }),
          };
          cached.cachedAt = Date.now();
        }
        return;
      }
      case "GUILD_MEMBER_PROFILE_UPDATE": {
        const profile = data as { guild_id: Snowflake; user_id: Snowflake; nick?: string | null };
        const cached = this.#members.peek(memberKey(profile.guild_id, profile.user_id));
        if (cached !== undefined) {
          const { nick: _previous, ...rest } = cached.detail;
          cached.detail = typeof profile.nick === "string" ? { ...rest, nick: profile.nick } : rest;
        }
        return;
      }
      case "GUILD_MEMBER_REMOVE": {
        const removed = data as MemberRemovePayload;
        this.#members.delete(memberKey(removed.guild_id, removed.user_id));
        this.voiceStates.delete(memberKey(removed.guild_id, removed.user_id));
        return;
      }
      case "GUILD_BAN_ADD": {
        const banned = data as { guild_id: Snowflake; user: { id: Snowflake } };
        this.#members.delete(memberKey(banned.guild_id, banned.user.id));
        return;
      }
      default:
        return;
    }
  }

  getGuild(guildId: Snowflake): Guild | undefined {
    return this.guilds.peek(guildId);
  }

  getChannel(channelId: Snowflake): Channel | undefined {
    return this.channels.peek(channelId);
  }

  getRole(roleId: Snowflake): Role | undefined {
    return this.roles.peek(roleId);
  }

  getMember(guildId: Snowflake, userId: Snowflake): GuildMemberDetail | undefined {
    const cached = this.#members.peek(memberKey(guildId, userId));
    if (cached === undefined || !this.#fresh(cached)) {
      return undefined;
    }
    return cached.detail;
  }

  #fresh(cached: CachedMember): boolean {
    return this.#trustMembers || Date.now() - cached.cachedAt < this.#memberTtlMs;
  }

  #hit<T>(value: T | undefined): value is T {
    if (value === undefined) {
      this.#misses += 1;
      return false;
    }
    this.#hits += 1;
    return true;
  }

  async guild(guildId: Snowflake): Promise<Guild> {
    const cached = this.enabled ? this.guilds.get(guildId) : undefined;
    if (this.#hit(cached)) {
      return cached;
    }
    const fetched = await this.#api.guild(guildId);
    if (this.enabled) {
      this.guilds.set(fetched.id, fetched);
    }
    return fetched;
  }

  async channel(channelId: Snowflake): Promise<Channel> {
    const cached = this.enabled ? this.channels.get(channelId) : undefined;
    if (this.#hit(cached)) {
      return cached;
    }
    const fetched = await this.#api.channel(channelId);
    if (this.enabled) {
      this.channels.set(fetched.id, fetched);
    }
    return fetched;
  }

  async guildChannels(guildId: Snowflake): Promise<Channel[]> {
    if (this.enabled && this.#channelLists.has(guildId)) {
      this.#hits += 1;
      return this.channels.values().filter((channel) => channel.guild_id === guildId).sort((a, b) => a.position - b.position);
    }
    this.#misses += 1;
    const fetched = await this.#api.channels(guildId);
    if (this.enabled) {
      for (const channel of fetched) {
        this.channels.set(channel.id, channel);
      }
      this.#channelLists.set(guildId, true);
    }
    return fetched;
  }

  async guildRoles(guildId: Snowflake): Promise<Role[]> {
    if (this.enabled && this.#roleLists.has(guildId)) {
      this.#hits += 1;
      return this.roles.values().filter((role) => role.guild_id === guildId).sort((a, b) => a.position - b.position);
    }
    this.#misses += 1;
    const fetched = await this.#api.roles(guildId);
    if (this.enabled) {
      for (const role of fetched) {
        this.roles.set(role.id, role);
      }
      this.#roleLists.set(guildId, true);
    }
    return fetched;
  }

  async role(guildId: Snowflake, roleId: Snowflake): Promise<Role | undefined> {
    const cached = this.enabled ? this.roles.get(roleId) : undefined;
    if (this.#hit(cached)) {
      return cached;
    }
    const roles = await this.guildRoles(guildId);
    return roles.find((role) => role.id === roleId);
  }

  async member(guildId: Snowflake, userId: Snowflake): Promise<GuildMemberDetail> {
    const cached = this.enabled ? this.#members.get(memberKey(guildId, userId)) : undefined;
    if (cached !== undefined && this.#fresh(cached)) {
      this.#hits += 1;
      return cached.detail;
    }
    this.#misses += 1;
    const fetched = await this.#api.member(guildId, userId);
    if (this.enabled) {
      this.#members.set(memberKey(guildId, userId), { detail: fetched, cachedAt: Date.now() });
    }
    return fetched;
  }

  voiceState(guildId: Snowflake, userId: Snowflake): VoiceState | undefined {
    return this.voiceStates.peek(memberKey(guildId, userId));
  }

  voiceChannelOf(guildId: Snowflake, userId: Snowflake): Snowflake | null {
    return this.voiceState(guildId, userId)?.channel_id ?? null;
  }

  voiceMembers(channelId: Snowflake): VoiceState[] {
    return this.voiceStates.values().filter((state) => state.channel_id === channelId);
  }

  async memberChannelPermissions(channelId: Snowflake, userId: Snowflake): Promise<number> {
    const channel = await this.channel(channelId);
    const parent = channel.parent_id === null || channel.parent_id === undefined ? null : await this.channel(channel.parent_id).catch(() => null);
    const [base, member] = await Promise.all([this.memberPermissions(channel.guild_id, userId), this.member(channel.guild_id, userId)]);
    const overwrites = layeredOverwrites(parent?.permission_overwrites ?? [], channel.permission_overwrites ?? []);
    return channelPermissions({ guildId: channel.guild_id, userId, roleIds: member.role_ids, base }, overwrites);
  }

  async memberPermissions(guildId: Snowflake, userId: Snowflake): Promise<number> {
    const [guild, member, roles] = await Promise.all([this.guild(guildId), this.member(guildId, userId), this.guildRoles(guildId)]);
    if (guild.owner_id === userId) {
      return ALL_PERMISSIONS;
    }
    let granted = 0;
    for (const role of roles) {
      if (role.id === guildId || member.role_ids.includes(role.id)) {
        granted |= role.permissions;
      }
    }
    return granted;
  }
}
