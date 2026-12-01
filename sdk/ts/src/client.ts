import { Limits as ProtocolLimits, SlashCommandBuilder, validateCommands } from "./builders.ts";
import { BotCache } from "./cache.ts";
import type { CacheOptions } from "./cache.ts";
import { DEFAULT_INTENTS, Opcode, gatewayUrlOf, requireSecureTransport } from "./constants.ts";
import type { TimeoutDuration } from "./constants.ts";
import { BuilderError, GatewayFatalError, VoiceError } from "./errors.ts";
import { GatewayConnection } from "./gateway.ts";
import type { BackoffOptions, SocketFactory } from "./gateway.ts";
import { Interaction, messageBody } from "./interaction.ts";
import type { MessageInput } from "./interaction.ts";
import { RestClient } from "./rest.ts";
import type { FetchLike, RestOptions } from "./rest.ts";
import { InteractionRouter } from "./router.ts";
import type { Cog, RouterMessages } from "./router.ts";
import { RcordApi } from "./routes.ts";
import type { BanOptions } from "./routes.ts";
import { VoiceConnection, VoiceSession } from "./voice.ts";
import type { VoiceConnectionOptions, VoiceDriver, VoiceSocketFactory } from "./voice.ts";
import type {
  ApplicationCommand,
  Channel,
  ChannelKind,
  ChannelOverwrite,
  CommandSpec,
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
}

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
  #gateway: GatewayConnection;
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

  constructor(options: RcordBotOptions) {
    const token = options.token.trim();
    if (token === "") {
      throw new TypeError("a bot token is required");
    }
    this.logger = options.logger ?? consoleLogger;
    this.#token = token;
    this.#createVoiceSocket = options.createVoiceSocket;
    this.#syncOnReady = options.syncCommands === true;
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
    this.#gateway = new GatewayConnection({
      url: gatewayUrl,
      token,
      intents: options.intents ?? DEFAULT_INTENTS,
      logger: this.logger,
      onDispatch: (event: string, data: unknown) => this.#dispatch(event, data),
      onFatal: (error: GatewayFatalError) => this.#failed(error),
      onDisconnect: () => {
        for (const connection of this.#voice.values()) {
          connection.gatewayLost();
        }
      },
      ...(options.createSocket === undefined ? {} : { createSocket: options.createSocket }),
      ...(options.backoff === undefined ? {} : { backoff: options.backoff }),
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

  #requireApplication(): Snowflake {
    if (this.applicationId === null) {
      throw new Error("the application id is known after READY: call this from onReady");
    }
    return this.applicationId;
  }

  registerCommands(commands: ReadonlyArray<CommandSpec | SlashCommandBuilder>, options: { guildId?: Snowflake } = {}): Promise<ApplicationCommand[]> {
    const specs = validateCommands(commands.map((command) => (command instanceof SlashCommandBuilder ? command.toJSON() : command)));
    return this.api.setCommands(this.#requireApplication(), specs, options.guildId);
  }

  async syncCommands(): Promise<ApplicationCommand[]> {
    const applicationId = this.#requireApplication();
    const scoped = this.commands.specs();
    const total = [...scoped.values()].reduce((sum, list) => sum + list.length, 0);
    if (total > ProtocolLimits.COMMANDS_PER_APPLICATION) {
      throw new BuilderError(`an application registers at most ${ProtocolLimits.COMMANDS_PER_APPLICATION} commands`);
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

  sendMessage(channelId: Snowflake, input: SendInput): Promise<Message> {
    const body = messageBody(input);
    const extra = typeof input === "string" ? {} : input;
    return this.api.sendMessage(channelId, {
      content: body.content,
      ...(body.embeds.length > 0 ? { embeds: body.embeds } : {}),
      ...(body.components.length > 0 ? { components: body.components } : {}),
      ...(extra.replyTo === undefined ? {} : { reply_to: extra.replyTo }),
      ...(extra.silent === true ? { silent: true } : {}),
    });
  }

  editMessage(channelId: Snowflake, messageId: Snowflake, input: string | MessageInput): Promise<Message> {
    if (typeof input === "string") {
      return this.api.editMessage(channelId, messageId, { content: input });
    }
    return this.api.editMessage(channelId, messageId, {
      ...(input.content === undefined ? {} : { content: input.content }),
      ...(input.embeds === undefined ? {} : { embeds: messageBody({ embeds: input.embeds }).embeds }),
      ...(input.components === undefined ? {} : { components: messageBody({ components: input.components }).components }),
    });
  }

  member(guildId: Snowflake, userId: Snowflake): Promise<GuildMemberDetail> {
    return this.cache.member(guildId, userId);
  }

  addRole(guildId: Snowflake, userId: Snowflake, roleId: Snowflake): Promise<void> {
    return this.api.addRole(guildId, userId, roleId);
  }

  removeRole(guildId: Snowflake, userId: Snowflake, roleId: Snowflake): Promise<void> {
    return this.api.removeRole(guildId, userId, roleId);
  }

  kick(guildId: Snowflake, userId: Snowflake, reason?: string): Promise<void> {
    return this.api.kick(guildId, userId, reason);
  }

  ban(guildId: Snowflake, userId: Snowflake, options: BanOptions = {}): Promise<GuildBan> {
    return this.api.ban(guildId, userId, options);
  }

  unban(guildId: Snowflake, userId: Snowflake): Promise<void> {
    return this.api.unban(guildId, userId);
  }

  timeout(guildId: Snowflake, userId: Snowflake, durationSecs: TimeoutDuration | null, reason?: string): Promise<MemberUpdate> {
    return this.api.timeout(guildId, userId, durationSecs, reason);
  }

  createChannel(guildId: Snowflake, name: string, kind: ChannelKind = "text", parentId?: Snowflake): Promise<Channel> {
    return this.api.createChannel(guildId, { name, kind, ...(parentId === undefined ? {} : { parent_id: parentId }) });
  }

  deleteChannel(channelId: Snowflake): Promise<void> {
    return this.api.deleteChannel(channelId);
  }

  setPermission(channelId: Snowflake, targetId: Snowflake, targetKind: "role" | "member", allow: number, deny = 0): Promise<ChannelOverwrite> {
    return this.api.setOverwrite(channelId, targetId, { target_kind: targetKind, allow, deny });
  }

  createThread(channelId: Snowflake, messageId: Snowflake, name: string): Promise<Thread> {
    return this.api.createThread(channelId, messageId, name);
  }

  react(channelId: Snowflake, messageId: Snowflake, emoji: string): Promise<ReactionSummary[]> {
    return this.api.react(channelId, messageId, emoji);
  }

  bulkDelete(channelId: Snowflake, messageIds: Snowflake[]): Promise<BulkDeleteResult> {
    return this.api.bulkDelete(channelId, messageIds);
  }

  #voiceDriver(): VoiceDriver {
    return {
      logger: this.logger,
      sendState: (guildId, channelId, selfMute, selfDeaf) =>
        this.#gateway.send(Opcode.VOICE_STATE_UPDATE, { guild_id: guildId, channel_id: channelId, self_mute: selfMute, self_deaf: selfDeaf }),
      open: (update: VoiceServerUpdate) =>
        VoiceSession.open({
          baseUrl: this.rest.baseUrl,
          token: this.#token,
          update,
          logger: this.logger,
          ...(this.#createVoiceSocket === undefined ? {} : { createSocket: this.#createVoiceSocket }),
        }),
      gatewayConnected: () => this.#gateway.connected,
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

  joinVoice(guildId: Snowflake, channelId: Snowflake, options: VoiceConnectionOptions = {}): Promise<VoiceConnection> {
    if (!this.#gateway.connected) {
      return Promise.reject(new VoiceError("the gateway is not connected"));
    }
    const existing = this.#voice.get(guildId);
    if (existing !== undefined && existing.status !== "destroyed" && existing.status !== "disconnected") {
      return existing.move(channelId);
    }
    for (const other of [...this.#voice.values()]) {
      other.destroy();
    }
    const connection = new VoiceConnection(guildId, channelId, this.#voiceDriver(), options);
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
    return this.#gateway.send(Opcode.VOICE_STATE_UPDATE, { guild_id: guildId, channel_id: null, self_mute: false, self_deaf: false });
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
      const connection =
        (refusal.guild_id === undefined || refusal.guild_id === null ? undefined : this.#voice.get(refusal.guild_id)) ??
        [...this.#voice.values()].find((entry) => entry.status === "connecting" || entry.status === "reconnecting");
      connection?.refuse(refusal);
    } else if (event === "VOICE_STATE_UPDATE") {
      const state = data as VoiceState;
      if (this.user !== null && state.user_id === this.user.id && state.guild_id !== null && state.channel_id === null) {
        this.#voice.get(state.guild_id)?.observeRemoval();
      }
    }
  }

  #dispatch(event: string, data: unknown): void {
    if (event === "READY") {
      const ready = data as ReadyPayload;
      this.user = ready.user;
      this.applicationId = ready.application?.id ?? null;
      this.intents = ready.application?.intents ?? 0;
      this.cache.reset(ready);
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
    if (event === "VOICE_SERVER_UPDATE" || event === "VOICE_STATE_REFUSED" || event === "VOICE_STATE_UPDATE") {
      this.#voiceEvent(event, data);
    }
    const listeners = this.#listeners.get(event);
    if (listeners !== undefined) {
      this.#run(listeners, data, event);
    }
    if (event === "INTERACTION_CREATE") {
      this.#route(new Interaction(data as InteractionPayload, this.rest));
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
    this.#started?.reject(error);
    this.#started = null;
  }
}
