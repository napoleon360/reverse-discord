import { ActionRowBuilder, EmbedBuilder, ModalBuilder, components, embeds } from "./builders.ts";
import type { LayoutPart } from "./builders.ts";
import { RateLimits } from "./constants.ts";
import type { IntegrationType, InteractionContext } from "./constants.ts";
import { BuilderError, InteractionExpiredError, NotFoundError, ephemeralFilesRefusal } from "./errors.ts";
import { attachmentRefs, prepareFiles } from "./files.ts";
import type { FileInput, PreparedFile } from "./files.ts";
import type { RestClient } from "./rest.ts";
import type {
  Attachment,
  AttachmentRef,
  CommandChoice,
  InteractionData,
  InteractionKind,
  InteractionMessage,
  InteractionPayload,
  LayoutComponent,
  Message,
  ModalSpec,
  ResolvedData,
  ResolvedOption,
  RichEmbed,
  Snowflake,
  TargetMember,
  User,
} from "./types.ts";

export interface MessageInput {
  content?: string;
  embeds?: Array<RichEmbed | EmbedBuilder>;
  components?: Array<LayoutPart | ActionRowBuilder>;
  flags?: number;
  files?: FileInput[];
  attachments?: Array<Snowflake | Attachment>;
}

export interface MessageBody {
  content: string;
  embeds: RichEmbed[];
  components: LayoutComponent[];
  flags?: number;
}

export function messageBody(input: string | MessageInput): MessageBody {
  if (typeof input === "string") {
    return { content: input, embeds: [], components: [] };
  }
  const body = {
    content: input.content ?? "",
    embeds: embeds(...(input.embeds ?? [])),
    ...components(input.components ?? [], input.flags),
  };
  if (body.flags !== undefined && (body.content !== "" || body.embeds.length > 0)) {
    throw new BuilderError("content and embeds stay empty with IS_COMPONENTS_V2: write the text in a TextDisplayBuilder");
  }
  return body;
}

export interface MessageParts {
  files: PreparedFile[];
  attachments: AttachmentRef[] | undefined;
}

export function hasFiles(input: string | MessageInput): boolean {
  return typeof input !== "string" && (input.files ?? []).length > 0;
}

export async function messageParts(input: string | MessageInput, edit = false): Promise<MessageParts> {
  if (typeof input === "string") {
    return { files: [], attachments: undefined };
  }
  const files = await prepareFiles(input.files ?? []);
  if (edit && input.attachments === undefined) {
    if (files.some((file) => file.description !== undefined || file.spoiler)) {
      throw new BuilderError(
        "when editing a message, list the attachments to keep with attachments (an empty list removes them all) so that new files can carry a description or a spoiler flag",
      );
    }
    return { files, attachments: undefined };
  }
  const kept = (input.attachments ?? []).map((entry) => (typeof entry === "string" ? entry : entry.id));
  const attachments = files.length > 0 || input.attachments !== undefined ? attachmentRefs(files, kept) : undefined;
  return { files, attachments };
}

type Callback =
  | { type: "channel_message" | "update_message"; data: InteractionMessage }
  | { type: "deferred_channel_message"; data: { ephemeral?: boolean } }
  | { type: "deferred_update_message" }
  | { type: "modal"; data: ModalSpec }
  | { type: "autocomplete_result"; data: { choices: CommandChoice[] } };

export type InteractionState = "pending" | "replied" | "deferred" | "updated" | "modal" | "autocompleted";

export interface AutoDeferOptions {
  ephemeral?: boolean;
  marginMs?: number;
}

export interface InteractionOptions {
  clock?: () => number;
  onAutoDeferError?: (error: unknown) => void;
}

const DEFAULT_MARGIN_MS = 1_000;
const EXPIRY_SLACK_MS = 5_000;

export class Interaction {
  readonly id: Snowflake;
  readonly token: string;
  readonly applicationId: Snowflake;
  readonly guildId: Snowflake;
  readonly context: InteractionContext;
  readonly dmId: Snowflake | null;
  readonly integrationType: IntegrationType;
  readonly locale: string | null;
  readonly channelId: Snowflake;
  readonly user: User;
  readonly data: InteractionData;
  readonly message: Message | null;
  readonly appPermissions: number;
  readonly receivedAt: number;
  #rest: RestClient;
  #now: () => number;
  #onAutoDeferError: ((error: unknown) => void) | undefined;
  #state: InteractionState = "pending";
  #originalEdited = false;
  #ephemeral = false;
  #autoTimer: ReturnType<typeof setTimeout> | null = null;
  #autoDeferred = false;
  #inFlight: Promise<void> = Promise.resolve();

  constructor(payload: InteractionPayload, rest: RestClient, options: InteractionOptions = {}) {
    this.id = payload.id;
    this.token = payload.token;
    this.applicationId = payload.application_id;
    this.guildId = payload.guild_id ?? "";
    this.context = payload.context ?? "guild";
    this.dmId = payload.dm_id ?? null;
    this.integrationType = payload.integration_type ?? "guild_install";
    this.locale = payload.locale ?? null;
    this.channelId = payload.channel_id;
    this.user = payload.user;
    this.data = payload.data;
    this.message = payload.message ?? null;
    this.appPermissions = payload.app_permissions ?? 0;
    this.#now = options.clock ?? Date.now;
    this.#onAutoDeferError = options.onAutoDeferError;
    this.receivedAt = this.#now();
    this.#rest = rest;
  }

  get kind(): InteractionKind {
    return this.data.type;
  }

  get isPersonal(): boolean {
    return this.integrationType === "user_install";
  }

  get inPrivateChannel(): boolean {
    return this.context === "private_channel";
  }

  get isCommand(): boolean {
    return this.data.type === "command";
  }

  get isUserCommand(): boolean {
    return this.data.type === "user_command";
  }

  get isMessageCommand(): boolean {
    return this.data.type === "message_command";
  }

  get isContextMenu(): boolean {
    return this.data.type === "user_command" || this.data.type === "message_command";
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

  get commandType(): 1 | 2 | 3 | null {
    switch (this.data.type) {
      case "command":
      case "autocomplete":
        return 1;
      case "user_command":
        return 2;
      case "message_command":
        return 3;
      default:
        return null;
    }
  }

  get commandName(): string | null {
    switch (this.data.type) {
      case "command":
      case "autocomplete":
      case "user_command":
      case "message_command":
        return this.data.name;
      default:
        return null;
    }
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

  get #resolved(): ResolvedData {
    return this.data.type === "user_command" || this.data.type === "message_command" ? this.data.resolved : {};
  }

  get targetId(): Snowflake | null {
    return this.data.type === "user_command" || this.data.type === "message_command" ? this.data.target_id : null;
  }

  get targetUser(): User | null {
    if (this.data.type === "user_command") {
      return this.#resolved.users?.[this.data.target_id] ?? null;
    }
    if (this.data.type === "message_command") {
      const author = this.targetMessage?.author_id;
      return author === undefined ? null : (this.#resolved.users?.[author] ?? null);
    }
    return null;
  }

  get targetMember(): TargetMember | null {
    if (this.data.type !== "user_command") {
      return null;
    }
    const member = this.#resolved.members?.[this.data.target_id];
    const user = this.targetUser;
    return member === undefined || user === null ? null : { ...member, user };
  }

  get targetMessage(): Message | null {
    return this.data.type === "message_command" ? (this.#resolved.messages?.[this.data.target_id] ?? null) : null;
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

  get autoDeferred(): boolean {
    return this.#autoDeferred;
  }

  get userName(): string {
    return this.user.display_name ?? this.user.username;
  }

  get deadlineMs(): number {
    if (this.isContextMenu) {
      return RateLimits.CONTEXT_MENU_DEADLINE_MS;
    }
    return this.isAutocomplete ? RateLimits.AUTOCOMPLETE_WAIT_MS : RateLimits.INTERACTION_DEADLINE_MS;
  }

  get respondBy(): number {
    return this.receivedAt + this.deadlineMs;
  }

  get tokenExpiresAt(): number {
    return this.receivedAt + RateLimits.INTERACTION_TOKEN_TTL_MS;
  }

  get expiresInMs(): number {
    return Math.max(0, (this.answered ? this.tokenExpiresAt : this.respondBy) - this.#now());
  }

  get expired(): boolean {
    return this.#now() > (this.answered ? this.tokenExpiresAt : this.respondBy);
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

  autoDefer(options: AutoDeferOptions = {}): this {
    if (this.#state !== "pending" || this.isAutocomplete) {
      return this;
    }
    this.#cancelAutoDefer();
    const margin = options.marginMs ?? DEFAULT_MARGIN_MS;
    const wait = Math.max(0, this.respondBy - margin - this.#now());
    this.#autoTimer = setTimeout(() => {
      this.#autoTimer = null;
      if (this.#state !== "pending") {
        return;
      }
      this.#autoDeferred = true;
      this.defer(options.ephemeral === true ? { ephemeral: true } : {}).catch((error: unknown) => {
        this.#autoDeferred = false;
        this.#onAutoDeferError?.(error);
      });
    }, wait);
    return this;
  }

  #cancelAutoDefer(): void {
    if (this.#autoTimer !== null) {
      clearTimeout(this.#autoTimer);
      this.#autoTimer = null;
    }
  }

  #path(rest: string): string {
    return `/interactions/${this.id}/${encodeURIComponent(this.token)}/${rest}`;
  }

  #age(): number {
    return this.#now() - this.receivedAt;
  }

  #requireToken(): void {
    if (this.#now() > this.tokenExpiresAt) {
      throw new InteractionExpiredError(this.id, "token", this.#age(), RateLimits.INTERACTION_TOKEN_TTL_MS);
    }
  }

  #tokenFailure(error: unknown, always: boolean): unknown {
    if (error instanceof NotFoundError && (always || this.#age() > RateLimits.INTERACTION_TOKEN_TTL_MS - EXPIRY_SLACK_MS)) {
      return new InteractionExpiredError(this.id, "token", this.#age(), RateLimits.INTERACTION_TOKEN_TTL_MS, error);
    }
    return error;
  }

  async #callback<T>(body: Callback, next: InteractionState, files: readonly PreparedFile[] = []): Promise<T> {
    if (this.#state !== "pending") {
      throw new Error(`interaction ${this.id} has already been answered`);
    }
    this.#cancelAutoDefer();
    if (this.#now() > this.respondBy) {
      throw new InteractionExpiredError(this.id, "response", this.#age(), this.deadlineMs);
    }
    this.#state = next;
    const request = this.#rest.post<T>(this.#path("callback"), body, { auth: false, priority: true, retries: 1, files });
    this.#inFlight = request.then(
      () => undefined,
      () => undefined,
    );
    try {
      return await request;
    } catch (error) {
      this.#state = "pending";
      if (error instanceof NotFoundError) {
        throw new InteractionExpiredError(this.id, "response", this.#age(), this.deadlineMs, error);
      }
      throw error;
    }
  }

  async #afterAutoDefer(): Promise<boolean> {
    if (!this.#autoDeferred) {
      return false;
    }
    await this.#inFlight;
    return this.#state === "deferred";
  }

  async #completeAutoDefer(input: string | MessageInput, ephemeral: boolean): Promise<Message> {
    if (ephemeral === this.#ephemeral && !this.#originalEdited) {
      return this.editReply(input);
    }
    const sent = await this.followUp(input, { ephemeral });
    if (!this.#originalEdited) {
      await this.deleteReply().catch(() => undefined);
    }
    return sent;
  }

  async reply(input: string | MessageInput): Promise<Message> {
    if (await this.#afterAutoDefer()) {
      return this.#completeAutoDefer(input, false);
    }
    const parts = await messageParts(input);
    const data: InteractionMessage = { ...messageBody(input), ...(parts.attachments === undefined ? {} : { attachments: parts.attachments }) };
    return this.#callback<Message>({ type: "channel_message", data }, "replied", parts.files);
  }

  async replyEphemeral(input: string | MessageInput): Promise<Message> {
    if (hasFiles(input)) {
      throw ephemeralFilesRefusal("replyEphemeral");
    }
    if (await this.#afterAutoDefer()) {
      return this.#completeAutoDefer(input, true);
    }
    this.#ephemeral = true;
    try {
      return await this.#callback<Message>({ type: "channel_message", data: { ...messageBody(input), ephemeral: true } }, "replied");
    } catch (error) {
      this.#ephemeral = false;
      throw error;
    }
  }

  async update(input: string | MessageInput): Promise<Message> {
    if (this.message === null && this.data.type !== "modal_submit") {
      throw new Error("only a component or a modal opened from a message can update it");
    }
    const parts = await messageParts(input, true);
    const data: InteractionMessage = { ...messageBody(input), ...(parts.attachments === undefined ? {} : { attachments: parts.attachments }) };
    return this.#callback<Message>({ type: "update_message", data }, "updated", parts.files);
  }

  async defer(options: { ephemeral?: boolean } = {}): Promise<Message> {
    this.#ephemeral = options.ephemeral === true;
    try {
      return await this.#callback<Message>({ type: "deferred_channel_message", data: options.ephemeral === true ? { ephemeral: true } : {} }, "deferred");
    } catch (error) {
      this.#ephemeral = false;
      throw error;
    }
  }

  deferUpdate(): Promise<unknown> {
    return this.#callback<unknown>({ type: "deferred_update_message" }, "updated");
  }

  async showModal(modal: ModalSpec | ModalBuilder): Promise<unknown> {
    if (this.data.type === "modal_submit") {
      throw new Error("a modal submission cannot open another modal");
    }
    if (this.data.type === "autocomplete") {
      throw new Error("an autocomplete interaction answers with choices only");
    }
    return this.#callback<unknown>({ type: "modal", data: modal instanceof ModalBuilder ? modal.toJSON() : modal }, "modal");
  }

  async autocomplete(choices: CommandChoice[]): Promise<unknown> {
    if (this.data.type !== "autocomplete") {
      throw new Error("only an autocomplete interaction answers with choices");
    }
    return this.#callback<unknown>({ type: "autocomplete_result", data: { choices: choices.slice(0, 25) } }, "autocompleted");
  }

  async respond(input: string | MessageInput, options: { ephemeral?: boolean } = {}): Promise<Message> {
    if (this.#state === "pending" && !this.#autoDeferred) {
      return options.ephemeral === true ? this.replyEphemeral(input) : this.reply(input);
    }
    if (await this.#afterAutoDefer()) {
      return this.#completeAutoDefer(input, options.ephemeral === true);
    }
    if (this.#state === "pending") {
      return options.ephemeral === true ? this.replyEphemeral(input) : this.reply(input);
    }
    if (this.#state === "deferred" && !this.#originalEdited) {
      return this.editReply(input);
    }
    return this.followUp(input, options);
  }

  async editReply(input: string | MessageInput): Promise<Message> {
    if (this.#ephemeral && hasFiles(input)) {
      throw ephemeralFilesRefusal("editReply on an ephemeral response");
    }
    this.#requireToken();
    const parts = await messageParts(input, true);
    const body = { ...messageBody(input), ...(parts.attachments === undefined ? {} : { attachments: parts.attachments }) };
    try {
      const edited = await this.#rest.patch<Message>(this.#path("messages/@original"), body, { auth: false, files: parts.files });
      this.#originalEdited = true;
      return edited;
    } catch (error) {
      throw this.#tokenFailure(error, false);
    }
  }

  async deleteReply(): Promise<unknown> {
    this.#requireToken();
    try {
      return await this.#rest.delete<unknown>(this.#path("messages/@original"), { auth: false });
    } catch (error) {
      throw this.#tokenFailure(error, false);
    }
  }

  async followUp(input: string | MessageInput, options: { ephemeral?: boolean } = {}): Promise<Message> {
    if (options.ephemeral === true && hasFiles(input)) {
      throw ephemeralFilesRefusal("an ephemeral followUp");
    }
    this.#requireToken();
    const parts = await messageParts(input);
    const body = {
      ...messageBody(input),
      ...(options.ephemeral === true ? { ephemeral: true } : {}),
      ...(parts.attachments === undefined ? {} : { attachments: parts.attachments }),
    };
    try {
      return await this.#rest.post<Message>(this.#path("followups"), body, { auth: false, files: parts.files });
    } catch (error) {
      throw this.#tokenFailure(error, true);
    }
  }

  async editFollowUp(messageId: Snowflake, input: string | MessageInput): Promise<Message> {
    this.#requireToken();
    const parts = await messageParts(input, true);
    const body = { ...messageBody(input), ...(parts.attachments === undefined ? {} : { attachments: parts.attachments }) };
    try {
      return await this.#rest.patch<Message>(this.#path(`messages/${messageId}`), body, { auth: false, files: parts.files });
    } catch (error) {
      throw this.#tokenFailure(error, false);
    }
  }

  async deleteFollowUp(messageId: Snowflake): Promise<unknown> {
    this.#requireToken();
    try {
      return await this.#rest.delete<unknown>(this.#path(`messages/${messageId}`), { auth: false });
    } catch (error) {
      throw this.#tokenFailure(error, false);
    }
  }
}
