import { DEFAULT_INTENTS, gatewayUrlOf, isCleartextRemote } from "./constants.ts";
import { GatewayFatalError } from "./errors.ts";
import { GatewayConnection } from "./gateway.ts";
import type { BackoffOptions, SocketFactory } from "./gateway.ts";
import { Interaction, messageBody } from "./interaction.ts";
import type { MessageInput } from "./interaction.ts";
import { RestClient } from "./rest.ts";
import type { FetchLike } from "./rest.ts";
import type {
  ApplicationCommand,
  CommandSpec,
  InteractionPayload,
  Logger,
  Message,
  ReadyPayload,
  Snowflake,
  User,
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
}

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

  constructor(options: RcordBotOptions) {
    if (options.token.trim() === "") {
      throw new TypeError("a bot token is required");
    }
    this.logger = options.logger ?? consoleLogger;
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

  editMessage(channelId: Snowflake, messageId: Snowflake, content: string): Promise<Message> {
    return this.rest.patch<Message>(`/channels/${channelId}/messages/${messageId}`, { content });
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
