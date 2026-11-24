import { ActionRowBuilder, EmbedBuilder, embeds, rows } from "./builders.ts";
import type { RestClient } from "./rest.ts";
import type {
  ActionRow,
  InteractionData,
  InteractionMessage,
  InteractionPayload,
  Message,
  ResolvedOption,
  RichEmbed,
  Snowflake,
  User,
} from "./types.ts";

export interface MessageInput {
  content?: string;
  embeds?: Array<RichEmbed | EmbedBuilder>;
  components?: Array<ActionRow | ActionRowBuilder>;
}

export function messageBody(input: string | MessageInput): { content: string; embeds: RichEmbed[]; components: ActionRow[] } {
  if (typeof input === "string") {
    return { content: input, embeds: [], components: [] };
  }
  return {
    content: input.content ?? "",
    embeds: embeds(...(input.embeds ?? [])),
    components: rows(...(input.components ?? [])),
  };
}

export class Interaction {
  readonly id: Snowflake;
  readonly token: string;
  readonly applicationId: Snowflake;
  readonly guildId: Snowflake;
  readonly channelId: Snowflake;
  readonly user: User;
  readonly data: InteractionData;
  readonly message: Message | null;
  #rest: RestClient;
  #answered = false;

  constructor(payload: InteractionPayload, rest: RestClient) {
    this.id = payload.id;
    this.token = payload.token;
    this.applicationId = payload.application_id;
    this.guildId = payload.guild_id;
    this.channelId = payload.channel_id;
    this.user = payload.user;
    this.data = payload.data;
    this.message = payload.message ?? null;
    this.#rest = rest;
  }

  get isCommand(): boolean {
    return this.data.type === "command";
  }

  get isComponent(): boolean {
    return this.data.type === "component";
  }

  get commandName(): string | null {
    return this.data.type === "command" ? this.data.name : null;
  }

  get customId(): string | null {
    return this.data.type === "component" ? this.data.custom_id : null;
  }

  get values(): string[] {
    return this.data.type === "component" ? [...this.data.values] : [];
  }

  get answered(): boolean {
    return this.#answered;
  }

  option(name: string): ResolvedOption["value"] | undefined {
    if (this.data.type !== "command") {
      return undefined;
    }
    return this.data.options.find((option) => option.name === name)?.value;
  }

  async #respond(type: "channel_message" | "update_message", data: InteractionMessage): Promise<Message> {
    if (this.#answered) {
      throw new Error(`interaction ${this.id} has already been answered`);
    }
    this.#answered = true;
    return this.#rest.post<Message>(
      `/interactions/${this.id}/${encodeURIComponent(this.token)}/callback`,
      { type, data },
      { auth: false },
    );
  }

  reply(input: string | MessageInput): Promise<Message> {
    return this.#respond("channel_message", messageBody(input));
  }

  replyEphemeral(input: string | MessageInput): Promise<Message> {
    return this.#respond("channel_message", { ...messageBody(input), ephemeral: true });
  }

  update(input: string | MessageInput): Promise<Message> {
    if (this.data.type !== "component") {
      return Promise.reject(new Error("only a component interaction can update its message"));
    }
    return this.#respond("update_message", messageBody(input));
  }
}
