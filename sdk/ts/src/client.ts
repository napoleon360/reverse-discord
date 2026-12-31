import { ContextMenuCommandBuilder, Limits as ProtocolLimits, SlashCommandBuilder, validateCommands } from "./builders.ts";
import { BotCache, LruMap } from "./cache.ts";
import type { CacheOptions } from "./cache.ts";
import { DEFAULT_INTENTS, Opcode, gatewayUrlOf, requireSecureTransport } from "./constants.ts";
import { BuilderError, GatewayFatalError, NotFoundError, VoiceError } from "./errors.ts";
import { GatewayConnection } from "./gateway.ts";
import type { BackoffOptions, GatewayLink, GuildFilter, LinkFactory, LinkOptions, SocketFactory } from "./gateway.ts";
import { Interaction, messageBody, messageParts } from "./interaction.ts";
import type { MessageInput } from "./interaction.ts";
import { RestClient } from "./rest.ts";
import type { FetchLike, RestOptions } from "./rest.ts";
import { InteractionRouter } from "./router.ts";
import type { Cog, RouterMessages } from "./router.ts";
import { RcordApi } from "./routes.ts";
import type { AuditOptions, BanOptions, ReasonInput } from "./routes.ts";
import { timeoutSeconds } from "./time.ts";
import type { DurationInput } from "./time.ts";
import { VoiceConnection, VoiceSession } from "./voice.ts";
import type { VoiceConnectionOptions, VoiceDriver, VoiceSocketFactory } from "./voice.ts";
import type {
  ApplicationCommand,
  AuditActionType,
  AuditLogEntry,
  Channel,
  ChannelKind,
  ChannelPermissionOverwrite,
  CommandSpec,
  DmChannel,
  DmMessage,
  PermissionOverwrite,
  Role,
  UpdateChannel,
  GatewayEventName,
  GatewayEvents,
  GuildBan,
  GuildMemberDetail,
  InteractionPayload,
  Logger,
  MemberUpdate,
  Message,
  PresenceUpdate,
  ReactionSummary,
  ReadyPayload,
  Snowflake,
  Thread,
  User,
  VoiceServerUpdate,
  VoiceState,
  VoiceStateRefused,
  BulkDeleteResult,
} from "./types.ts";

export interface RcordBotOptions {
  token: string;
  baseUrl: string;
  intents?: number;
  gatewayUrl?: string;
  createSocket?: SocketFactory;
  fetch?: FetchLike;
  backoff?: BackoffOptions;
  logger?: Logger;
  createVoiceSocket?: VoiceSocketFactory;
  cache?: CacheOptions | false;
  rest?: Omit<RestOptions, "baseUrl" | "token" | "fetch" | "allowInsecure">;
  router?: Partial<RouterMessages>;
  syncCommands?: boolean;
  allowInsecure?: boolean;
  clock?: () => number;
}

export type UserLike = Snowflake | { id: Snowflake } | { user: { id: Snowflake } };

export type OverwriteTargetInput = Snowflake | Role | User | GuildMemberDetail | { id: Snowflake; type: "role" | "member" | 0 | 1 };

export interface PermissionChange extends AuditOptions {
  allow?: number;
  deny?: number;
  type?: "role" | "member";
}

export interface AuditLogFilter {
  user?: UserLike;
  action?: AuditActionType;
  target?: UserLike;
  limit?: number | null;
  before?: Snowflake;
  after?: Snowflake;
  pageSize?: number;
}

export type AuditLogItem = AuditLogEntry & { actor: User | null };

export interface VoiceChannelOptions extends AuditOptions {
  parentId?: Snowflake;
  userLimit?: number;
  position?: number;
}

export interface CategoryOptions extends AuditOptions {
  position?: number;
}

export function idOf(target: UserLike): Snowflake {
  if (typeof target === "string") {
    return target;
  }
  return "user" in target ? target.user.id : target.id;
}

function typedOverwrite(overwrite: PermissionOverwrite): ChannelPermissionOverwrite {
  return { id: overwrite.id, type: overwrite.type === 0 ? "role" : "member", allow: overwrite.allow, deny: overwrite.deny };
}

const AUDIT_PAGE = 100;

export type Listener<T> = (value: T) => void | Promise<void>;

export const consoleLogger: Logger = {
  info: (message) => console.log(`[rcord-bot] ${message}`),
  warn: (message) => console.warn(`[rcord-bot] ${message}`),
  error: (message) => console.error(`[rcord-bot] ${message}`),
};

export const silentLogger: Logger = {
  info: () => undefined,
  warn: () => undefined,
  error: () => undefined,
};

export type SendInput = string | (MessageInput & { replyTo?: Snowflake; silent?: boolean });

export class RcordBot {
  readonly rest: RestClient;
  readonly api: RcordApi;
  readonly cache: BotCache;
  readonly commands: InteractionRouter<RcordBot>;
  readonly logger: Logger;
  user: User | null = null;
  applicationId: Snowflake | null = null;
  intents = 0;
  #gateway: GatewayLink;
  #listeners = new Map<string, Array<Listener<unknown>>>();
  #interactions: Array<Listener<Interaction>> = [];
  #fatal: Array<Listener<GatewayFatalError>> = [];
  #started: { resolve: () => void; reject: (error: Error) => void } | null = null;
  #voice = new Map<Snowflake, VoiceConnection>();
  #cogs = new Map<string, Cog<RcordBot>>();
  #cogListeners = new Map<string, Array<[string, Listener<never>]>>();
  #presence: PresenceUpdate | null = null;
  #createVoiceSocket: VoiceSocketFactory | undefined;
  #token: string;
  #syncOnReady: boolean;
  #synced = false;
  #readyOnce = false;
  #clock: () => number;
  #dms = new LruMap<Snowflake, Snowflake>(1_000);

  constructor(options: RcordBotOptions, createLink?: LinkFactory) {
    const token = options.token.trim();
    if (token === "") {
      throw new TypeError("a bot token is required");
    }
    this.logger = options.logger ?? consoleLogger;
    this.#token = token;
    this.#createVoiceSocket = options.createVoiceSocket;
    this.#syncOnReady = options.syncCommands === true;
    this.#clock = options.clock ?? Date.now;
    this.rest = new RestClient({
      ...(options.rest ?? {}),
      baseUrl: options.baseUrl,
      token,
      allowInsecure: options.allowInsecure === true,
      ...(options.fetch === undefined ? {} : { fetch: options.fetch }),
    });
    this.api = new RcordApi(this.rest);
    this.cache = new BotCache(this.api, options.cache === false ? { enabled: false } : (options.cache ?? {}));
    this.commands = new InteractionRouter<RcordBot>(options.router ?? {});
    const gatewayUrl = options.gatewayUrl ?? gatewayUrlOf(options.baseUrl);
    requireSecureTransport(gatewayUrl, options.allowInsecure === true);
    const link: LinkOptions = {
      url: gatewayUrl,
      token,
      intents: options.intents ?? DEFAULT_INTENTS,
      logger: this.logger,
      ...(options.createSocket === undefined ? {} : { createSocket: options.createSocket }),
      ...(options.backoff === undefined ? {} : { backoff: options.backoff }),
    };
    const dispatch = (event: string, data: unknown): void => this.#dispatch(event, data);
    const fatal = (error: GatewayFatalError): void => this.#failed(error);
    const lost = (covers: GuildFilter): void => this.#eachVoice(covers, (connection) => connection.gatewayLost());
    if (createLink === undefined) {
      this.#gateway = new GatewayConnection({ ...link, onDispatch: dispatch, onFatal: fatal, onDisconnect: () => lost(() => true) });
      return;
    }
    this.#gateway = createLink(link, {
      advice: () => this.api.gatewayBot(),
      dispatch,
      shardReady: (ready) => this.#identity(ready),
      restored: (covers) => this.#eachVoice(covers, (connection) => connection.gatewayRestored()),
      restorePresence: () => this.#restorePresence(),
      lost,
      emit: (event, data) => this.#emit(event, data),
      ready: (ready) => {
        this.logger.info(`connected as ${ready.user.username}`);
        this.#emit("READY", ready);
        this.#afterReady();
      },
      refused: (error) => this.#refused(error),
      fatal,
    });
  }

  get sessionId(): string | null {
    return this.#gateway.sessionId;
  }

  get latencyMs(): number | null {
    return this.#gateway.latencyMs;
  }

  get connected(): boolean {
    return this.#gateway.connected;
  }

  get cogs(): string[] {
    return [...this.#cogs.keys()];
  }

  on<E extends GatewayEventName>(event: E, listener: Listener<GatewayEvents[E]>): this;
  on(event: string, listener: Listener<unknown>): this;
  on(event: string, listener: Listener<never>): this {
    const listed = this.#listeners.get(event) ?? [];
    listed.push(listener as Listener<unknown>);
    this.#listeners.set(event, listed);
    return this;
  }

  off(event: string, listener: Listener<never>): this {
    const listed = this.#listeners.get(event);
    if (listed !== undefined) {
      this.#listeners.set(
        event,
        listed.filter((entry) => entry !== listener),
      );
    }
    return this;
  }

  once<E extends GatewayEventName>(event: E, listener: Listener<GatewayEvents[E]>): this {
    const wrapper: Listener<GatewayEvents[E]> = (value) => {
      this.off(event, wrapper);
      return listener(value);
    };
    return this.on(event, wrapper);
  }

  waitFor<E extends GatewayEventName>(
    event: E,
    predicate: (data: GatewayEvents[E]) => boolean = () => true,
    timeoutMs = 30_000,
  ): Promise<GatewayEvents[E]> {
    return new Promise((resolve, reject) => {
      const watcher: Listener<GatewayEvents[E]> = (value) => {
        if (predicate(value)) {
          clearTimeout(timer);
          this.off(event, watcher);
          resolve(value);
        }
      };
      const timer = setTimeout(() => {
        this.off(event, watcher);
        reject(new Error(`timed out waiting for ${event}`));
      }, timeoutMs);
      this.on(event, watcher);
    });
  }

  onReady(listener: Listener<ReadyPayload>): this {
    return this.on("READY", listener);
  }

  onMessage(listener: Listener<Message>): this {
    return this.on("MESSAGE_CREATE", listener);
  }

  onInteraction(listener: Listener<Interaction>): this {
    this.#interactions.push(listener);
    return this;
  }

  onFatal(listener: Listener<GatewayFatalError>): this {
    this.#fatal.push(listener);
    return this;
  }

  async addCog(cog: Cog<RcordBot>): Promise<this> {
    if (this.#cogs.has(cog.name)) {
      throw new BuilderError(`the cog ${cog.name} is already loaded`);
    }
    this.commands.addCog(cog);
    const listeners: Array<[string, Listener<never>]> = [];
    for (const subscription of cog.events ?? []) {
      const run = subscription.run as (data: unknown, bot: RcordBot) => void | Promise<void>;
      const listener: Listener<unknown> = (data) => run(data, this);
      this.on(subscription.event, listener);
      listeners.push([subscription.event, listener]);
    }
    this.#cogs.set(cog.name, cog);
    this.#cogListeners.set(cog.name, listeners);
    try {
      await cog.load?.(this);
    } catch (error) {
      this.#detach(cog.name);
      throw error;
    }
    return this;
  }

  #detach(name: string): void {
    this.commands.removeCog(name);
    for (const [event, listener] of this.#cogListeners.get(name) ?? []) {
      this.off(event, listener);
    }
    this.#cogListeners.delete(name);
    this.#cogs.delete(name);
  }

  async removeCog(name: string): Promise<boolean> {
    const cog = this.#cogs.get(name);
    if (cog === undefined) {
      return false;
    }
    this.#detach(name);
    await cog.unload?.(this);
    return true;
  }

  setPresence(presence: PresenceUpdate): boolean {
    this.#presence = { ...(this.#presence ?? {}), ...presence };
    return this.#gateway.send(Opcode.PRESENCE_UPDATE, presence);
  }

  #restorePresence(): void {
    if (this.#presence !== null) {
      this.#gateway.send(Opcode.PRESENCE_UPDATE, this.#presence);
    }
  }

  start(): Promise<void> {
    return new Promise((resolve, reject) => {
      this.#started = { resolve, reject };
      this.#gateway.connect();
    });
  }

  stop(): void {
    for (const connection of [...this.#voice.values()]) {
      connection.destroy();
    }
    this.#gateway.stop();
  }

  #eachVoice(covers: GuildFilter, act: (connection: VoiceConnection) => void): void {
    for (const connection of [...this.#voice.values()]) {
      if (covers(connection.guildId)) {
        act(connection);
      }
    }
  }

  #requireApplication(): Snowflake {
    if (this.applicationId === null) {
      throw new Error("the application id is known after READY: call this from onReady");
    }
    return this.applicationId;
  }

  registerCommands(commands: ReadonlyArray<CommandSpec | SlashCommandBuilder | ContextMenuCommandBuilder>, options: { guildId?: Snowflake } = {}): Promise<ApplicationCommand[]> {
    const specs = validateCommands(
      commands.map((command) => (command instanceof SlashCommandBuilder || command instanceof ContextMenuCommandBuilder ? command.toJSON() : command)),
    );
    return this.api.setCommands(this.#requireApplication(), specs, options.guildId);
  }

  async syncCommands(): Promise<ApplicationCommand[]> {
    const applicationId = this.#requireApplication();
    const scoped = this.commands.specs();
    const total = [...scoped.values()].reduce((sum, list) => sum + list.filter((spec) => (spec.type ?? 1) === 1).length, 0);
    if (total > ProtocolLimits.COMMANDS_PER_APPLICATION) {
      throw new BuilderError(`an application registers at most ${ProtocolLimits.COMMANDS_PER_APPLICATION} slash commands`);
    }
    const registered = await this.api.setCommands(applicationId, validateCommands(scoped.get(null) ?? []));
    for (const [guildId, specs] of scoped) {
      if (guildId !== null) {
        registered.push(...(await this.api.setCommands(applicationId, validateCommands(specs), guildId)));
      }
    }
    this.#synced = true;
    return registered;
  }

  async sendMessage(channelId: Snowflake, input: SendInput): Promise<Message> {
    const body = messageBody(input);
    const extra = typeof input === "string" ? {} : input;
    const parts = await messageParts(input);
    return this.api.sendMessage(
      channelId,
      {
        content: body.content,
        ...(body.embeds.length > 0 ? { embeds: body.embeds } : {}),
        ...(body.components.length > 0 ? { components: body.components } : {}),
        ...(body.flags === undefined ? {} : { flags: body.flags }),
        ...(extra.replyTo === undefined ? {} : { reply_to: extra.replyTo }),
        ...(extra.silent === true ? { silent: true } : {}),
        ...(parts.attachments === undefined ? {} : { attachments: parts.attachments }),
      },
      parts.files,
    );
  }

  async editMessage(channelId: Snowflake, messageId: Snowflake, input: string | MessageInput): Promise<Message> {
    if (typeof input === "string") {
      return this.api.editMessage(channelId, messageId, { content: input });
    }
    const parts = await messageParts(input, true);
    const body = messageBody(input);
    return this.api.editMessage(
      channelId,
      messageId,
      {
        ...(input.content === undefined ? {} : { content: input.content }),
        ...(input.embeds === undefined ? {} : { embeds: body.embeds }),
        ...(input.components === undefined ? {} : { components: body.components, ...(body.flags === undefined ? {} : { flags: body.flags }) }),
        ...(parts.attachments === undefined ? {} : { attachments: parts.attachments }),
      },
      parts.files,
    );
  }

  async openDm(user: UserLike): Promise<DmChannel> {
    const userId = idOf(user);
    const channel = await this.api.openDm(userId);
    this.#dms.set(userId, channel.id);
    return channel;
  }

  async sendDm(user: UserLike, input: string | { content: string }): Promise<DmMessage> {
    if (typeof input !== "string" && ("embeds" in input || "files" in input || "components" in input)) {
      throw new BuilderError("a bot sends text only in a direct message: no file, embed or component");
    }
    const content = typeof input === "string" ? input : input.content;
    if (content.trim() === "") {
      throw new BuilderError("a direct message needs some text");
    }
    const userId = idOf(user);
    const dmId = this.#dms.get(userId) ?? (await this.openDm(userId)).id;
    try {
      return await this.api.sendDmMessage(dmId, { content });
    } catch (error) {
      if (error instanceof NotFoundError) {
        this.#dms.delete(userId);
      }
      throw error;
    }
  }

  async #overwriteTarget(channelId: Snowflake, target: OverwriteTargetInput, wanted: "role" | "member" | undefined): Promise<{ id: Snowflake; type: "role" | "member" }> {
    if (typeof target !== "string") {
      if ("type" in target && !("username" in target)) {
        return { id: target.id, type: target.type === 0 || target.type === "role" ? "role" : "member" };
      }
      if ("user" in target) {
        return { id: target.user.id, type: "member" };
      }
      if ("permissions" in target && "position" in target) {
        return { id: target.id, type: "role" };
      }
      return { id: target.id, type: wanted ?? "member" };
    }
    if (wanted !== undefined) {
      return { id: target, type: wanted };
    }
    const channel = await this.cache.channel(channelId);
    if (target === channel.guild_id) {
      return { id: target, type: "role" };
    }
    const roles = await this.cache.guildRoles(channel.guild_id);
    return { id: target, type: roles.some((role) => role.id === target) ? "role" : "member" };
  }

  async setPermissions(channelId: Snowflake, target: OverwriteTargetInput, change: PermissionChange): Promise<ChannelPermissionOverwrite> {
    const resolved = await this.#overwriteTarget(channelId, target, change.type);
    const written = await this.api.setPermissions(
      channelId,
      resolved.id,
      { type: resolved.type === "role" ? 0 : 1, allow: change.allow ?? 0, deny: change.deny ?? 0 },
      change.reason === undefined ? {} : { reason: change.reason },
    );
    return typedOverwrite(written);
  }

  async removePermissions(channelId: Snowflake, target: OverwriteTargetInput, options: AuditOptions & { type?: "role" | "member" } = {}): Promise<void> {
    const resolved = await this.#overwriteTarget(channelId, target, options.type);
    await this.api.deletePermissions(channelId, resolved.id, options.reason === undefined ? {} : { reason: options.reason });
  }

  async permissionOverwrites(channelId: Snowflake): Promise<ChannelPermissionOverwrite[]> {
    const channel = await this.api.channel(channelId);
    return (channel.permission_overwrites ?? []).map(typedOverwrite);
  }

  async *auditLogs(guildId: Snowflake, filter: AuditLogFilter = {}): AsyncGenerator<AuditLogItem> {
    const limit = filter.limit === null ? Number.POSITIVE_INFINITY : (filter.limit ?? 100);
    if (!(limit >= 1)) {
      return;
    }
    const pageSize = filter.pageSize ?? AUDIT_PAGE;
    if (!Number.isInteger(pageSize) || pageSize < 1 || pageSize > AUDIT_PAGE) {
      throw new BuilderError(`an audit log page holds 1 to ${AUDIT_PAGE} entries`);
    }
    const ascending = filter.after !== undefined;
    let before = filter.before;
    let after = filter.after;
    let yielded = 0;
    while (yielded < limit) {
      const asked = Math.min(pageSize, limit - yielded);
      const page = await this.api.auditLogs(guildId, {
        limit: asked,
        ...(filter.user === undefined ? {} : { user_id: idOf(filter.user) }),
        ...(filter.action === undefined ? {} : { action_type: filter.action }),
        ...(filter.target === undefined ? {} : { target_id: idOf(filter.target) }),
        ...(before === undefined ? {} : { before }),
        ...(after === undefined ? {} : { after }),
      });
      const users = new Map(page.users.map((user) => [user.id, user]));
      for (const entry of page.entries) {
        yield { ...entry, actor: entry.actor_id === null ? null : (users.get(entry.actor_id) ?? null) };
        yielded += 1;
        if (yielded >= limit) {
          return;
        }
      }
      const last = page.entries.at(-1);
      if (last === undefined || page.entries.length < asked) {
        return;
      }
      if (ascending) {
        after = last.id;
      } else {
        before = last.id;
      }
    }
  }

  member(guildId: Snowflake, userId: Snowflake): Promise<GuildMemberDetail> {
    return this.cache.member(guildId, userId);
  }

  addRole(guildId: Snowflake, member: UserLike, roleId: Snowflake, options: AuditOptions = {}): Promise<void> {
    return this.api.addRole(guildId, idOf(member), roleId, options);
  }

  removeRole(guildId: Snowflake, member: UserLike, roleId: Snowflake, options: AuditOptions = {}): Promise<void> {
    return this.api.removeRole(guildId, idOf(member), roleId, options);
  }

  kick(guildId: Snowflake, member: UserLike, reason?: ReasonInput): Promise<void> {
    return this.api.kick(guildId, idOf(member), reason);
  }

  ban(guildId: Snowflake, member: UserLike, options: BanOptions = {}): Promise<GuildBan> {
    return this.api.ban(guildId, idOf(member), options);
  }

  unban(guildId: Snowflake, member: UserLike, options: AuditOptions = {}): Promise<void> {
    return this.api.unban(guildId, idOf(member), options);
  }

  async timeout(guildId: Snowflake, member: UserLike, duration: DurationInput | null, reason?: ReasonInput): Promise<MemberUpdate> {
    if (duration === null) {
      return this.untimeout(guildId, member, reason);
    }
    return this.api.timeout(guildId, idOf(member), timeoutSeconds(duration), reason);
  }

  async untimeout(guildId: Snowflake, member: UserLike, reason?: ReasonInput): Promise<MemberUpdate> {
    return this.api.timeout(guildId, idOf(member), null, reason);
  }

  createChannel(guildId: Snowflake, name: string, kind: ChannelKind = "text", parentId?: Snowflake, options: AuditOptions = {}): Promise<Channel> {
    return this.api.createChannel(guildId, { name, kind, ...(parentId === undefined ? {} : { parent_id: parentId }) }, options);
  }

  async createVoiceChannel(guildId: Snowflake, name: string, options: VoiceChannelOptions = {}): Promise<Channel> {
    const audit = options.reason === undefined ? {} : { reason: options.reason };
    const created = await this.api.createChannel(guildId, { name, kind: "voice", ...(options.parentId === undefined ? {} : { parent_id: options.parentId }) }, audit);
    if (options.userLimit === undefined && options.position === undefined) {
      return created;
    }
    return this.api.editChannel(
      created.id,
      {
        ...(options.userLimit === undefined ? {} : { user_limit: options.userLimit }),
        ...(options.position === undefined ? {} : { position: options.position }),
      },
      audit,
    );
  }

  async createCategory(guildId: Snowflake, name: string, options: CategoryOptions = {}): Promise<Channel> {
    const audit = options.reason === undefined ? {} : { reason: options.reason };
    const created = await this.api.createChannel(guildId, { name, kind: "category" }, audit);
    return options.position === undefined ? created : this.api.editChannel(created.id, { position: options.position }, audit);
  }

  editChannel(channelId: Snowflake, changes: UpdateChannel, options: AuditOptions = {}): Promise<Channel> {
    return this.api.editChannel(channelId, changes, options);
  }

  deleteChannel(channelId: Snowflake, options: AuditOptions = {}): Promise<void> {
    return this.api.deleteChannel(channelId, options);
  }

  createThread(channelId: Snowflake, messageId: Snowflake, name: string): Promise<Thread> {
    return this.api.createThread(channelId, messageId, name);
  }

  react(channelId: Snowflake, messageId: Snowflake, emoji: string): Promise<ReactionSummary[]> {
    return this.api.react(channelId, messageId, emoji);
  }

  bulkDelete(channelId: Snowflake, messages: ReadonlyArray<Snowflake | Message>, options: AuditOptions = {}): Promise<BulkDeleteResult> {
    const ids = [...new Set(messages.map((message) => (typeof message === "string" ? message : message.id)))];
    if (ids.length < 2 || ids.length > 100) {
      return Promise.reject(new BuilderError(`a bulk delete takes 2 to 100 distinct messages, got ${ids.length}`));
    }
    return this.api.bulkDelete(channelId, ids, options);
  }

  #voiceDriver(guildId: Snowflake): VoiceDriver {
    return {
      logger: this.logger,
      sendState: (target, channelId, selfMute, selfDeaf) =>
        this.#gateway.send(Opcode.VOICE_STATE_UPDATE, { guild_id: target, channel_id: channelId, self_mute: selfMute, self_deaf: selfDeaf }, target),
      open: (update: VoiceServerUpdate) =>
        VoiceSession.open({
          baseUrl: this.rest.baseUrl,
          token: this.#token,
          update,
          logger: this.logger,
          ...(this.#createVoiceSocket === undefined ? {} : { createSocket: this.#createVoiceSocket }),
        }),
      gatewayConnected: () => this.#gateway.connectedFor(guildId),
      forget: (connection) => {
        if (this.#voice.get(connection.guildId) === connection) {
          this.#voice.delete(connection.guildId);
        }
      },
    };
  }

  voiceConnection(guildId: Snowflake): VoiceConnection | null {
    return this.#voice.get(guildId) ?? null;
  }

  get voiceConnections(): VoiceConnection[] {
    return [...this.#voice.values()];
  }

  joinVoice(guildId: Snowflake, channelId: Snowflake, options: VoiceConnectionOptions = {}): Promise<VoiceConnection> {
    if (!this.#gateway.connectedFor(guildId)) {
      return Promise.reject(new VoiceError("the gateway is not connected"));
    }
    const existing = this.#voice.get(guildId);
    if (existing !== undefined && existing.status !== "destroyed" && existing.status !== "disconnected") {
      return existing.move(channelId);
    }
    const connection = new VoiceConnection(guildId, channelId, this.#voiceDriver(guildId), options);
    this.#voice.set(guildId, connection);
    const waiting = connection.waitUntilReady(options.timeoutMs);
    connection.request();
    return waiting;
  }

  leaveVoice(guildId: Snowflake): boolean {
    const connection = this.#voice.get(guildId);
    if (connection !== undefined) {
      return connection.disconnect();
    }
    return this.#gateway.send(Opcode.VOICE_STATE_UPDATE, { guild_id: guildId, channel_id: null, self_mute: false, self_deaf: false }, guildId);
  }

  #run<T>(listeners: ReadonlyArray<Listener<T>>, value: T, label: string): void {
    for (const listener of listeners) {
      Promise.resolve()
        .then(() => listener(value))
        .catch((error: unknown) => this.logger.error(`${label} listener failed: ${error instanceof Error ? (error.stack ?? error.message) : String(error)}`));
    }
  }

  #route(interaction: Interaction): void {
    if (this.commands.handles(interaction)) {
      this.commands
        .dispatch(interaction, this, this)
        .catch((error: unknown) => this.logger.error(`interaction routing failed: ${String(error)}`));
      return;
    }
    this.#run(this.#interactions, interaction, "onInteraction");
  }

  #voiceEvent(event: string, data: unknown): void {
    if (event === "VOICE_SERVER_UPDATE") {
      const update = data as VoiceServerUpdate;
      const connection = this.#voice.get(update.guild_id);
      if (connection === undefined) {
        this.logger.warn(`ignored a voice ticket for guild ${update.guild_id}: no voice connection is open there`);
        return;
      }
      connection.accept(update).catch((error: unknown) => this.logger.error(`voice connection failed: ${String(error)}`));
    } else if (event === "VOICE_STATE_REFUSED") {
      const refusal = data as VoiceStateRefused;
      const connections = [...this.#voice.values()];
      const waiting = connections.filter((entry) => entry.status === "connecting" || entry.status === "reconnecting");
      const connection =
        (refusal.guild_id === undefined || refusal.guild_id === null ? undefined : this.#voice.get(refusal.guild_id)) ??
        (refusal.channel_id === undefined || refusal.channel_id === null ? undefined : connections.find((entry) => entry.channelId === refusal.channel_id)) ??
        (waiting.length === 1 ? waiting[0] : undefined);
      if (connection === undefined) {
        this.logger.warn(`voice refusal ${refusal.code} could not be matched to one voice connection: ${refusal.message}`);
        return;
      }
      connection.refuse(refusal);
    } else if (event === "VOICE_STATE_UPDATE") {
      const state = data as VoiceState;
      if (this.user !== null && state.user_id === this.user.id && state.guild_id !== null && state.channel_id === null) {
        this.#voice.get(state.guild_id)?.observeRemoval();
      }
    }
  }

  #identity(ready: ReadyPayload): void {
    this.user = ready.user;
    this.applicationId = ready.application?.id ?? null;
    this.intents = ready.application?.intents ?? 0;
    this.cache.reset(ready);
  }

  #emit(event: string, data: unknown): void {
    const listeners = this.#listeners.get(event);
    if (listeners !== undefined) {
      this.#run(listeners, data, event);
    }
  }

  #dispatch(event: string, data: unknown): void {
    if (event === "READY") {
      const ready = data as ReadyPayload;
      this.#identity(ready);
      this.logger.info(`connected as ${ready.user.username}`);
      this.#restorePresence();
      if (this.#readyOnce) {
        for (const connection of this.#voice.values()) {
          connection.gatewayRestored();
        }
      }
      this.#readyOnce = true;
    } else if (event === "RESUMED") {
      this.#restorePresence();
      for (const connection of this.#voice.values()) {
        connection.gatewayRestored();
      }
    } else {
      this.cache.apply(event, data);
    }
    if (event === "GUILD_DELETE") {
      this.#voice.get((data as { id: Snowflake }).id)?.guildLeft();
    } else if (event === "GUILD_MEMBER_REMOVE") {
      const removed = data as { guild_id: Snowflake; user_id: Snowflake };
      if (this.user !== null && removed.user_id === this.user.id) {
        this.#voice.get(removed.guild_id)?.guildLeft();
      }
    }
    if (event === "VOICE_SERVER_UPDATE" || event === "VOICE_STATE_REFUSED" || event === "VOICE_STATE_UPDATE") {
      this.#voiceEvent(event, data);
    }
    this.#emit(event, data);
    if (event === "INTERACTION_CREATE") {
      this.#route(
        new Interaction(data as InteractionPayload, this.rest, {
          clock: this.#clock,
          onAutoDeferError: (error: unknown) => this.logger.warn(`automatic defer failed: ${String(error)}`),
        }),
      );
    }
    if (event === "READY") {
      this.#afterReady();
    }
  }

  #afterReady(): void {
    const started = this.#started;
    this.#started = null;
    if (!this.#syncOnReady || this.#synced) {
      started?.resolve();
      return;
    }
    this.syncCommands()
      .then((registered) => this.logger.info(`${registered.length} command(s) synchronised`))
      .catch((error: unknown) => this.logger.error(`command synchronisation failed: ${String(error)}`))
      .finally(() => started?.resolve());
  }

  #failed(error: GatewayFatalError): void {
    this.logger.error(error.message);
    for (const connection of [...this.#voice.values()]) {
      connection.destroy();
    }
    this.#run(this.#fatal, error, "onFatal");
    this.#refused(error);
  }

  #refused(error: Error): void {
    this.#started?.reject(error);
    this.#started = null;
  }
}
