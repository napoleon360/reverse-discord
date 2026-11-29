import { DEFAULT_INTENTS, Opcode, gatewayUrlOf, isCleartextRemote } from "./constants.ts";
import { GatewayFatalError, RcordApiError } from "./errors.ts";
import { GatewayConnection } from "./gateway.ts";
import type { BackoffOptions, SocketFactory } from "./gateway.ts";
import { Interaction, messageBody } from "./interaction.ts";
import type { MessageInput } from "./interaction.ts";
import { RestClient } from "./rest.ts";
import type { FetchLike } from "./rest.ts";
import { VoiceSession } from "./voice.ts";
import type { VoiceSocketFactory } from "./voice.ts";
import type {
  ApplicationCommand,
  CommandSpec,
  GuildMemberDetail,
  InteractionPayload,
  Logger,
  Message,
  ReadyPayload,
  Snowflake,
  User,
  VoiceServerUpdate,
  VoiceStateRefused,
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
}

type VoiceWaiter = {
  channelId: Snowflake;
  resolve: (update: VoiceServerUpdate) => void;
  reject: (error: Error) => void;
};

type Listener<T> = (value: T) => void | Promise<void>;

export const consoleLogger: Logger = {
  info: (message) => console.log(`[rcord-bot] ${message}`),
  warn: (message) => console.warn(`[rcord-bot] ${message}`),
  error: (message) => console.error(`[rcord-bot] ${message}`),
};

export class RcordBot {
  readonly rest: RestClient;
  readonly logger: Logger;
  user: User | null = null;
  applicationId: Snowflake | null = null;
  #gateway: GatewayConnection;
  #ready: Array<Listener<ReadyPayload>> = [];
  #messages: Array<Listener<Message>> = [];
  #interactions: Array<Listener<Interaction>> = [];
  #raw = new Map<string, Array<Listener<unknown>>>();
  #fatal: Array<Listener<GatewayFatalError>> = [];
  #started: { resolve: () => void; reject: (error: Error) => void } | null = null;
  #voiceWaiters: VoiceWaiter[] = [];
  #createVoiceSocket: VoiceSocketFactory | undefined;
  #token: string;

  constructor(options: RcordBotOptions) {
    if (options.token.trim() === "") {
      throw new TypeError("a bot token is required");
    }
    this.logger = options.logger ?? consoleLogger;
    this.#token = options.token.trim();
    this.#createVoiceSocket = options.createVoiceSocket;
    const restOptions = { baseUrl: options.baseUrl, token: options.token.trim() };
    this.rest = new RestClient(options.fetch === undefined ? restOptions : { ...restOptions, fetch: options.fetch });
    if (isCleartextRemote(this.rest.baseUrl)) {
      this.logger.warn(`${this.rest.baseUrl} is not loopback: rcord only accepts https:// and wss:// from another machine`);
    }
    const gatewayOptions = {
      url: options.gatewayUrl ?? gatewayUrlOf(options.baseUrl),
      token: options.token.trim(),
      intents: options.intents ?? DEFAULT_INTENTS,
      logger: this.logger,
      onDispatch: (event: string, data: unknown) => this.#dispatch(event, data),
      onFatal: (error: GatewayFatalError) => this.#failed(error),
    };
    this.#gateway = new GatewayConnection({
      ...gatewayOptions,
      ...(options.createSocket === undefined ? {} : { createSocket: options.createSocket }),
      ...(options.backoff === undefined ? {} : { backoff: options.backoff }),
    });
  }

  onReady(listener: Listener<ReadyPayload>): this {
    this.#ready.push(listener);
    return this;
  }

  onMessage(listener: Listener<Message>): this {
    this.#messages.push(listener);
    return this;
  }

  onInteraction(listener: Listener<Interaction>): this {
    this.#interactions.push(listener);
    return this;
  }

  onFatal(listener: Listener<GatewayFatalError>): this {
    this.#fatal.push(listener);
    return this;
  }

  on(event: string, listener: Listener<unknown>): this {
    const listed = this.#raw.get(event) ?? [];
    listed.push(listener);
    this.#raw.set(event, listed);
    return this;
  }

  start(): Promise<void> {
    return new Promise((resolve, reject) => {
      this.#started = { resolve, reject };
      this.#gateway.connect();
    });
  }

  stop(): void {
    this.#gateway.stop();
  }

  get sessionId(): string | null {
    return this.#gateway.sessionId;
  }

  async registerCommands(commands: CommandSpec[], options: { guildId?: Snowflake } = {}): Promise<ApplicationCommand[]> {
    const applicationId = this.applicationId;
    if (applicationId === null) {
      throw new Error("registerCommands needs the application id: call it after onReady");
    }
    return this.rest.put<ApplicationCommand[]>(`/applications/${applicationId}/commands`, commands, {
      query: { guild_id: options.guildId },
    });
  }

  sendMessage(channelId: Snowflake, input: string | (MessageInput & { replyTo?: Snowflake })): Promise<Message> {
    const body = messageBody(input);
    const replyTo = typeof input === "string" ? undefined : input.replyTo;
    return this.rest.post<Message>(`/channels/${channelId}/messages`, {
      content: body.content,
      ...(body.embeds.length > 0 ? { embeds: body.embeds } : {}),
      ...(body.components.length > 0 ? { components: body.components } : {}),
      ...(replyTo === undefined ? {} : { reply_to: replyTo }),
    });
  }

  editMessage(channelId: Snowflake, messageId: Snowflake, input: string | MessageInput): Promise<Message> {
    if (typeof input === "string") {
      return this.rest.patch<Message>(`/channels/${channelId}/messages/${messageId}`, { content: input });
    }
    return this.rest.patch<Message>(`/channels/${channelId}/messages/${messageId}`, {
      ...(input.content === undefined ? {} : { content: input.content }),
      ...(input.embeds === undefined ? {} : { embeds: messageBody({ embeds: input.embeds }).embeds }),
      ...(input.components === undefined ? {} : { components: messageBody({ components: input.components }).components }),
    });
  }

  member(guildId: Snowflake, userId: Snowflake): Promise<GuildMemberDetail> {
    return this.rest.get<GuildMemberDetail>(`/guilds/${guildId}/members/${userId}`);
  }

  addRole(guildId: Snowflake, userId: Snowflake, roleId: Snowflake): Promise<unknown> {
    return this.rest.put(`/guilds/${guildId}/members/${userId}/roles/${roleId}`);
  }

  removeRole(guildId: Snowflake, userId: Snowflake, roleId: Snowflake): Promise<unknown> {
    return this.rest.delete(`/guilds/${guildId}/members/${userId}/roles/${roleId}`);
  }

  kick(guildId: Snowflake, userId: Snowflake, reason?: string): Promise<unknown> {
    return this.rest.request("DELETE", `/guilds/${guildId}/members/${userId}`, reason === undefined ? undefined : { reason });
  }

  ban(guildId: Snowflake, userId: Snowflake, options: { reason?: string; deleteMessageSeconds?: number } = {}): Promise<unknown> {
    return this.rest.put(`/guilds/${guildId}/bans/${userId}`, {
      ...(options.reason === undefined ? {} : { reason: options.reason }),
      ...(options.deleteMessageSeconds === undefined ? {} : { delete_message_seconds: options.deleteMessageSeconds }),
    });
  }

  unban(guildId: Snowflake, userId: Snowflake): Promise<unknown> {
    return this.rest.delete(`/guilds/${guildId}/bans/${userId}`);
  }

  timeout(guildId: Snowflake, userId: Snowflake, durationSecs: number | null, reason?: string): Promise<unknown> {
    return this.rest.patch(`/guilds/${guildId}/members/${userId}/timeout`, {
      duration_secs: durationSecs,
      ...(reason === undefined ? {} : { reason }),
    });
  }

  createChannel(guildId: Snowflake, name: string, kind: "text" | "voice" | "category" = "text", parentId?: Snowflake): Promise<unknown> {
    return this.rest.post(`/guilds/${guildId}/channels`, { name, kind, ...(parentId === undefined ? {} : { parent_id: parentId }) });
  }

  deleteChannel(channelId: Snowflake): Promise<unknown> {
    return this.rest.delete(`/channels/${channelId}`);
  }

  setPermission(
    channelId: Snowflake,
    targetId: Snowflake,
    targetKind: "role" | "member",
    allow: number,
    deny = 0,
  ): Promise<unknown> {
    return this.rest.put(`/channels/${channelId}/overwrites/${targetId}`, { target_kind: targetKind, allow, deny });
  }

  createThread(channelId: Snowflake, messageId: Snowflake, name: string): Promise<unknown> {
    return this.rest.post(`/channels/${channelId}/messages/${messageId}/threads`, { name });
  }

  react(channelId: Snowflake, messageId: Snowflake, emoji: string): Promise<unknown> {
    return this.rest.put(`/channels/${channelId}/messages/${messageId}/reactions/${encodeURIComponent(emoji)}`);
  }

  bulkDelete(channelId: Snowflake, messageIds: Snowflake[]): Promise<unknown> {
    return this.rest.post(`/channels/${channelId}/messages/bulk-delete`, { messages: messageIds });
  }

  joinVoice(
    guildId: Snowflake,
    channelId: Snowflake,
    options: { selfMute?: boolean; selfDeaf?: boolean; timeoutMs?: number } = {},
  ): Promise<VoiceSession> {
    const waiting = new Promise<VoiceServerUpdate>((resolve, reject) => {
      const waiter: VoiceWaiter = { channelId, resolve, reject };
      this.#voiceWaiters.push(waiter);
      setTimeout(() => {
        if (this.#voiceWaiters.includes(waiter)) {
          this.#voiceWaiters = this.#voiceWaiters.filter((entry) => entry !== waiter);
          reject(new Error("the server did not answer the voice join in time"));
        }
      }, options.timeoutMs ?? 10_000);
    });
    const sent = this.#gateway.send(Opcode.VOICE_STATE_UPDATE, {
      guild_id: guildId,
      channel_id: channelId,
      self_mute: options.selfMute === true,
      self_deaf: options.selfDeaf === true,
    });
    if (!sent) {
      this.#voiceWaiters = this.#voiceWaiters.filter((entry) => entry.channelId !== channelId);
      return Promise.reject(new Error("the gateway is not connected"));
    }
    return waiting.then((update) =>
      VoiceSession.open({
        baseUrl: this.rest.baseUrl,
        token: this.#token,
        update,
        logger: this.logger,
        ...(this.#createVoiceSocket === undefined ? {} : { createSocket: this.#createVoiceSocket }),
      }),
    );
  }

  leaveVoice(guildId: Snowflake): boolean {
    return this.#gateway.send(Opcode.VOICE_STATE_UPDATE, { guild_id: guildId, channel_id: null });
  }

  #settleVoice(event: string, data: unknown): void {
    const payload = data as Partial<VoiceServerUpdate & VoiceStateRefused>;
    const waiter = this.#voiceWaiters.find((entry) => entry.channelId === payload.channel_id) ?? this.#voiceWaiters[0];
    if (waiter === undefined) {
      return;
    }
    this.#voiceWaiters = this.#voiceWaiters.filter((entry) => entry !== waiter);
    if (event === "VOICE_SERVER_UPDATE") {
      waiter.resolve(data as VoiceServerUpdate);
    } else {
      const refusal = data as VoiceStateRefused;
      waiter.reject(new RcordApiError(400, refusal.code, refusal.message, null));
    }
  }

  #run<T>(listeners: Array<Listener<T>>, value: T, label: string): void {
    for (const listener of listeners) {
      Promise.resolve()
        .then(() => listener(value))
        .catch((error: unknown) => this.logger.error(`${label} listener failed: ${String(error)}`));
    }
  }

  #dispatch(event: string, data: unknown): void {
    if (event === "READY") {
      const ready = data as ReadyPayload;
      this.user = ready.user;
      this.applicationId = ready.application?.id ?? null;
      this.logger.info(`connected as ${ready.user.username}`);
      this.#run(this.#ready, ready, "onReady");
      this.#started?.resolve();
      this.#started = null;
    } else if (event === "MESSAGE_CREATE") {
      this.#run(this.#messages, data as Message, "onMessage");
    } else if (event === "INTERACTION_CREATE") {
      this.#run(this.#interactions, new Interaction(data as InteractionPayload, this.rest), "onInteraction");
    } else if (event === "VOICE_SERVER_UPDATE" || event === "VOICE_STATE_REFUSED") {
      this.#settleVoice(event, data);
    }
    const raw = this.#raw.get(event);
    if (raw !== undefined) {
      this.#run(raw, data, event);
    }
  }

  #failed(error: GatewayFatalError): void {
    this.logger.error(error.message);
    this.#run(this.#fatal, error, "onFatal");
    this.#started?.reject(error);
    this.#started = null;
  }
}
