import type { ApplicationCommand, OptionValue, RichEmbed } from "./appTypes";

export type IntentFlag = { bit: number; key: string; label: string; hint: string };

export const INTENT_GUILDS = 1 << 0;
export const INTENT_GUILD_MEMBERS = 1 << 1;
export const INTENT_GUILD_VOICE_STATES = 1 << 7;
export const INTENT_GUILD_MESSAGES = 1 << 9;
export const INTENT_GUILD_REACTIONS = 1 << 10;
export const INTENT_DIRECT_MESSAGES = 1 << 12;
export const INTENT_MESSAGE_CONTENT = 1 << 15;
export const SLASH_SUGGESTION_LIMIT = 8;
export const INTERACTION_WAIT_MS = 5_500;

export const INTENT_FLAGS: readonly IntentFlag[] = [
  { bit: INTENT_GUILDS, key: "GUILDS", label: "Serveurs", hint: "Serveurs, salons, rôles et fils." },
  { bit: INTENT_GUILD_MEMBERS, key: "GUILD_MEMBERS", label: "Membres", hint: "Arrivées, départs et rôles des membres." },
  {
    bit: INTENT_GUILD_VOICE_STATES,
    key: "GUILD_VOICE_STATES",
    label: "États vocaux",
    hint: "Qui rejoint ou quitte les salons vocaux.",
  },
  { bit: INTENT_GUILD_MESSAGES, key: "GUILD_MESSAGES", label: "Messages", hint: "Messages publiés, modifiés ou supprimés." },
  {
    bit: INTENT_MESSAGE_CONTENT,
    key: "MESSAGE_CONTENT",
    label: "Contenu des messages",
    hint: "Sans lui, le texte n'est transmis que si le robot est mentionné.",
  },
  { bit: INTENT_GUILD_REACTIONS, key: "GUILD_REACTIONS", label: "Réactions", hint: "Réactions ajoutées ou retirées." },
  {
    bit: INTENT_DIRECT_MESSAGES,
    key: "DIRECT_MESSAGES",
    label: "Messages privés",
    hint: "Événements des conversations privées où figure le robot.",
  },
];

export type SlashInput = { name: string; rest: string };

export type ParsedOptions =
  | { ok: true; options: OptionValue[] }
  | { ok: false; error: string };

export function botInvitePath(applicationId: string, permissions: number): string {
  return `/bot-invite/${applicationId}?permissions=${Math.max(0, Math.trunc(permissions))}`;
}

export function botInviteLink(origin: string, applicationId: string, permissions: number): string {
  return `${origin.replace(/\/+$/, "")}${botInvitePath(applicationId, permissions)}`;
}

export function parseInvitePath(pathname: string, search: string): { applicationId: string; permissions: number } | null {
  const matched = /^\/bot-invite\/(\d{1,20})\/?$/.exec(pathname);
  if (matched === null) {
    return null;
  }
  const raw = new URLSearchParams(search).get("permissions") ?? "0";
  const permissions = /^\d{1,16}$/.test(raw) ? Number(raw) : 0;
  return { applicationId: matched[1], permissions };
}

export function slashInput(content: string): SlashInput | null {
  if (!content.startsWith("/")) {
    return null;
  }
  const matched = /^\/([a-z0-9_-]{0,32})(?:\s([\s\S]*))?$/.exec(content);
  if (matched === null) {
    return null;
  }
  return { name: matched[1], rest: matched[2] ?? "" };
}

export function slashSuggestions<T extends ApplicationCommand>(commands: readonly T[], content: string): T[] {
  const matched = /^\/([a-z0-9_-]{0,32})$/.exec(content);
  if (matched === null) {
    return [];
  }
  const typed = matched[1];
  return commands
    .filter((command) => command.name.startsWith(typed))
    .sort((left, right) => left.name.localeCompare(right.name))
    .slice(0, SLASH_SUGGESTION_LIMIT);
}

export function findCommand<T extends ApplicationCommand>(commands: readonly T[], content: string): T | null {
  const input = slashInput(content.trim());
  if (input === null || input.name === "") {
    return null;
  }
  return commands.find((command) => command.name === input.name) ?? null;
}

function coerce(kind: string, raw: string): string | number | boolean | null {
  const value = raw.trim();
  if (value === "") {
    return null;
  }
  if (kind === "integer") {
    return /^-?\d{1,15}$/.test(value) ? Number(value) : null;
  }
  if (kind === "boolean") {
    const lowered = value.toLowerCase();
    if (["true", "oui", "vrai", "1", "yes"].includes(lowered)) {
      return true;
    }
    if (["false", "non", "faux", "0", "no"].includes(lowered)) {
      return false;
    }
    return null;
  }
  if (kind === "user" || kind === "channel") {
    const matched = /^<[@#]!?(\d{1,20})>$/.exec(value) ?? /^(\d{1,20})$/.exec(value);
    return matched === null ? null : matched[1];
  }
  return value;
}

export function commandOptions(command: ApplicationCommand, rest: string): ParsedOptions {
  const declared = command.options ?? [];
  const named = new Map<string, string>();
  const pattern = /([a-z0-9_-]{1,32}):/g;
  const marks: Array<{ name: string; start: number; end: number }> = [];
  for (const found of rest.matchAll(pattern)) {
    const at = found.index ?? 0;
    const boundary = at === 0 || /\s/.test(rest[at - 1]);
    if (boundary && declared.some((option) => option.name === found[1])) {
      marks.push({ name: found[1], start: at, end: at + found[0].length });
    }
  }
  if (marks.length === 0) {
    const first = declared[0];
    if (first !== undefined && rest.trim() !== "") {
      named.set(first.name, rest);
    }
  } else {
    if (rest.slice(0, marks[0].start).trim() !== "") {
      const first = declared[0];
      if (first === undefined || marks.some((mark) => mark.name === first.name)) {
        return { ok: false, error: `Texte hors option avant ${marks[0].name}:` };
      }
      named.set(first.name, rest.slice(0, marks[0].start));
    }
    marks.forEach((mark, index) => {
      const next = marks[index + 1];
      named.set(mark.name, rest.slice(mark.end, next === undefined ? rest.length : next.start));
    });
  }
  const options: OptionValue[] = [];
  for (const option of declared) {
    const raw = named.get(option.name);
    if (raw === undefined || raw.trim() === "") {
      if (option.required === true) {
        return { ok: false, error: `L'option ${option.name} est obligatoire.` };
      }
      continue;
    }
    const value = coerce(option.type, raw);
    if (value === null) {
      return { ok: false, error: `Valeur invalide pour ${option.name} (${optionLabel(option.type)}).` };
    }
    options.push({ name: option.name, value });
  }
  return { ok: true, options };
}

export function optionLabel(kind: string): string {
  switch (kind) {
    case "integer":
      return "entier";
    case "boolean":
      return "oui ou non";
    case "user":
      return "membre";
    case "channel":
      return "salon";
    default:
      return "texte";
  }
}

export function embedColor(embed: RichEmbed): string | null {
  if (typeof embed.color !== "number" || embed.color < 0 || embed.color > 0xffffff) {
    return null;
  }
  return `#${Math.trunc(embed.color).toString(16).padStart(6, "0")}`;
}

export function toggledBit(mask: number, bit: number, on: boolean): number {
  return on ? mask | bit : mask & ~bit;
}
