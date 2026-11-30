import { ActionRowBuilder, EmbedBuilder, ModalBuilder, embeds, rows } from "./builders.ts";
import { RateLimits } from "./constants.ts";
import type { RestClient } from "./rest.ts";
import type {
  ActionRow,
  CommandChoice,
  InteractionData,
  InteractionKind,
  InteractionMessage,
  InteractionPayload,
  Message,
  ModalSpec,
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

type Callback =
  | { type: "channel_message" | "update_message"; data: InteractionMessage }
  | { type: "deferred_channel_message"; data: { ephemeral?: boolean } }
  | { type: "deferred_update_message" }
  | { type: "modal"; data: ModalSpec }
  | { type: "autocomplete_result"; data: { choices: CommandChoice[] } };

export type InteractionState = "pending" | "replied" | "deferred" | "updated" | "modal" | "autocompleted";

export class Interaction {
  readonly id: Snowflake;
  readonly token: string;
  readonly applicationId: Snowflake;
  readonly guildId: Snowflake;
  readonly channelId: Snowflake;
  readonly user: User;
  readonly data: InteractionData;
  readonly message: Message | null;
  readonly appPermissions: number;
  readonly receivedAt: number;
  #rest: RestClient;
  #state: InteractionState = "pending";
  #originalEdited = false;

  constructor(payload: InteractionPayload, rest: RestClient) {
    this.id = payload.id;
    this.token = payload.token;
    this.applicationId = payload.application_id;
    this.guildId = payload.guild_id;
    this.channelId = payload.channel_id;
    this.user = payload.user;
    this.data = payload.data;
    this.message = payload.message ?? null;
    this.appPermissions = payload.app_permissions ?? 0;
    this.receivedAt = Date.now();
    this.#rest = rest;
  }

  get kind(): InteractionKind {
    return this.data.type;
  }

  get isCommand(): boolean {
    return this.data.type === "command";
  }

  get isComponent(): boolean {
    return this.data.type === "component";
  }

  get isButton(): boolean {
    return this.data.type === "component" && this.data.component_type === "button";
  }

  get isSelectMenu(): boolean {
    return this.data.type === "component" && this.data.component_type !== "button";
  }

  get isModalSubmit(): boolean {
    return this.data.type === "modal_submit";
  }

  get isAutocomplete(): boolean {
    return this.data.type === "autocomplete";
  }

  get commandName(): string | null {
    return this.data.type === "command" || this.data.type === "autocomplete" ? this.data.name : null;
  }

  get customId(): string | null {
    return this.data.type === "component" || this.data.type === "modal_submit" ? this.data.custom_id : null;
  }

  get customIdParts(): string[] {
    return (this.customId ?? "").split(":");
  }

  get values(): string[] {
    return this.data.type === "component" ? [...this.data.values] : [];
  }

  get state(): InteractionState {
    return this.#state;
  }

  get answered(): boolean {
    return this.#state !== "pending";
  }

  get deferred(): boolean {
    return this.#state === "deferred";
  }

  get userName(): string {
    return this.user.display_name ?? this.user.username;
  }

  get expiresInMs(): number {
    const window = this.answered ? RateLimits.INTERACTION_TOKEN_TTL_MS : RateLimits.INTERACTION_DEADLINE_MS;
    return Math.max(0, this.receivedAt + window - Date.now());
  }

  #leaves(): ResolvedOption[] {
    if (this.data.type !== "command" && this.data.type !== "autocomplete") {
      return [];
    }
    let options = this.data.options;
    for (;;) {
      const branch = options.length === 1 ? options[0] : undefined;
      if (branch === undefined || (branch.type !== "subcommand" && branch.type !== "subcommand_group")) {
        return options;
      }
      options = branch.options ?? [];
    }
  }

  get subcommand(): string[] {
    if (this.data.type !== "command" && this.data.type !== "autocomplete") {
      return [];
    }
    const path: string[] = [];
    let options = this.data.options;
    for (;;) {
      const branch = options.length === 1 ? options[0] : undefined;
      if (branch === undefined || (branch.type !== "subcommand" && branch.type !== "subcommand_group")) {
        return path;
      }
      path.push(branch.name);
      options = branch.options ?? [];
    }
  }

  get options(): ResolvedOption[] {
    return this.#leaves().map((option) => ({ ...option }));
  }

  option(name: string): ResolvedOption["value"] | undefined {
    return this.#leaves().find((option) => option.name === name)?.value;
  }

  getString(name: string): string | null {
    const value = this.option(name);
    return typeof value === "string" ? value : null;
  }

  getInteger(name: string): number | null {
    const value = this.option(name);
    return typeof value === "number" && Number.isInteger(value) ? value : null;
  }

  getNumber(name: string): number | null {
    const value = this.option(name);
    return typeof value === "number" ? value : null;
  }

  getBoolean(name: string): boolean | null {
    const value = this.option(name);
    return typeof value === "boolean" ? value : null;
  }

  getUserId(name: string): Snowflake | null {
    return this.getString(name);
  }

  getChannelId(name: string): Snowflake | null {
    return this.getString(name);
  }

  getRoleId(name: string): Snowflake | null {
    return this.getString(name);
  }

  requireString(name: string): string {
    const value = this.getString(name);
    if (value === null) {
      throw new TypeError(`the option ${name} is missing`);
    }
    return value;
  }

  get focused(): { name: string; value: string } | null {
    const found = this.#leaves().find((option) => option.focused === true);
    return found === undefined ? null : { name: found.name, value: String(found.value ?? "") };
  }

  field(customId: string): string | undefined {
    return this.data.type === "modal_submit" ? this.data.fields.find((field) => field.custom_id === customId)?.value : undefined;
  }

  requireField(customId: string): string {
    const value = this.field(customId);
    if (value === undefined) {
      throw new TypeError(`the modal field ${customId} is missing`);
    }
    return value;
  }

  get fields(): Record<string, string> {
    return this.data.type === "modal_submit" ? Object.fromEntries(this.data.fields.map((field) => [field.custom_id, field.value])) : {};
  }

  #path(rest: string): string {
    return `/interactions/${this.id}/${encodeURIComponent(this.token)}/${rest}`;
  }

  async #callback<T>(body: Callback, next: InteractionState): Promise<T> {
    if (this.#state !== "pending") {
      throw new Error(`interaction ${this.id} has already been answered`);
    }
    this.#state = next;
    try {
      return await this.#rest.post<T>(this.#path("callback"), body, { auth: false, priority: true, retries: 1 });
    } catch (error) {
      this.#state = "pending";
      throw error;
    }
  }

  reply(input: string | MessageInput): Promise<Message> {
    return this.#callback<Message>({ type: "channel_message", data: messageBody(input) }, "replied");
  }

  replyEphemeral(input: string | MessageInput): Promise<Message> {
    return this.#callback<Message>({ type: "channel_message", data: { ...messageBody(input), ephemeral: true } }, "replied");
  }

  update(input: string | MessageInput): Promise<Message> {
    if (this.message === null && this.data.type !== "modal_submit") {
      return Promise.reject(new Error("only a component or a modal opened from a message can update it"));
    }
    return this.#callback<Message>({ type: "update_message", data: messageBody(input) }, "updated");
  }

  defer(options: { ephemeral?: boolean } = {}): Promise<Message> {
    return this.#callback<Message>({ type: "deferred_channel_message", data: options.ephemeral === true ? { ephemeral: true } : {} }, "deferred");
  }

  deferUpdate(): Promise<unknown> {
    return this.#callback<unknown>({ type: "deferred_update_message" }, "updated");
  }

  showModal(modal: ModalSpec | ModalBuilder): Promise<unknown> {
    if (this.data.type === "modal_submit") {
      return Promise.reject(new Error("a modal submission cannot open another modal"));
    }
    if (this.data.type === "autocomplete") {
      return Promise.reject(new Error("an autocomplete interaction answers with choices only"));
    }
    return this.#callback<unknown>({ type: "modal", data: modal instanceof ModalBuilder ? modal.toJSON() : modal }, "modal");
  }

  autocomplete(choices: CommandChoice[]): Promise<unknown> {
    if (this.data.type !== "autocomplete") {
      return Promise.reject(new Error("only an autocomplete interaction answers with choices"));
    }
    return this.#callback<unknown>({ type: "autocomplete_result", data: { choices: choices.slice(0, 25) } }, "autocompleted");
  }

  async respond(input: string | MessageInput, options: { ephemeral?: boolean } = {}): Promise<Message> {
    if (this.#state === "pending") {
      return options.ephemeral === true ? this.replyEphemeral(input) : this.reply(input);
    }
    if (this.#state === "deferred" && !this.#originalEdited) {
      return this.editReply(input);
    }
    return this.followUp(input, options);
  }

  async editReply(input: string | MessageInput): Promise<Message> {
    const edited = await this.#rest.patch<Message>(this.#path("messages/@original"), messageBody(input), { auth: false });
    this.#originalEdited = true;
    return edited;
  }

  deleteReply(): Promise<unknown> {
    return this.#rest.delete<unknown>(this.#path("messages/@original"), { auth: false });
  }

  followUp(input: string | MessageInput, options: { ephemeral?: boolean } = {}): Promise<Message> {
    const body = { ...messageBody(input), ...(options.ephemeral === true ? { ephemeral: true } : {}) };
    return this.#rest.post<Message>(this.#path("followups"), body, { auth: false });
  }

  editFollowUp(messageId: Snowflake, input: string | MessageInput): Promise<Message> {
    return this.#rest.patch<Message>(this.#path(`messages/${messageId}`), messageBody(input), { auth: false });
  }

  deleteFollowUp(messageId: Snowflake): Promise<unknown> {
    return this.#rest.delete<unknown>(this.#path(`messages/${messageId}`), { auth: false });
  }
}
