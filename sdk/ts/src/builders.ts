import { IntegrationTypes, InteractionContexts, MessageFlags } from "./constants.ts";
import type { IntegrationType, InteractionContext } from "./constants.ts";
import { BuilderError } from "./errors.ts";
import type {
  ActionRow,
  ButtonComponent,
  ButtonStyle,
  ChannelKind,
  CommandChoice,
  CommandOption,
  CommandOptionType,
  CommandSpec,
  Component,
  ContainerChild,
  ContainerComponent,
  EmbedField,
  EntitySelectComponent,
  EntitySelectType,
  FileComponent,
  LayoutComponent,
  MediaGalleryComponent,
  MediaItem,
  ModalSpec,
  RichEmbed,
  SectionComponent,
  SelectMenuComponent,
  SelectOption,
  SeparatorComponent,
  SeparatorSpacing,
  TextDisplayComponent,
  TextInput,
  TextInputStyle,
  ThumbnailComponent,
} from "./types.ts";

export const Limits = {
  EMBED_TITLE: 256,
  EMBED_DESCRIPTION: 4_096,
  EMBED_FIELDS: 25,
  EMBED_FIELD_NAME: 256,
  EMBED_FIELD_VALUE: 1_024,
  EMBED_FOOTER: 2_048,
  EMBED_TOTAL: 6_000,
  EMBEDS_PER_MESSAGE: 10,
  EMBED_URL: 2_000,
  EMBED_TIMESTAMP_MAX: 253_402_300_799_999,
  ROW_COMPONENTS: 5,
  MESSAGE_ROWS: 5,
  CUSTOM_ID: 100,
  BUTTON_LABEL: 80,
  BUTTON_EMOJI: 32,
  SELECT_OPTIONS: 25,
  SELECT_OPTION_TEXT: 100,
  SELECT_PLACEHOLDER: 150,
  EMBED_AUTHOR: 256,
  MODAL_TITLE: 45,
  MODAL_FIELDS: 5,
  TEXT_INPUT_LABEL: 45,
  TEXT_INPUT_PLACEHOLDER: 100,
  TEXT_INPUT_VALUE: 4_000,
  COMMAND_NAME: 32,
  COMMAND_DESCRIPTION: 100,
  COMMAND_OPTIONS: 10,
  COMMAND_SUBCOMMANDS: 25,
  COMMAND_CHOICES: 25,
  COMMAND_CHOICE_TEXT: 100,
  COMMAND_OPTION_LENGTH: 1_000,
  COMMAND_OPTIONS_JSON_BYTES: 16_384,
  COMMANDS_PER_APPLICATION: 50,
  CONTEXT_MENUS_PER_TYPE: 5,
  MESSAGE_CONTENT: 4_000,
  LAYOUT_COMPONENTS: 40,
  LAYOUT_DEPTH: 3,
  LAYOUT_TEXT: 4_000,
  LAYOUT_JSON_BYTES: 65_536,
  SECTION_TEXTS: 3,
  GALLERY_ITEMS: 10,
  MEDIA_DESCRIPTION: 1_024,
} as const;

function chars(text: string): number {
  return [...text].length;
}

function controlFree(text: string, allowNewline: boolean): boolean {
  for (const char of text) {
    const code = char.codePointAt(0) ?? 0;
    const control = code < 0x20 || (code >= 0x7f && code < 0xa0);
    if (control && !(allowNewline && char === "\n")) {
      return false;
    }
  }
  return true;
}

function bounded(label: string, text: string, max: number): string {
  if (text.trim() === "" || chars(text) > max || !controlFree(text, true)) {
    throw new BuilderError(`${label} must hold 1 to ${max} characters`);
  }
  return text;
}

function singleLine(label: string, text: string, max: number): string {
  if (/[\r\n]/.test(text)) {
    throw new BuilderError(`${label} fits on one line`);
  }
  return bounded(label, text, max);
}

export function isHttpsLink(url: string): boolean {
  if (url.length > Limits.EMBED_URL || !url.startsWith("https://")) {
    return false;
  }
  const rest = url.slice("https://".length);
  const host = rest.split(/[/?#]/)[0] ?? "";
  return host !== "" && !host.includes("@") && !/\s/.test(rest);
}

function link(label: string, url: string): string {
  if (!isHttpsLink(url)) {
    throw new BuilderError(`${label} must be an https:// link of at most ${Limits.EMBED_URL} characters`);
  }
  return url;
}

const ATTACHMENT_SCHEME = "attachment://";

export function isAttachmentReference(url: string): boolean {
  if (!url.startsWith(ATTACHMENT_SCHEME)) {
    return false;
  }
  const name = url.slice(ATTACHMENT_SCHEME.length);
  return name !== "" && name.trim() === name && !/[/\\]/.test(name) && controlFree(name, false) && url.length <= Limits.EMBED_URL;
}

function media(label: string, url: string): string {
  if (url.startsWith("/api/v1/") && !/\s/.test(url) && url.length <= Limits.EMBED_URL) {
    return url;
  }
  if (url.startsWith(ATTACHMENT_SCHEME)) {
    if (!isAttachmentReference(url)) {
      throw new BuilderError(`${label} attachment:// reference needs the name of a file sent with the message`);
    }
    return url;
  }
  return link(label, url);
}

export function parseColor(color: number | string): number {
  const value = typeof color === "number" ? color : Number.parseInt(color.replace(/^#/, ""), 16);
  if (!Number.isInteger(value) || value < 0 || value > 0xffffff) {
    throw new BuilderError(`color must be an RGB value between 0 and 0xFFFFFF, got ${String(color)}`);
  }
  return value;
}

export const Colors = {
  Blurple: 0x5865f2,
  Green: 0x57f287,
  Yellow: 0xfee75c,
  Red: 0xed4245,
  Fuchsia: 0xeb459e,
  White: 0xffffff,
  Grey: 0x95a5a6,
  DarkButNotBlack: 0x2c2f33,
} as const;

export function embedLength(embed: RichEmbed): number {
  const parts = [
    embed.title,
    embed.description,
    embed.footer?.text,
    embed.author?.name,
    ...(embed.fields ?? []).flatMap((field) => [field.name, field.value]),
  ];
  return parts.reduce((total, part) => total + (part === undefined ? 0 : chars(part)), 0);
}

export class EmbedBuilder {
  #data: RichEmbed;

  constructor(data: RichEmbed = {}) {
    this.#data = structuredClone(data);
  }

  static from(embed: RichEmbed | EmbedBuilder): EmbedBuilder {
    return new EmbedBuilder(embed instanceof EmbedBuilder ? embed.toJSON() : embed);
  }

  get length(): number {
    return embedLength(this.#data);
  }

  get fields(): readonly EmbedField[] {
    return structuredClone(this.#data.fields ?? []);
  }

  setTitle(title: string): this {
    this.#data.title = bounded("title", title, Limits.EMBED_TITLE);
    return this;
  }

  setDescription(description: string): this {
    this.#data.description = bounded("description", description, Limits.EMBED_DESCRIPTION);
    return this;
  }

  setUrl(url: string): this {
    this.#data.url = link("embed url", url);
    return this;
  }

  setColor(color: number | string): this {
    this.#data.color = parseColor(color);
    return this;
  }

  addField(name: string, value: string, inline = false): this {
    return this.addFields({ name, value, inline });
  }

  addFields(...fields: EmbedField[]): this {
    const current = this.#data.fields ?? [];
    if (current.length + fields.length > Limits.EMBED_FIELDS) {
      throw new BuilderError(`an embed holds at most ${Limits.EMBED_FIELDS} fields`);
    }
    for (const field of fields) {
      current.push({
        name: bounded("field name", field.name, Limits.EMBED_FIELD_NAME),
        value: bounded("field value", field.value, Limits.EMBED_FIELD_VALUE),
        inline: field.inline === true,
      });
    }
    this.#data.fields = current;
    return this;
  }

  setFields(...fields: EmbedField[]): this {
    this.#data.fields = [];
    return this.addFields(...fields);
  }

  spliceFields(index: number, deleteCount: number, ...fields: EmbedField[]): this {
    const current = [...(this.#data.fields ?? [])];
    current.splice(index, deleteCount, ...new EmbedBuilder().addFields(...fields).fields);
    if (current.length > Limits.EMBED_FIELDS) {
      throw new BuilderError(`an embed holds at most ${Limits.EMBED_FIELDS} fields`);
    }
    this.#data.fields = current;
    return this;
  }

  setFooter(text: string, iconUrl?: string): this {
    this.#data.footer = {
      text: bounded("footer", text, Limits.EMBED_FOOTER),
      ...(iconUrl === undefined ? {} : { icon_url: media("footer icon", iconUrl) }),
    };
    return this;
  }

  setAuthor(name: string, options: { url?: string; iconUrl?: string } = {}): this {
    this.#data.author = {
      name: singleLine("an embed author", name, Limits.EMBED_AUTHOR),
      ...(options.url === undefined ? {} : { url: link("author url", options.url) }),
      ...(options.iconUrl === undefined ? {} : { icon_url: media("author icon", options.iconUrl) }),
    };
    return this;
  }

  setImage(url: string): this {
    this.#data.image = { url: media("image", url) };
    return this;
  }

  setThumbnail(url: string): this {
    this.#data.thumbnail = { url: media("thumbnail", url) };
    return this;
  }

  setTimestamp(at: Date | number = Date.now()): this {
    const ms = typeof at === "number" ? at : at.getTime();
    if (!Number.isInteger(ms) || ms < 0 || ms > Limits.EMBED_TIMESTAMP_MAX) {
      throw new BuilderError("an embed timestamp is a positive number of Unix milliseconds");
    }
    this.#data.timestamp = ms;
    return this;
  }

  toJSON(): RichEmbed {
    const length = embedLength(this.#data);
    if (length > Limits.EMBED_TOTAL) {
      throw new BuilderError(`an embed holds at most ${Limits.EMBED_TOTAL} characters in total`);
    }
    if (length === 0 && this.#data.image === undefined && this.#data.thumbnail === undefined) {
      throw new BuilderError("an embed needs a title, a description, a field, a footer, an author or an image");
    }
    return structuredClone(this.#data);
  }
}

export class ButtonBuilder {
  #data: ButtonComponent;

  constructor(style: ButtonStyle = "secondary") {
    this.#data = { type: "button", style };
  }

  static primary(customId: string, label: string): ButtonBuilder {
    return new ButtonBuilder("primary").setCustomId(customId).setLabel(label);
  }

  static secondary(customId: string, label: string): ButtonBuilder {
    return new ButtonBuilder("secondary").setCustomId(customId).setLabel(label);
  }

  static success(customId: string, label: string): ButtonBuilder {
    return new ButtonBuilder("success").setCustomId(customId).setLabel(label);
  }

  static danger(customId: string, label: string): ButtonBuilder {
    return new ButtonBuilder("danger").setCustomId(customId).setLabel(label);
  }

  static link(url: string, label: string): ButtonBuilder {
    return new ButtonBuilder("link").setUrl(url).setLabel(label);
  }

  setStyle(style: ButtonStyle): this {
    this.#data.style = style;
    return this;
  }

  setLabel(label: string): this {
    this.#data.label = bounded("label", label, Limits.BUTTON_LABEL);
    return this;
  }

  setEmoji(emoji: string): this {
    this.#data.emoji = bounded("emoji", emoji, Limits.BUTTON_EMOJI);
    return this;
  }

  setCustomId(customId: string): this {
    this.#data.custom_id = bounded("custom_id", customId, Limits.CUSTOM_ID);
    return this;
  }

  setUrl(url: string): this {
    if (!isHttpsLink(url)) {
      throw new BuilderError("link buttons must use https://");
    }
    this.#data.url = url;
    return this;
  }

  setDisabled(disabled = true): this {
    this.#data.disabled = disabled;
    return this;
  }

  toJSON(): ButtonComponent {
    const linked = this.#data.style === "link";
    if (linked && (this.#data.url === undefined || this.#data.custom_id !== undefined)) {
      throw new BuilderError("a link button needs a url and no custom_id");
    }
    if (!linked && (this.#data.custom_id === undefined || this.#data.url !== undefined)) {
      throw new BuilderError("a button needs a custom_id and no url");
    }
    if (this.#data.label === undefined && this.#data.emoji === undefined) {
      throw new BuilderError("a button needs a label or an emoji");
    }
    const { disabled, ...rest } = this.#data;
    return disabled === true ? { ...rest, disabled: true } : { ...rest };
  }
}

function range(min: number, max: number, ceiling: number): void {
  if (!Number.isInteger(min) || !Number.isInteger(max) || min < 0 || max < 1 || min > max || max > ceiling) {
    throw new BuilderError(`a menu picks between 0 and ${ceiling} values, min <= max`);
  }
}

export class SelectMenuBuilder {
  #data: SelectMenuComponent;

  constructor(customId: string) {
    this.#data = { type: "select", custom_id: bounded("custom_id", customId, Limits.CUSTOM_ID), options: [] };
  }

  setPlaceholder(placeholder: string): this {
    this.#data.placeholder = bounded("placeholder", placeholder, Limits.SELECT_PLACEHOLDER);
    return this;
  }

  addOption(option: SelectOption): this {
    return this.addOptions(option);
  }

  addOptions(...options: SelectOption[]): this {
    if (this.#data.options.length + options.length > Limits.SELECT_OPTIONS) {
      throw new BuilderError(`a menu holds at most ${Limits.SELECT_OPTIONS} options`);
    }
    for (const option of options) {
      if (this.#data.options.some((known) => known.value === option.value)) {
        throw new BuilderError(`the menu value ${option.value} appears twice`);
      }
      this.#data.options.push({
        label: bounded("option label", option.label, Limits.SELECT_OPTION_TEXT),
        value: bounded("option value", option.value, Limits.SELECT_OPTION_TEXT),
        ...(option.description === undefined ? {} : { description: bounded("option description", option.description, Limits.SELECT_OPTION_TEXT) }),
        ...(option.emoji === undefined ? {} : { emoji: bounded("option emoji", option.emoji, Limits.BUTTON_EMOJI) }),
        ...(option.default === true ? { default: true } : {}),
      });
    }
    return this;
  }

  setRange(min: number, max: number): this {
    range(min, max, Limits.SELECT_OPTIONS);
    this.#data.min_values = min;
    this.#data.max_values = max;
    return this;
  }

  setDisabled(disabled = true): this {
    this.#data.disabled = disabled;
    return this;
  }

  toJSON(): SelectMenuComponent {
    if (this.#data.options.length === 0) {
      throw new BuilderError("a menu needs at least one option");
    }
    if ((this.#data.max_values ?? 1) > this.#data.options.length) {
      throw new BuilderError("max_values cannot exceed the number of options");
    }
    if (this.#data.options.filter((option) => option.default === true).length > (this.#data.max_values ?? 1)) {
      throw new BuilderError("a menu preselects at most max_values options");
    }
    const { disabled, ...rest } = structuredClone(this.#data);
    return disabled === true ? { ...rest, disabled: true } : rest;
  }
}

export class EntitySelectBuilder {
  #data: EntitySelectComponent;

  constructor(type: EntitySelectType, customId: string) {
    this.#data = { type, custom_id: bounded("custom_id", customId, Limits.CUSTOM_ID) };
  }

  static users(customId: string): EntitySelectBuilder {
    return new EntitySelectBuilder("user_select", customId);
  }

  static roles(customId: string): EntitySelectBuilder {
    return new EntitySelectBuilder("role_select", customId);
  }

  static mentionables(customId: string): EntitySelectBuilder {
    return new EntitySelectBuilder("mentionable_select", customId);
  }

  static channels(customId: string): EntitySelectBuilder {
    return new EntitySelectBuilder("channel_select", customId);
  }

  setPlaceholder(placeholder: string): this {
    this.#data.placeholder = bounded("placeholder", placeholder, Limits.SELECT_PLACEHOLDER);
    return this;
  }

  setRange(min: number, max: number): this {
    range(min, max, Limits.SELECT_OPTIONS);
    this.#data.min_values = min;
    this.#data.max_values = max;
    return this;
  }

  setDisabled(disabled = true): this {
    this.#data.disabled = disabled;
    return this;
  }

  setChannelTypes(...kinds: ChannelKind[]): this {
    if (this.#data.type !== "channel_select") {
      throw new BuilderError("channel_types only applies to a channel menu");
    }
    const known: ChannelKind[] = ["text", "voice", "category", "forum", "stage", "media"];
    if (new Set(kinds).size !== kinds.length || kinds.some((kind) => !known.includes(kind))) {
      throw new BuilderError("channel_types lists known channel types once each");
    }
    this.#data.channel_types = [...kinds];
    return this;
  }

  setDefaultValues(...values: string[]): this {
    if (new Set(values).size !== values.length || values.some((value) => !/^\d{1,20}$/.test(value))) {
      throw new BuilderError("default_values holds distinct identifiers");
    }
    this.#data.default_values = [...values];
    return this;
  }

  toJSON(): EntitySelectComponent {
    if ((this.#data.default_values?.length ?? 0) > (this.#data.max_values ?? 1)) {
      throw new BuilderError("default_values holds at most max_values identifiers");
    }
    const { disabled, channel_types, default_values, ...rest } = structuredClone(this.#data);
    return {
      ...rest,
      ...(channel_types === undefined || channel_types.length === 0 ? {} : { channel_types }),
      ...(default_values === undefined || default_values.length === 0 ? {} : { default_values }),
      ...(disabled === true ? { disabled: true } : {}),
    };
  }
}

export type Buildable = Component | { toJSON(): Component };

function built(part: Buildable): Component {
  return "toJSON" in part ? part.toJSON() : structuredClone(part);
}

export class ActionRowBuilder {
  #components: Component[] = [];

  constructor(...parts: Buildable[]) {
    this.addComponents(...parts);
  }

  addComponents(...parts: Buildable[]): this {
    for (const part of parts) {
      this.#components.push(built(part));
    }
    return this;
  }

  get size(): number {
    return this.#components.length;
  }

  toJSON(): ActionRow {
    const selects = this.#components.filter((component) => component.type !== "button").length;
    if (this.#components.length === 0 || this.#components.length > Limits.ROW_COMPONENTS) {
      throw new BuilderError(`a row holds 1 to ${Limits.ROW_COMPONENTS} components`);
    }
    if (selects > 0 && this.#components.length > 1) {
      throw new BuilderError("a menu sits alone in its row");
    }
    return { components: this.#components.map((component) => structuredClone(component)) };
  }
}

export function rows(...parts: Array<ActionRow | ActionRowBuilder>): ActionRow[] {
  if (parts.length > Limits.MESSAGE_ROWS) {
    throw new BuilderError(`a message holds at most ${Limits.MESSAGE_ROWS} rows`);
  }
  const shaped = parts.map((part) => (part instanceof ActionRowBuilder ? part.toJSON() : structuredClone(part)));
  const seen = new Set<string>();
  for (const row of shaped) {
    for (const component of row.components) {
      const id = component.custom_id;
      if (id === undefined) {
        continue;
      }
      if (seen.has(id)) {
        throw new BuilderError(`custom_id ${id} appears twice in the message`);
      }
      seen.add(id);
    }
  }
  return shaped;
}

function layoutMedia(url: string): { url: string } {
  if (!isAttachmentReference(url) && !(url.startsWith("/api/v1/") && !/\s/.test(url) && url.length <= Limits.EMBED_URL)) {
    throw new BuilderError("a component media must be attachment://name of a file sent with the message, or a media address given by the server");
  }
  return { url };
}

function described(url: string, options: MediaOptions): MediaItem {
  return {
    media: layoutMedia(url),
    ...(options.description === undefined ? {} : { description: bounded("a media description", options.description, Limits.MEDIA_DESCRIPTION) }),
    ...(options.spoiler === true ? { spoiler: true } : {}),
  };
}

function layoutText(content: string): string {
  bounded("a text_display", content.replaceAll("\t", " "), Limits.LAYOUT_TEXT);
  return content;
}

export interface MediaOptions {
  description?: string;
  spoiler?: boolean;
}

export class TextDisplayBuilder {
  #content: string;

  constructor(content: string) {
    this.#content = layoutText(content);
  }

  setContent(content: string): this {
    this.#content = layoutText(content);
    return this;
  }

  toJSON(): TextDisplayComponent {
    return { type: "text_display", content: this.#content };
  }
}

export class SectionBuilder {
  #texts: TextDisplayComponent[] = [];
  #accessory: ThumbnailComponent | ButtonComponent | null = null;

  constructor(...texts: Array<string | TextDisplayBuilder>) {
    this.addText(...texts);
  }

  addText(...texts: Array<string | TextDisplayBuilder>): this {
    for (const text of texts) {
      if (this.#texts.length >= Limits.SECTION_TEXTS) {
        throw new BuilderError(`a section holds 1 to ${Limits.SECTION_TEXTS} texts`);
      }
      this.#texts.push((typeof text === "string" ? new TextDisplayBuilder(text) : text).toJSON());
    }
    return this;
  }

  setThumbnail(url: string, options: MediaOptions = {}): this {
    this.#accessory = { type: "thumbnail", ...described(url, options) };
    return this;
  }

  setButton(button: ButtonComponent | ButtonBuilder): this {
    this.#accessory = button instanceof ButtonBuilder ? button.toJSON() : structuredClone(button);
    return this;
  }

  toJSON(): SectionComponent {
    if (this.#texts.length === 0) {
      throw new BuilderError(`a section holds 1 to ${Limits.SECTION_TEXTS} texts`);
    }
    if (this.#accessory === null) {
      throw new BuilderError("a section needs a thumbnail or a button");
    }
    return structuredClone({ type: "section", components: this.#texts, accessory: this.#accessory });
  }
}

export class MediaGalleryBuilder {
  #items: MediaItem[] = [];

  addItem(url: string, options: MediaOptions = {}): this {
    if (this.#items.length >= Limits.GALLERY_ITEMS) {
      throw new BuilderError(`a gallery holds 1 to ${Limits.GALLERY_ITEMS} media`);
    }
    this.#items.push(described(url, options));
    return this;
  }

  toJSON(): MediaGalleryComponent {
    if (this.#items.length === 0) {
      throw new BuilderError(`a gallery holds 1 to ${Limits.GALLERY_ITEMS} media`);
    }
    return structuredClone({ type: "media_gallery", items: this.#items });
  }
}

export class FileBuilder {
  #data: FileComponent;

  constructor(url: string) {
    if (!isAttachmentReference(url)) {
      throw new BuilderError("a file component shows a file sent with the message: attachment://name");
    }
    this.#data = { type: "file", file: { url } };
  }

  setSpoiler(spoiler = true): this {
    this.#data.spoiler = spoiler;
    return this;
  }

  toJSON(): FileComponent {
    const { spoiler, ...rest } = structuredClone(this.#data);
    return spoiler === true ? { ...rest, spoiler: true } : rest;
  }
}

export class SeparatorBuilder {
  #divider = true;
  #spacing: SeparatorSpacing = "small";

  setDivider(divider = true): this {
    this.#divider = divider;
    return this;
  }

  setSpacing(spacing: SeparatorSpacing): this {
    if (spacing !== "small" && spacing !== "large") {
      throw new BuilderError("a separator spacing is small or large");
    }
    this.#spacing = spacing;
    return this;
  }

  toJSON(): SeparatorComponent {
    return { type: "separator", divider: this.#divider, spacing: this.#spacing };
  }
}

export type ContainerPart = ContainerChild | { toJSON(): ContainerChild };
export type LayoutPart = LayoutComponent | { toJSON(): LayoutComponent };

function plainPart<T extends LayoutComponent>(part: T | { toJSON(): T }): T {
  const shaped = "toJSON" in part ? part.toJSON() : structuredClone(part);
  return "type" in shaped ? shaped : { type: "action_row", ...shaped };
}

export class ContainerBuilder {
  #accent: number | undefined;
  #spoiler = false;
  #children: ContainerChild[] = [];

  constructor(...parts: ContainerPart[]) {
    this.addComponents(...parts);
  }

  setAccentColor(color: number | string): this {
    this.#accent = parseColor(color);
    return this;
  }

  setSpoiler(spoiler = true): this {
    this.#spoiler = spoiler;
    return this;
  }

  addComponents(...parts: ContainerPart[]): this {
    this.#children.push(...parts.map((part) => plainPart<ContainerChild>(part)));
    return this;
  }

  addText(content: string): this {
    return this.addComponents(new TextDisplayBuilder(content));
  }

  toJSON(): ContainerComponent {
    if (this.#children.length === 0) {
      throw new BuilderError("a container needs at least one component");
    }
    return structuredClone({
      type: "container",
      ...(this.#accent === undefined ? {} : { accent_color: this.#accent }),
      ...(this.#spoiler ? { spoiler: true } : {}),
      components: this.#children,
    });
  }
}

export function isLayoutPart(part: LayoutPart | ActionRowBuilder): boolean {
  return !(part instanceof ActionRowBuilder) && ("toJSON" in part || (part.type !== undefined && part.type !== "action_row"));
}

export function layout(...parts: LayoutPart[]): LayoutComponent[] {
  const shaped = parts.map((part) => plainPart<LayoutComponent>(part));
  if (shaped.length === 0) {
    throw new BuilderError("a message with IS_COMPONENTS_V2 needs at least one component");
  }
  const seen = new Set<string>();
  let count = 0;
  let text = 0;
  const visit = (node: LayoutComponent | Component | ThumbnailComponent, depth: number): void => {
    count += 1;
    if (depth > Limits.LAYOUT_DEPTH || (depth > 1 && "type" in node && node.type === "container")) {
      throw new BuilderError(`components nest at most ${Limits.LAYOUT_DEPTH} levels, and a container never holds another one`);
    }
    if ("content" in node) {
      text += chars(node.content);
    }
    if ("custom_id" in node && node.custom_id !== undefined) {
      if (seen.has(node.custom_id)) {
        throw new BuilderError(`custom_id ${node.custom_id} appears twice in the message`);
      }
      seen.add(node.custom_id);
    }
    if ("components" in node) {
      for (const child of node.components) {
        visit(child, depth + 1);
      }
    }
    if ("accessory" in node) {
      visit(node.accessory, depth + 1);
    }
  };
  for (const node of shaped) {
    visit(node, 1);
  }
  if (count > Limits.LAYOUT_COMPONENTS) {
    throw new BuilderError(`a message holds at most ${Limits.LAYOUT_COMPONENTS} components, nested ones included`);
  }
  if (text > Limits.LAYOUT_TEXT) {
    throw new BuilderError(`the texts of a message hold at most ${Limits.LAYOUT_TEXT} characters in all`);
  }
  if (new TextEncoder().encode(JSON.stringify(shaped)).length > Limits.LAYOUT_JSON_BYTES) {
    throw new BuilderError("the components of a message hold at most 64 KiB of JSON");
  }
  return shaped;
}

export function components(parts: Array<LayoutPart | ActionRowBuilder>, flags = 0): { components: LayoutComponent[]; flags?: number } {
  const laid = (flags & MessageFlags.IS_COMPONENTS_V2) !== 0 || parts.some((part) => isLayoutPart(part));
  return laid
    ? { components: layout(...parts), flags: flags | MessageFlags.IS_COMPONENTS_V2 }
    : { components: rows(...(parts as Array<ActionRow | ActionRowBuilder>)) };
}

export function embeds(...parts: Array<RichEmbed | EmbedBuilder>): RichEmbed[] {
  if (parts.length > Limits.EMBEDS_PER_MESSAGE) {
    throw new BuilderError(`a message holds at most ${Limits.EMBEDS_PER_MESSAGE} embeds`);
  }
  const shaped = parts.map((part) => (part instanceof EmbedBuilder ? part.toJSON() : structuredClone(part)));
  const total = shaped.reduce((sum, embed) => sum + embedLength(embed), 0);
  if (total > Limits.EMBED_TOTAL) {
    throw new BuilderError(`the embeds of a message hold at most ${Limits.EMBED_TOTAL} characters`);
  }
  return shaped;
}

export class TextInputBuilder {
  #data: TextInput;

  constructor(customId: string, label: string, style: TextInputStyle = "short") {
    this.#data = {
      custom_id: bounded("custom_id", customId, Limits.CUSTOM_ID),
      label: singleLine("a text input label", label, Limits.TEXT_INPUT_LABEL),
      style,
      required: true,
    };
  }

  static short(customId: string, label: string): TextInputBuilder {
    return new TextInputBuilder(customId, label, "short");
  }

  static paragraph(customId: string, label: string): TextInputBuilder {
    return new TextInputBuilder(customId, label, "paragraph");
  }

  setPlaceholder(placeholder: string): this {
    this.#data.placeholder = bounded("placeholder", placeholder, Limits.TEXT_INPUT_PLACEHOLDER);
    return this;
  }

  setValue(value: string): this {
    if (chars(value) > Limits.TEXT_INPUT_VALUE) {
      throw new BuilderError(`a prefilled value holds at most ${Limits.TEXT_INPUT_VALUE} characters`);
    }
    this.#data.value = value;
    return this;
  }

  setRequired(required = true): this {
    this.#data.required = required;
    return this;
  }

  setLength(min: number, max: number): this {
    if (!Number.isInteger(min) || !Number.isInteger(max) || min < 0 || max < 1 || min > max || max > Limits.TEXT_INPUT_VALUE) {
      throw new BuilderError("text input lengths need 0 <= min <= max <= 4000");
    }
    this.#data.min_length = min;
    this.#data.max_length = max;
    return this;
  }

  setMinLength(min: number): this {
    return this.setLength(min, this.#data.max_length ?? Limits.TEXT_INPUT_VALUE);
  }

  setMaxLength(max: number): this {
    return this.setLength(Math.min(this.#data.min_length ?? 0, max), max);
  }

  toJSON(): TextInput {
    const value = this.#data.value;
    if (value !== undefined) {
      const max = this.#data.max_length ?? Limits.TEXT_INPUT_VALUE;
      if (chars(value) > max || (this.#data.style !== "paragraph" && value.includes("\n")) || !controlFree(value, true)) {
        throw new BuilderError("a prefilled value must fit its text input");
      }
    }
    return structuredClone(this.#data);
  }
}

export class ModalBuilder {
  #customId: string;
  #title: string;
  #inputs: TextInput[] = [];

  constructor(customId: string, title: string) {
    this.#customId = bounded("custom_id", customId, Limits.CUSTOM_ID);
    this.#title = singleLine("a modal title", title, Limits.MODAL_TITLE);
  }

  addInput(input: TextInput | TextInputBuilder): this {
    return this.addInputs(input);
  }

  addInputs(...inputs: Array<TextInput | TextInputBuilder>): this {
    for (const input of inputs) {
      if (this.#inputs.length >= Limits.MODAL_FIELDS) {
        throw new BuilderError(`a modal holds at most ${Limits.MODAL_FIELDS} text inputs`);
      }
      const value = input instanceof TextInputBuilder ? input.toJSON() : structuredClone(input);
      if (this.#inputs.some((known) => known.custom_id === value.custom_id)) {
        throw new BuilderError(`custom_id ${value.custom_id} appears twice`);
      }
      this.#inputs.push(value);
    }
    return this;
  }

  toJSON(): ModalSpec {
    if (this.#inputs.length === 0) {
      throw new BuilderError("a modal needs at least one text input");
    }
    return { custom_id: this.#customId, title: this.#title, components: structuredClone(this.#inputs) };
  }
}

const NAME_PATTERN = /^[a-z0-9_-]{1,32}$/;

function commandName(name: string): string {
  if (!NAME_PATTERN.test(name)) {
    throw new BuilderError(`command and option names hold 1 to 32 lowercase letters, digits, '-' or '_', got ${JSON.stringify(name)}`);
  }
  return name;
}

function commandDescription(description: string): string {
  const trimmed = description.trim();
  if (trimmed === "" || chars(trimmed) > Limits.COMMAND_DESCRIPTION || !controlFree(trimmed, false)) {
    throw new BuilderError(`a description holds 1 to ${Limits.COMMAND_DESCRIPTION} characters`);
  }
  return description;
}

const CHOICE_TYPES: ReadonlySet<CommandOptionType> = new Set(["string", "integer", "number"]);

function choiceProblem(type: CommandOptionType, choice: CommandChoice): string | null {
  if (choice.name.trim() === "" || chars(choice.name) > Limits.COMMAND_CHOICE_TEXT || !controlFree(choice.name, false)) {
    return "a choice needs a name of 1 to 100 characters";
  }
  if (typeof choice.value === "string") {
    if (choice.value === "" || chars(choice.value) > Limits.COMMAND_CHOICE_TEXT) {
      return "a choice value is a text of 1 to 100 characters or a number";
    }
    return type === "string" ? null : "a choice must match the option type";
  }
  if (!Number.isFinite(choice.value)) {
    return "a choice value is a text of 1 to 100 characters or a number";
  }
  if (type === "integer" && Number.isInteger(choice.value)) {
    return null;
  }
  return type === "number" ? null : "a choice must match the option type";
}

function leafProblem(command: string, option: CommandOption): string | null {
  const type = option.type;
  if ((option.options ?? []).length > 0) {
    return `option ${option.name} of ${command} cannot hold options`;
  }
  const choices = option.choices ?? [];
  if (choices.length > 0) {
    if (!CHOICE_TYPES.has(type)) {
      return `option ${option.name} of ${command} cannot offer choices`;
    }
    if (option.autocomplete === true) {
      return `option ${option.name} of ${command} cannot offer both choices and autocomplete`;
    }
    if (choices.length > Limits.COMMAND_CHOICES) {
      return `option ${option.name} of ${command} offers at most ${Limits.COMMAND_CHOICES} choices`;
    }
    for (const [index, choice] of choices.entries()) {
      const problem = choiceProblem(type, choice);
      if (problem !== null) {
        return `option ${option.name} of ${command}: ${problem}`;
      }
      if (choices.slice(0, index).some((earlier) => earlier.name === choice.name || earlier.value === choice.value)) {
        return `option ${option.name} repeats a choice`;
      }
    }
  }
  if (option.autocomplete === true && !CHOICE_TYPES.has(type)) {
    return `option ${option.name} of ${command} cannot use autocomplete`;
  }
  if (option.min_value !== undefined || option.max_value !== undefined) {
    if (type !== "integer" && type !== "number") {
      return `only numbers take min_value and max_value (${option.name})`;
    }
    const integral = (value: number | undefined): boolean => type !== "integer" || value === undefined || Number.isInteger(value);
    const ordered = option.min_value === undefined || option.max_value === undefined || option.min_value <= option.max_value;
    if (!integral(option.min_value) || !integral(option.max_value) || !ordered) {
      return `option ${option.name} needs min_value <= max_value of its type`;
    }
  }
  if (option.min_length !== undefined || option.max_length !== undefined) {
    if (type !== "string") {
      return `only texts take min_length and max_length (${option.name})`;
    }
    const max = option.max_length ?? Limits.COMMAND_OPTION_LENGTH;
    const min = option.min_length ?? 0;
    if (max === 0 || max > Limits.COMMAND_OPTION_LENGTH || min > max || min < 0) {
      return `option ${option.name} needs 0 <= min_length <= max_length <= 1000`;
    }
  }
  return null;
}

function namedProblem(command: string, options: readonly CommandOption[]): string | null {
  for (const [index, option] of options.entries()) {
    const described = option.description.trim();
    if (!NAME_PATTERN.test(option.name) || described === "" || chars(described) > Limits.COMMAND_DESCRIPTION || !controlFree(described, false)) {
      return `option ${JSON.stringify(option.name)} of ${command} needs a valid name and a description`;
    }
    if (options.slice(0, index).some((earlier) => earlier.name === option.name)) {
      return `option ${option.name} appears twice in ${command}`;
    }
  }
  return null;
}

function branching(type: CommandOptionType): boolean {
  return type === "subcommand" || type === "subcommand_group";
}

function leavesProblem(command: string, options: readonly CommandOption[]): string | null {
  if (options.length > Limits.COMMAND_OPTIONS) {
    return `${command} cannot have more than ${Limits.COMMAND_OPTIONS} options`;
  }
  const named = namedProblem(command, options);
  if (named !== null) {
    return named;
  }
  let optionalSeen = false;
  for (const option of options) {
    if (branching(option.type)) {
      return `${option.name} cannot be nested at this depth in ${command}`;
    }
    const problem = leafProblem(command, option);
    if (problem !== null) {
      return problem;
    }
    if (option.required === true && optionalSeen) {
      return `required options of ${command} must come before optional ones`;
    }
    optionalSeen ||= option.required !== true;
  }
  return null;
}

function branchesProblem(command: string, options: readonly CommandOption[], depth: number): string | null {
  if (options.length > Limits.COMMAND_SUBCOMMANDS) {
    return `${command} cannot have more than ${Limits.COMMAND_SUBCOMMANDS} subcommands`;
  }
  const named = namedProblem(command, options);
  if (named !== null) {
    return named;
  }
  for (const option of options) {
    if (
      option.required === true ||
      (option.choices ?? []).length > 0 ||
      option.autocomplete === true ||
      option.min_value !== undefined ||
      option.max_value !== undefined ||
      option.min_length !== undefined ||
      option.max_length !== undefined
    ) {
      return `subcommand ${option.name} of ${command} takes only a name, a description and options`;
    }
    const path = `${command} ${option.name}`;
    const inner = option.options ?? [];
    let problem: string | null;
    if (option.type === "subcommand") {
      problem = leavesProblem(path, inner);
    } else if (option.type === "subcommand_group" && depth === 0) {
      problem =
        inner.length === 0 || inner.some((entry) => entry.type !== "subcommand")
          ? `group ${path} holds subcommands only`
          : branchesProblem(path, inner, depth + 1);
    } else {
      problem = `${path} mixes subcommands with ordinary options`;
    }
    if (problem !== null) {
      return problem;
    }
  }
  return null;
}

export function isContextMenuName(name: string): boolean {
  const length = [...name].length;
  return length >= 1 && length <= Limits.COMMAND_NAME && name.trim() === name && controlFree(name, false);
}

function permissionsProblem(spec: CommandSpec): string | null {
  const bits = spec.default_member_permissions;
  if (bits === undefined || bits === null) {
    return null;
  }
  return Number.isSafeInteger(bits) && bits >= 0 ? null : `default_member_permissions of ${spec.name} must be a non-negative integer`;
}

function listProblem(spec: CommandSpec, list: readonly string[] | undefined, known: readonly string[], what: string): string | null {
  if (list === undefined) {
    return null;
  }
  if (list.length === 0) {
    return `command ${spec.name} needs at least one ${what}`;
  }
  if (new Set(list).size !== list.length) {
    return `command ${spec.name} lists the same ${what} twice`;
  }
  const unknown = list.find((entry) => !known.includes(entry));
  return unknown === undefined ? null : `command ${spec.name} names an unknown ${what}: ${JSON.stringify(unknown)}`;
}

function placesProblem(spec: CommandSpec): string | null {
  const problem =
    listProblem(spec, spec.contexts, Object.values(InteractionContexts), "context") ??
    listProblem(spec, spec.integration_types, Object.values(IntegrationTypes), "installation");
  if (problem !== null) {
    return problem;
  }
  const contexts = spec.contexts ?? [];
  if (contexts.includes("private_channel") && spec.integration_types !== undefined && !spec.integration_types.includes("user_install")) {
    return `command ${spec.name} runs in private conversations only when a person can install it`;
  }
  if (contexts.includes("bot_dm") && (spec.type ?? 1) !== 1) {
    return `context menu ${spec.name} cannot run in direct messages`;
  }
  return null;
}

function contextProblem(spec: CommandSpec): string | null {
  if (!isContextMenuName(spec.name)) {
    return `context menu name ${JSON.stringify(spec.name)} must be 1 to 32 characters without surrounding spaces`;
  }
  if (spec.description !== "" || (spec.options ?? []).length > 0) {
    return `context menu ${spec.name} takes neither a description nor options`;
  }
  return permissionsProblem(spec);
}

export function commandProblem(spec: CommandSpec): string | null {
  const places = placesProblem(spec);
  if (places !== null) {
    return places;
  }
  const type = spec.type ?? 1;
  if (type !== 1 && type !== 2 && type !== 3) {
    return `command type of ${spec.name} must be 1 (slash), 2 (user menu) or 3 (message menu)`;
  }
  if (type !== 1) {
    return contextProblem(spec);
  }
  const permissions = permissionsProblem(spec);
  if (permissions !== null) {
    return permissions;
  }
  if (!NAME_PATTERN.test(spec.name)) {
    return `command name ${JSON.stringify(spec.name)} must be 1 to 32 lowercase letters, digits, '-' or '_'`;
  }
  const described = spec.description.trim();
  if (described === "" || chars(described) > Limits.COMMAND_DESCRIPTION || !controlFree(described, false)) {
    return `command ${spec.name} needs a description of 1 to 100 characters`;
  }
  const options = spec.options ?? [];
  if (new TextEncoder().encode(JSON.stringify(options)).length > Limits.COMMAND_OPTIONS_JSON_BYTES) {
    return `the options of ${spec.name} exceed ${Limits.COMMAND_OPTIONS_JSON_BYTES} bytes`;
  }
  return options.some((option) => branching(option.type)) ? branchesProblem(spec.name, options, 0) : leavesProblem(spec.name, options);
}

const TYPE_LABELS: Readonly<Record<number, string>> = { 1: "slash command", 2: "user context menu", 3: "message context menu" };

export function validateCommands(specs: readonly CommandSpec[]): CommandSpec[] {
  const counts = new Map<number, number>();
  const names = new Set<string>();
  for (const spec of specs) {
    const problem = commandProblem(spec);
    if (problem !== null) {
      throw new BuilderError(problem);
    }
    const type = spec.type ?? 1;
    const key = `${type}:${spec.name}`;
    if (names.has(key)) {
      throw new BuilderError(`the ${TYPE_LABELS[type] ?? "command"} ${spec.name} is declared twice`);
    }
    names.add(key);
    counts.set(type, (counts.get(type) ?? 0) + 1);
  }
  if ((counts.get(1) ?? 0) > Limits.COMMANDS_PER_APPLICATION) {
    throw new BuilderError(`an application registers at most ${Limits.COMMANDS_PER_APPLICATION} slash commands`);
  }
  for (const type of [2, 3]) {
    if ((counts.get(type) ?? 0) > Limits.CONTEXT_MENUS_PER_TYPE) {
      throw new BuilderError(`an application registers at most ${Limits.CONTEXT_MENUS_PER_TYPE} ${TYPE_LABELS[type]}s per scope`);
    }
  }
  return specs.map((spec) => structuredClone(spec));
}

export type ContextMenuType = "user" | "message";

function menuType(type: ContextMenuType | 2 | 3): 2 | 3 {
  if (type === "user" || type === 2) {
    return 2;
  }
  if (type === "message" || type === 3) {
    return 3;
  }
  throw new BuilderError(`a context menu is of type user (2) or message (3), got ${String(type)}`);
}

function memberPermissions(bits: number | bigint | null): number | null {
  if (bits === null) {
    return null;
  }
  const value = typeof bits === "bigint" ? Number(bits) : bits;
  if (!Number.isSafeInteger(value) || value < 0) {
    throw new BuilderError("default member permissions are a non-negative integer of permission bits, or null for everyone");
  }
  return value;
}

export class ContextMenuCommandBuilder {
  #name = "";
  #type: 2 | 3;
  #permissions: number | null = null;
  #contexts: InteractionContext[] | null = null;
  #installations: IntegrationType[] | null = null;

  constructor(type: ContextMenuType | 2 | 3 = "user", name?: string) {
    this.#type = menuType(type);
    if (name !== undefined) {
      this.setName(name);
    }
  }

  static user(name: string): ContextMenuCommandBuilder {
    return new ContextMenuCommandBuilder("user", name);
  }

  static message(name: string): ContextMenuCommandBuilder {
    return new ContextMenuCommandBuilder("message", name);
  }

  get commandName(): string {
    return this.#name;
  }

  get type(): 2 | 3 {
    return this.#type;
  }

  setName(name: string): this {
    if (!isContextMenuName(name)) {
      throw new BuilderError(`a context menu name holds 1 to ${Limits.COMMAND_NAME} characters without surrounding spaces, got ${JSON.stringify(name)}`);
    }
    this.#name = name;
    return this;
  }

  setType(type: ContextMenuType | 2 | 3): this {
    this.#type = menuType(type);
    return this;
  }

  setDefaultMemberPermissions(bits: number | bigint | null): this {
    this.#permissions = memberPermissions(bits);
    return this;
  }

  setContexts(...contexts: InteractionContext[]): this {
    this.#contexts = [...contexts];
    return this;
  }

  setIntegrationTypes(...types: IntegrationType[]): this {
    this.#installations = [...types];
    return this;
  }

  toJSON(): CommandSpec {
    if (this.#name === "") {
      throw new BuilderError("a context menu needs a name");
    }
    const spec: CommandSpec = {
      name: this.#name,
      description: "",
      type: this.#type,
      ...(this.#permissions === null ? {} : { default_member_permissions: this.#permissions }),
      ...(this.#contexts === null ? {} : { contexts: [...this.#contexts] }),
      ...(this.#installations === null ? {} : { integration_types: [...this.#installations] }),
    };
    const problem = commandProblem(spec);
    if (problem !== null) {
      throw new BuilderError(problem);
    }
    return spec;
  }
}

export class SlashCommandOptionBuilder {
  #data: CommandOption;

  constructor(type: CommandOptionType) {
    if (branching(type)) {
      throw new BuilderError("use addSubcommand or addSubcommandGroup for subcommands");
    }
    this.#data = { name: "", description: "", type };
  }

  get type(): CommandOptionType {
    return this.#data.type;
  }

  setName(name: string): this {
    this.#data.name = commandName(name);
    return this;
  }

  setDescription(description: string): this {
    this.#data.description = commandDescription(description);
    return this;
  }

  setRequired(required = true): this {
    this.#data.required = required;
    return this;
  }

  addChoices(...choices: CommandChoice[]): this {
    this.#data.choices = [...(this.#data.choices ?? []), ...choices.map((choice) => ({ ...choice }))];
    return this;
  }

  setAutocomplete(autocomplete = true): this {
    this.#data.autocomplete = autocomplete;
    return this;
  }

  setMinValue(min: number): this {
    this.#data.min_value = min;
    return this;
  }

  setMaxValue(max: number): this {
    this.#data.max_value = max;
    return this;
  }

  setMinLength(min: number): this {
    this.#data.min_length = min;
    return this;
  }

  setMaxLength(max: number): this {
    this.#data.max_length = max;
    return this;
  }

  toJSON(): CommandOption {
    if (this.#data.name === "" || this.#data.description === "") {
      throw new BuilderError("an option needs a name and a description");
    }
    const problem = leafProblem(this.#data.name, this.#data);
    if (problem !== null) {
      throw new BuilderError(problem);
    }
    const { autocomplete, ...rest } = structuredClone(this.#data);
    return autocomplete === true ? { ...rest, autocomplete: true } : rest;
  }
}

export type OptionConfigurator = (option: SlashCommandOptionBuilder) => SlashCommandOptionBuilder;

abstract class OptionHolder {
  protected name = "";
  protected description = "";
  protected options: Array<CommandOption | { toJSON(): CommandOption }> = [];

  setName(name: string): this {
    this.name = commandName(name);
    return this;
  }

  setDescription(description: string): this {
    this.description = commandDescription(description);
    return this;
  }

  protected addTyped(type: CommandOptionType, configure: OptionConfigurator): this {
    this.options.push(configure(new SlashCommandOptionBuilder(type)));
    return this;
  }

  addStringOption(configure: OptionConfigurator): this {
    return this.addTyped("string", configure);
  }

  addIntegerOption(configure: OptionConfigurator): this {
    return this.addTyped("integer", configure);
  }

  addNumberOption(configure: OptionConfigurator): this {
    return this.addTyped("number", configure);
  }

  addBooleanOption(configure: OptionConfigurator): this {
    return this.addTyped("boolean", configure);
  }

  addUserOption(configure: OptionConfigurator): this {
    return this.addTyped("user", configure);
  }

  addChannelOption(configure: OptionConfigurator): this {
    return this.addTyped("channel", configure);
  }

  addRoleOption(configure: OptionConfigurator): this {
    return this.addTyped("role", configure);
  }

  addMentionableOption(configure: OptionConfigurator): this {
    return this.addTyped("mentionable", configure);
  }

  protected builtOptions(): CommandOption[] {
    return this.options.map((option) => ("toJSON" in option ? option.toJSON() : structuredClone(option)));
  }

  protected requireNamed(kind: string): void {
    if (this.name === "" || this.description === "") {
      throw new BuilderError(`a ${kind} needs a name and a description`);
    }
  }
}

export class SlashCommandSubcommandBuilder extends OptionHolder {
  toJSON(): CommandOption {
    this.requireNamed("subcommand");
    const options = this.builtOptions();
    const problem = leavesProblem(this.name, options);
    if (problem !== null) {
      throw new BuilderError(problem);
    }
    return { name: this.name, description: this.description, type: "subcommand", ...(options.length > 0 ? { options } : {}) };
  }
}

export class SlashCommandSubcommandGroupBuilder {
  #name = "";
  #description = "";
  #subcommands: SlashCommandSubcommandBuilder[] = [];

  setName(name: string): this {
    this.#name = commandName(name);
    return this;
  }

  setDescription(description: string): this {
    this.#description = commandDescription(description);
    return this;
  }

  addSubcommand(configure: (subcommand: SlashCommandSubcommandBuilder) => SlashCommandSubcommandBuilder): this {
    this.#subcommands.push(configure(new SlashCommandSubcommandBuilder()));
    return this;
  }

  toJSON(): CommandOption {
    if (this.#name === "" || this.#description === "") {
      throw new BuilderError("a subcommand group needs a name and a description");
    }
    if (this.#subcommands.length === 0) {
      throw new BuilderError(`group ${this.#name} holds subcommands only`);
    }
    return { name: this.#name, description: this.#description, type: "subcommand_group", options: this.#subcommands.map((entry) => entry.toJSON()) };
  }
}

export class SlashCommandBuilder extends OptionHolder {
  #branches: Array<SlashCommandSubcommandBuilder | SlashCommandSubcommandGroupBuilder> = [];
  #permissions: number | null = null;
  #contexts: InteractionContext[] | null = null;
  #installations: IntegrationType[] | null = null;

  setDefaultMemberPermissions(bits: number | bigint | null): this {
    this.#permissions = memberPermissions(bits);
    return this;
  }

  setContexts(...contexts: InteractionContext[]): this {
    this.#contexts = [...contexts];
    return this;
  }

  setIntegrationTypes(...types: IntegrationType[]): this {
    this.#installations = [...types];
    return this;
  }

  addSubcommand(configure: (subcommand: SlashCommandSubcommandBuilder) => SlashCommandSubcommandBuilder): this {
    this.#branches.push(configure(new SlashCommandSubcommandBuilder()));
    return this;
  }

  addSubcommandGroup(configure: (group: SlashCommandSubcommandGroupBuilder) => SlashCommandSubcommandGroupBuilder): this {
    this.#branches.push(configure(new SlashCommandSubcommandGroupBuilder()));
    return this;
  }

  get commandName(): string {
    return this.name;
  }

  toJSON(): CommandSpec {
    this.requireNamed("command");
    if (this.#branches.length > 0 && this.options.length > 0) {
      throw new BuilderError(`${this.name} mixes subcommands with ordinary options`);
    }
    const options = this.#branches.length > 0 ? this.#branches.map((branch) => branch.toJSON()) : this.builtOptions();
    const spec: CommandSpec = {
      name: this.name,
      description: this.description,
      ...(options.length > 0 ? { options } : {}),
      ...(this.#permissions === null ? {} : { default_member_permissions: this.#permissions }),
      ...(this.#contexts === null ? {} : { contexts: [...this.#contexts] }),
      ...(this.#installations === null ? {} : { integration_types: [...this.#installations] }),
    };
    const problem = commandProblem(spec);
    if (problem !== null) {
      throw new BuilderError(problem);
    }
    return spec;
  }
}
