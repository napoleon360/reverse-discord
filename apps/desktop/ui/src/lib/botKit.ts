import type { ChannelKind, Id } from "./api";
import type {
  ApplicationCommand,
  CommandChoice,
  CommandOption,
  EntitySelectComponent,
  ModalValue,
  OptionValue,
  RichEmbed,
  SelectComponent,
  TextInput,
} from "./appTypes";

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

export function findCommand<T extends ApplicationCommand>(
  commands: readonly T[],
  content: string,
  chosen: string | null = null,
): T | null {
  const input = slashInput(content.trim());
  if (input === null || input.name === "") {
    return null;
  }
  const named = commands.filter((command) => command.name === input.name);
  return named.find((command) => command.id === chosen) ?? named[0] ?? null;
}

function branching(option: CommandOption): boolean {
  return option.type === "subcommand" || option.type === "subcommand_group";
}

export type CommandBranch = {
  path: CommandOption[];
  leaves: CommandOption[];
  rest: string;
  complete: boolean;
  candidates: CommandOption[];
};

export function commandBranch(command: ApplicationCommand, rest: string): CommandBranch {
  let specs = command.options ?? [];
  const path: CommandOption[] = [];
  let remaining = rest;
  while (specs.some(branching)) {
    const matched = /^\s*([a-z0-9_-]{1,32})(?=\s|$)([\s\S]*)$/.exec(remaining);
    const spec = matched === null ? undefined : specs.find((option) => branching(option) && option.name === matched[1]);
    if (matched === null || spec === undefined) {
      return { path, leaves: [], rest: remaining, complete: false, candidates: specs.filter(branching) };
    }
    path.push(spec);
    specs = spec.options ?? [];
    remaining = matched[2];
    if (spec.type === "subcommand") {
      break;
    }
  }
  return { path, leaves: specs, rest: remaining, complete: true, candidates: [] };
}

function nest(path: CommandOption[], leaves: OptionValue[]): OptionValue[] {
  return path.reduceRight<OptionValue[]>((inner, spec) => [{ name: spec.name, options: inner }], leaves);
}

function inBounds(option: CommandOption, value: number): boolean {
  return (option.min_value === undefined || value >= option.min_value) && (option.max_value === undefined || value <= option.max_value);
}

function coerce(option: CommandOption, raw: string): string | number | boolean | null {
  const value = raw.trim();
  if (value === "") {
    return null;
  }
  const choices = option.choices ?? [];
  if (choices.length > 0) {
    const lowered = value.toLowerCase();
    const found = choices.find(
      (choice) => String(choice.value).toLowerCase() === lowered || choice.name.toLowerCase() === lowered,
    );
    return found === undefined ? null : found.value;
  }
  switch (option.type) {
    case "integer": {
      if (!/^-?\d{1,15}$/.test(value)) {
        return null;
      }
      const parsed = Number(value);
      return inBounds(option, parsed) ? parsed : null;
    }
    case "number": {
      if (!/^-?\d{1,15}(?:[.,]\d{1,10})?$/.test(value)) {
        return null;
      }
      const parsed = Number(value.replace(",", "."));
      return Number.isFinite(parsed) && inBounds(option, parsed) ? parsed : null;
    }
    case "boolean": {
      const lowered = value.toLowerCase();
      if (["true", "oui", "vrai", "1", "yes"].includes(lowered)) {
        return true;
      }
      if (["false", "non", "faux", "0", "no"].includes(lowered)) {
        return false;
      }
      return null;
    }
    case "user":
    case "channel": {
      const matched = /^<[@#]!?(\d{1,20})>$/.exec(value) ?? /^(\d{1,20})$/.exec(value);
      return matched === null ? null : matched[1];
    }
    case "role": {
      const matched = /^<@&(\d{1,20})>$/.exec(value) ?? /^(\d{1,20})$/.exec(value);
      return matched === null ? null : matched[1];
    }
    case "mentionable": {
      const matched = /^<@[!&]?(\d{1,20})>$/.exec(value) ?? /^(\d{1,20})$/.exec(value);
      return matched === null ? null : matched[1];
    }
    case "subcommand":
    case "subcommand_group":
      return null;
    default: {
      const length = [...value].length;
      const min = Math.max(1, option.min_length ?? 1);
      const max = Math.min(1000, option.max_length ?? 1000);
      return length >= min && length <= max ? value : null;
    }
  }
}

type Mark = { name: string; start: number; end: number };

function optionMarks(declared: CommandOption[], rest: string): Mark[] {
  const marks: Mark[] = [];
  for (const found of rest.matchAll(/([a-z0-9_-]{1,32}):/g)) {
    const at = found.index ?? 0;
    const boundary = at === 0 || /\s/.test(rest[at - 1]);
    if (boundary && declared.some((option) => option.name === found[1])) {
      marks.push({ name: found[1], start: at, end: at + found[0].length });
    }
  }
  return marks;
}

function namedValues(declared: CommandOption[], rest: string): Map<string, string> | string {
  const named = new Map<string, string>();
  const marks = optionMarks(declared, rest);
  if (marks.length === 0) {
    const first = declared[0];
    if (first !== undefined && rest.trim() !== "") {
      named.set(first.name, rest);
    }
    return named;
  }
  if (rest.slice(0, marks[0].start).trim() !== "") {
    const first = declared[0];
    if (first === undefined || marks.some((mark) => mark.name === first.name)) {
      return `Texte hors option avant ${marks[0].name}:`;
    }
    named.set(first.name, rest.slice(0, marks[0].start));
  }
  marks.forEach((mark, index) => {
    const next = marks[index + 1];
    named.set(mark.name, rest.slice(mark.end, next === undefined ? rest.length : next.start));
  });
  return named;
}

export function optionHint(option: CommandOption): string {
  const label = optionLabel(option.type);
  if ((option.choices ?? []).length > 0) {
    return `${label} : ${(option.choices ?? []).map((choice) => choice.name).join(", ")}`;
  }
  if (option.min_value !== undefined || option.max_value !== undefined) {
    return `${label} entre ${option.min_value ?? "…"} et ${option.max_value ?? "…"}`;
  }
  return label;
}

export function commandOptions(command: ApplicationCommand, rest: string): ParsedOptions {
  const branch = commandBranch(command, rest);
  if (!branch.complete) {
    const names = branch.candidates.map((candidate) => candidate.name).join(", ");
    return { ok: false, error: `Choisissez une sous-commande : ${names}.` };
  }
  const declared = branch.leaves;
  const named = namedValues(declared, branch.rest);
  if (typeof named === "string") {
    return { ok: false, error: named };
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
    const value = coerce(option, raw);
    if (value === null) {
      return { ok: false, error: `Valeur invalide pour ${option.name} (${optionHint(option)}).` };
    }
    options.push({ name: option.name, value });
  }
  return { ok: true, options: nest(branch.path, options) };
}

export type FocusedOption = {
  option: CommandOption;
  partial: string;
  start: number;
  options: OptionValue[];
};

export function focusedOption(command: ApplicationCommand, content: string): FocusedOption | null {
  const head = `/${command.name}`;
  if (!content.startsWith(`${head} `)) {
    return null;
  }
  const rest = content.slice(head.length);
  const branch = commandBranch(command, rest);
  if (!branch.complete || branch.leaves.length === 0) {
    return null;
  }
  const offset = content.length - branch.rest.length;
  const marks = optionMarks(branch.leaves, branch.rest);
  const last = marks.at(-1);
  const option = last === undefined ? branch.leaves[0] : branch.leaves.find((entry) => entry.name === last.name);
  if (option === undefined || (option.autocomplete !== true && (option.choices ?? []).length === 0)) {
    return null;
  }
  let start = last === undefined ? 0 : last.end;
  while (branch.rest[start] === " ") {
    start += 1;
  }
  const partial = branch.rest.slice(start);
  const others: OptionValue[] = marks.slice(0, -1).map((mark, index) => {
    const next = marks[index + 1];
    return { name: mark.name, value: branch.rest.slice(mark.end, next.start).trim() };
  });
  return {
    option,
    partial,
    start: offset + start,
    options: nest(branch.path, [...others, { name: option.name, value: partial }]),
  };
}

export function branchSuggestions(command: ApplicationCommand, content: string): CommandOption[] {
  const head = `/${command.name} `;
  if (!content.startsWith(head)) {
    return [];
  }
  const branch = commandBranch(command, content.slice(head.length - 1));
  if (branch.complete) {
    return [];
  }
  const typed = /\s*([a-z0-9_-]{0,32})$/.exec(branch.rest)?.[1] ?? "";
  return branch.candidates.filter((candidate) => candidate.name.startsWith(typed)).slice(0, SLASH_SUGGESTION_LIMIT);
}

export function branchInsert(content: string, candidate: CommandOption): string {
  const trimmed = content.replace(/[a-z0-9_-]{0,32}$/, "");
  return `${trimmed}${candidate.name} `;
}

export function choiceSuggestions(option: CommandOption, partial: string): CommandChoice[] {
  const lowered = partial.trim().toLowerCase();
  return (option.choices ?? [])
    .filter((choice) => lowered === "" || choice.name.toLowerCase().includes(lowered) || String(choice.value).toLowerCase().includes(lowered))
    .slice(0, 25);
}

export function choiceInsert(content: string, focused: FocusedOption, choice: CommandChoice): string {
  return `${content.slice(0, focused.start)}${String(choice.value)} `;
}

export function optionLabel(kind: string): string {
  switch (kind) {
    case "integer":
      return "entier";
    case "number":
      return "nombre";
    case "boolean":
      return "oui ou non";
    case "user":
      return "membre";
    case "channel":
      return "salon";
    case "role":
      return "rôle";
    case "mentionable":
      return "membre ou rôle";
    case "subcommand":
    case "subcommand_group":
      return "sous-commande";
    default:
      return "texte";
  }
}

export function modalProblems(components: readonly TextInput[], values: Readonly<Record<string, string>>): Record<string, string> {
  const problems: Record<string, string> = {};
  for (const input of components) {
    const value = values[input.custom_id] ?? "";
    const length = [...value].length;
    const max = Math.min(4000, input.max_length ?? 4000);
    const min = Math.min(input.min_length ?? 0, max);
    if (value.trim() === "") {
      if (input.required !== false) {
        problems[input.custom_id] = "Ce champ est obligatoire.";
      }
      continue;
    }
    if (length < min) {
      problems[input.custom_id] = `Au moins ${min} caractères (${length} saisis).`;
    } else if (length > max) {
      problems[input.custom_id] = `Au plus ${max} caractères (${length} saisis).`;
    } else if (input.style !== "paragraph" && /[\r\n]/.test(value)) {
      problems[input.custom_id] = "Une seule ligne est attendue.";
    }
  }
  return problems;
}

export function modalPayload(components: readonly TextInput[], values: Readonly<Record<string, string>>): ModalValue[] {
  return components.map((input) => ({ custom_id: input.custom_id, value: values[input.custom_id] ?? "" }));
}

export function embedTimestamp(ms: number, locale: string, timeZone?: string): string {
  return new Intl.DateTimeFormat(locale, { dateStyle: "short", timeStyle: "short", timeZone }).format(ms);
}

export const DEFERRED_WAIT_MS = 15 * 60 * 1000;

export function deferredStale(sentAtMs: number | null, nowMs: number): boolean {
  return sentAtMs !== null && nowMs - sentAtMs > DEFERRED_WAIT_MS;
}

export function embedColor(embed: RichEmbed): string | null {
  if (typeof embed.color !== "number" || embed.color < 0 || embed.color > 0xffffff) {
    return null;
  }
  return `#${Math.trunc(embed.color).toString(16).padStart(6, "0")}`;
}

const EMBED_USER_TOKEN = /<@!?(\d{1,20})>/g;
const EMBED_ROLE_TOKEN = /<@&(\d{1,20})>/g;

export function embedTexts(embed: RichEmbed): string[] {
  const texts = [embed.title ?? "", embed.description ?? ""];
  for (const field of embed.fields ?? []) {
    texts.push(field.name, field.value);
  }
  return texts.filter((text) => text !== "");
}

export function embedMentionIds(texts: readonly string[]): { users: Id[]; roles: Id[] } {
  const users = new Set<Id>();
  const roles = new Set<Id>();
  for (const text of texts) {
    for (const [, id] of text.matchAll(EMBED_USER_TOKEN)) {
      if (id !== undefined) {
        users.add(id);
      }
    }
    for (const [, id] of text.matchAll(EMBED_ROLE_TOKEN)) {
      if (id !== undefined) {
        roles.add(id);
      }
    }
  }
  return { users: [...users], roles: [...roles] };
}

export function selectDefaults(select: SelectComponent | EntitySelectComponent): string[] {
  const limit = Math.max(1, select.max_values ?? 1);
  const wanted =
    select.type === "select"
      ? select.options.filter((option) => option.default === true).map((option) => option.value)
      : (select.default_values ?? []);
  return [...new Set(wanted)].slice(0, limit);
}

export type ChannelChoice = { id: Id; name: string; kind: ChannelKind };

export function channelChoices(channels: readonly ChannelChoice[], select: EntitySelectComponent): ChannelChoice[] {
  const kinds = select.channel_types ?? [];
  return channels.filter((channel) =>
    kinds.length > 0 ? kinds.includes(channel.kind) : channel.kind !== "category",
  );
}

export function toggledBit(mask: number, bit: number, on: boolean): number {
  return on ? mask | bit : mask & ~bit;
}

const COMMAND_USER_TYPE = 2;
const COMMAND_MESSAGE_TYPE = 3;

export function contextCommands<T extends ApplicationCommand & { application_name: string }>(
  listed: readonly T[],
  kind: "user" | "message",
): T[] {
  const wanted = kind === "user" ? COMMAND_USER_TYPE : COMMAND_MESSAGE_TYPE;
  return listed
    .filter((command) => command.type === wanted)
    .slice()
    .sort(
      (left, right) =>
        left.application_name.localeCompare(right.application_name, "fr") ||
        left.name.localeCompare(right.name, "fr"),
    );
}
