import type {
  ActionRow,
  ButtonComponent,
  ButtonStyle,
  Component,
  RichEmbed,
  SelectMenuComponent,
  SelectOption,
} from "./types.ts";

export const Limits = {
  EMBED_TITLE: 256,
  EMBED_DESCRIPTION: 4_096,
  EMBED_FIELDS: 25,
  EMBED_FIELD_NAME: 256,
  EMBED_FIELD_VALUE: 1_024,
  EMBED_FOOTER: 2_048,
  EMBED_TOTAL: 6_000,
  ROW_COMPONENTS: 5,
  MESSAGE_ROWS: 5,
  CUSTOM_ID: 100,
  BUTTON_LABEL: 80,
  SELECT_OPTIONS: 25,
} as const;

function bounded(label: string, text: string, max: number): string {
  if (text.trim() === "" || [...text].length > max) {
    throw new RangeError(`${label} must hold 1 to ${max} characters`);
  }
  return text;
}

export function parseColor(color: number | string): number {
  const value = typeof color === "number" ? color : Number.parseInt(color.replace(/^#/, ""), 16);
  if (!Number.isInteger(value) || value < 0 || value > 0xffffff) {
    throw new RangeError(`color must be an RGB value between 0 and 0xFFFFFF, got ${String(color)}`);
  }
  return value;
}

export function embedLength(embed: RichEmbed): number {
  const parts = [embed.title, embed.description, embed.footer?.text, ...(embed.fields ?? []).flatMap((field) => [field.name, field.value])];
  return parts.reduce((total, part) => total + (part === undefined ? 0 : [...part].length), 0);
}

export class EmbedBuilder {
  #data: RichEmbed = {};

  setTitle(title: string): this {
    this.#data.title = bounded("title", title, Limits.EMBED_TITLE);
    return this;
  }

  setDescription(description: string): this {
    this.#data.description = bounded("description", description, Limits.EMBED_DESCRIPTION);
    return this;
  }

  setUrl(url: string): this {
    if (!url.startsWith("https://")) {
      throw new RangeError("embed links must use https://");
    }
    this.#data.url = url;
    return this;
  }

  setColor(color: number | string): this {
    this.#data.color = parseColor(color);
    return this;
  }

  addField(name: string, value: string, inline = false): this {
    const fields = this.#data.fields ?? [];
    if (fields.length >= Limits.EMBED_FIELDS) {
      throw new RangeError(`an embed holds at most ${Limits.EMBED_FIELDS} fields`);
    }
    fields.push({
      name: bounded("field name", name, Limits.EMBED_FIELD_NAME),
      value: bounded("field value", value, Limits.EMBED_FIELD_VALUE),
      inline,
    });
    this.#data.fields = fields;
    return this;
  }

  setFooter(text: string): this {
    this.#data.footer = { text: bounded("footer", text, Limits.EMBED_FOOTER) };
    return this;
  }

  setThumbnail(url: string): this {
    this.#data.thumbnail = { url };
    return this;
  }

  toJSON(): RichEmbed {
    if (embedLength(this.#data) > Limits.EMBED_TOTAL) {
      throw new RangeError(`an embed holds at most ${Limits.EMBED_TOTAL} characters in total`);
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

  setLabel(label: string): this {
    this.#data.label = bounded("label", label, Limits.BUTTON_LABEL);
    return this;
  }

  setEmoji(emoji: string): this {
    this.#data.emoji = emoji;
    return this;
  }

  setCustomId(customId: string): this {
    this.#data.custom_id = bounded("custom_id", customId, Limits.CUSTOM_ID);
    return this;
  }

  setUrl(url: string): this {
    if (!url.startsWith("https://")) {
      throw new RangeError("link buttons must use https://");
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
      throw new RangeError("a link button needs a url and no custom_id");
    }
    if (!linked && this.#data.custom_id === undefined) {
      throw new RangeError("a button needs a custom_id");
    }
    if (this.#data.label === undefined && this.#data.emoji === undefined) {
      throw new RangeError("a button needs a label or an emoji");
    }
    return { ...this.#data };
  }
}

export class SelectMenuBuilder {
  #data: SelectMenuComponent;

  constructor(customId: string) {
    this.#data = { type: "select", custom_id: bounded("custom_id", customId, Limits.CUSTOM_ID), options: [] };
  }

  setPlaceholder(placeholder: string): this {
    this.#data.placeholder = placeholder;
    return this;
  }

  addOption(option: SelectOption): this {
    if (this.#data.options.length >= Limits.SELECT_OPTIONS) {
      throw new RangeError(`a menu holds at most ${Limits.SELECT_OPTIONS} options`);
    }
    this.#data.options.push({ ...option });
    return this;
  }

  setRange(min: number, max: number): this {
    this.#data.min_values = min;
    this.#data.max_values = max;
    return this;
  }

  toJSON(): SelectMenuComponent {
    if (this.#data.options.length === 0) {
      throw new RangeError("a menu needs at least one option");
    }
    return { ...this.#data, options: this.#data.options.map((option) => ({ ...option })) };
  }
}

type Buildable = Component | { toJSON(): Component };

function built(part: Buildable): Component {
  return "toJSON" in part ? part.toJSON() : part;
}

export class ActionRowBuilder {
  #components: Component[] = [];

  addComponents(...parts: Buildable[]): this {
    for (const part of parts) {
      this.#components.push(built(part));
    }
    return this;
  }

  toJSON(): ActionRow {
    const selects = this.#components.filter((component) => component.type === "select").length;
    if (this.#components.length === 0 || this.#components.length > Limits.ROW_COMPONENTS) {
      throw new RangeError(`a row holds 1 to ${Limits.ROW_COMPONENTS} components`);
    }
    if (selects > 0 && this.#components.length > 1) {
      throw new RangeError("a menu sits alone in its row");
    }
    return { components: this.#components.map((component) => ({ ...component })) };
  }
}

export function rows(...parts: Array<ActionRow | ActionRowBuilder>): ActionRow[] {
  if (parts.length > Limits.MESSAGE_ROWS) {
    throw new RangeError(`a message holds at most ${Limits.MESSAGE_ROWS} rows`);
  }
  return parts.map((part) => (part instanceof ActionRowBuilder ? part.toJSON() : part));
}

export function embeds(...parts: Array<RichEmbed | EmbedBuilder>): RichEmbed[] {
  return parts.map((part) => (part instanceof EmbedBuilder ? part.toJSON() : part));
}
