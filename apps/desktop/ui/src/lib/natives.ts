import type { InlineNode, ParsedMessage } from "./markdown";

export type MarkdownReader = (content: string) => ParsedMessage;

export type NativeName = "shrug" | "tableflip" | "unflip" | "me" | "spoiler" | "status" | "note" | "password" | "diagnostics";

type MarkPlace = "code" | "link" | "text";

type Literal = { content: string; edge: boolean; guarded: number[] };

export type NativeCommand = {
  name: NativeName;
  usage: string;
  description: string;
  sends: boolean;
  aliases?: readonly string[];
  examples?: readonly string[];
  secret?: boolean;
};

export type NativeBinding = { kind: "native"; name: NativeName } | { kind: "app"; name: string; commandId: string };

export type ParsedNative = { name: NativeName; args: string };

export type NativeRoute = "native" | "app" | "none";

export type InfoField = { label: string; value: string };

export type StatusArgs =
  | { kind: "show" }
  | { kind: "clear" }
  | { kind: "presence"; status: "online" | "idle" | "dnd" | "offline"; label: string }
  | { kind: "custom"; text: string; durationSecs: number | null };

const GATEWAY_STATES: Record<string, string> = {
  online: "temps réel connecté",
  connecting: "temps réel en cours de connexion",
  offline: "temps réel déconnecté",
};

export type DiagnosticsInput = {
  clientVersion: string;
  serverVersion: string | null;
  serverUptimeSecs: number | null;
  userAgent: string;
  desktop: boolean;
  system?: string;
  voiceTransport: string | null;
  voiceMode: string | null;
  microphone: string;
  speakers: string;
  csp: string;
  online: boolean;
  gatewayStatus: string;
  language: string;
  screen: string;
  restMs: number | null;
  gatewayMs: number | null;
  voiceMs: number | null;
};

export const CLIENT_VERSION = "0.1.0";
export const NOTE_MAX_CHARS = 1800;
export const STATUS_MAX_CHARS = 128;
export const STATUS_MIN_SECS = 60;
export const STATUS_MAX_SECS = 7 * 86_400;
export const PASSWORD_MIN = 8;
export const PASSWORD_MAX = 128;
export const PASSWORD_DEFAULT = 20;
export const PASSWORD_LETTERS = "ABCDEFGHJKLMNPQRSTUVWXYZabcdefghijkmnopqrstuvwxyz";
export const PASSWORD_DIGITS = "23456789";
export const PASSWORD_SYMBOLS = "!#$%&*+-=?@^_~";
export const SHRUG = String.raw`¯\\\_(ツ)\_/¯`;
export const TABLEFLIP = "(╯°□°)╯︵ ┻━┻";
export const UNFLIP = "┬─┬ノ( º _ ºノ)";
export const NATIVE_ORIGIN = "Intégrée à rcord";

export const NATIVE_COMMANDS: readonly NativeCommand[] = [
  { name: "diagnostics", usage: "/diagnostics", description: "Fiche technique de cette session et rapport anonymisé à copier", sends: false },
  { name: "me", usage: "/me <action>", description: "Envoie une action en italique", sends: true },
  { name: "note", usage: "/note <texte>", description: "Range une note dans Messages enregistrés sans quitter la conversation", sends: false, aliases: ["memo"], examples: ["/note acheter du pain"], secret: false },
  { name: "password", usage: "/password [longueur] [simple]", description: "Mot de passe généré sur cet appareil, jamais envoyé", sends: false, aliases: ["mdp"], examples: ["/password", "/password 32 simple"] },
  { name: "shrug", usage: "/shrug [texte]", description: "Ajoute ¯\\_(ツ)_/¯ à votre message", sends: true },
  { name: "spoiler", usage: "/spoiler <texte>", description: "Envoie un texte masqué", sends: true },
  { name: "status", usage: "/status [texte] [durée]", description: "Statut personnalisé ou présence : en ligne, absent, occupé, invisible", sends: false, aliases: ["statut"], examples: ["/status En réunion 1h", "/status occupé", "/status off"] },
  { name: "tableflip", usage: "/tableflip [texte]", description: "Ajoute (╯°□°)╯︵ ┻━┻ à votre message", sends: true },
  { name: "unflip", usage: "/unflip [texte]", description: "Ajoute ┬─┬ノ( º _ ºノ) à votre message", sends: true },
];

export const NATIVE_NAMES: readonly string[] = NATIVE_COMMANDS.flatMap((command) => [command.name, ...(command.aliases ?? [])]);

const NAME_PATTERN = /^\/([a-z]{0,32})$/;
const COMMAND_PATTERN = /^\/([a-z]{1,32})(?:\s+([\s\S]*))?$/i;
const MARKDOWN_SPECIALS = "\\*_~|`";
const MENTION_MARKS = /@|(?<=<)#/g;
const USERNAME_CHARACTER = /^[\p{L}\p{N}_.~-]$/u;
const WORD_CHARACTER = /^[\p{L}\p{N}_]$/u;
const USERNAME_MAX_CHARS = 32;
const NAME_TAIL = /[.~-]+$/u;
const PRIVATE_USE_START = 0xe000;
const LITERAL_URL = /https?:\/\/[^\s<>"'`|]+/g;
const DURATION_PART = /(\d{1,6})\s*(secondes|seconde|secs|sec|s|minutes|minute|mins|min|m|heures|heure|h|jours|jour|j|d|semaines|semaine|sem|w)/gy;
const UNIT_SECS: Readonly<Record<string, number>> = {
  s: 1,
  sec: 1,
  secs: 1,
  seconde: 1,
  secondes: 1,
  m: 60,
  min: 60,
  mins: 60,
  minute: 60,
  minutes: 60,
  h: 3_600,
  heure: 3_600,
  heures: 3_600,
  d: 86_400,
  j: 86_400,
  jour: 86_400,
  jours: 86_400,
  w: 604_800,
  sem: 604_800,
  semaine: 604_800,
  semaines: 604_800,
};
const CLEAR_WORDS: readonly string[] = ["off", "clear", "efface", "effacer", "aucun"];
const PRESENCE_WORDS: ReadonlyArray<readonly [string, "online" | "idle" | "dnd" | "offline", string]> = [
  ["en ligne", "online", "En ligne"],
  ["online", "online", "En ligne"],
  ["absent", "idle", "Absent"],
  ["idle", "idle", "Absent"],
  ["occupé", "dnd", "Ne pas déranger"],
  ["occupe", "dnd", "Ne pas déranger"],
  ["ne pas déranger", "dnd", "Ne pas déranger"],
  ["ne pas deranger", "dnd", "Ne pas déranger"],
  ["dnd", "dnd", "Ne pas déranger"],
  ["invisible", "offline", "Invisible"],
];

export function findNative(name: string): NativeCommand | null {
  const wanted = name.replace(/^\//, "").trim().toLowerCase();
  return NATIVE_COMMANDS.find((command) => command.name === wanted || (command.aliases ?? []).includes(wanted)) ?? null;
}

export function parseNative(input: string): ParsedNative | null {
  const matched = COMMAND_PATTERN.exec(input.trim());
  if (matched === null) {
    return null;
  }
  const command = findNative(matched[1]);
  return command === null ? null : { name: command.name, args: (matched[2] ?? "").trim() };
}

export function nativeSuggestions(content: string): NativeCommand[] {
  const matched = NAME_PATTERN.exec(content);
  if (matched === null) {
    return [];
  }
  const typed = matched[1];
  return NATIVE_COMMANDS.filter((command) => command.name.startsWith(typed) || (command.aliases ?? []).some((alias) => typed !== "" && alias.startsWith(typed)));
}

export function commandName(content: string): string | null {
  const matched = /^\/([a-z]{1,32})(?=\s|$)/i.exec(content.trimStart());
  return matched === null ? null : matched[1].toLowerCase();
}

export function keptBinding(binding: NativeBinding | null, content: string): NativeBinding | null {
  if (binding === null) {
    return null;
  }
  const typed = commandName(content);
  if (typed === null) {
    return null;
  }
  if (binding.kind === "app") {
    return typed === binding.name ? binding : null;
  }
  return findNative(typed)?.name === binding.name ? binding : null;
}

export function routeCommand(content: string, binding: NativeBinding | null): NativeRoute {
  const typed = commandName(content);
  if (typed === null) {
    return "none";
  }
  if (keptBinding(binding, content)?.kind === "app") {
    return "app";
  }
  return findNative(typed) !== null ? "native" : "app";
}

export function allowedInSecret(name: NativeName): boolean {
  return NATIVE_COMMANDS.find((command) => command.name === name)?.secret !== false;
}

function markPlaces(text: string, read: MarkdownReader): MarkPlace[] {
  let code = PRIVATE_USE_START;
  while (text.includes(String.fromCharCode(code))) {
    code += 1;
  }
  const marker = String.fromCharCode(code);
  const encoded = encodeURIComponent(marker);
  const places: MarkPlace[] = [];
  const note = (value: string, place: MarkPlace): void => {
    for (const character of value) {
      if (character === marker) {
        places.push(place);
      }
    }
  };
  const visit = (nodes: readonly InlineNode[]): void => {
    for (const node of nodes) {
      if (node.kind === "text" || node.kind === "code") {
        note(node.text, node.kind);
      } else if (node.kind === "link") {
        note(node.text, "link");
        if (node.masked === true) {
          note(node.url.split(encoded).join(marker), "link");
        }
      } else if ("children" in node) {
        visit(node.children);
      }
    }
  };
  for (const block of read(text.replace(MENTION_MARKS, `${marker}$&`)).blocks) {
    if (block.kind === "codeblock") {
      note(block.text, "code");
    } else {
      visit(block.children);
    }
  }
  return places;
}

function opensMention(text: string, index: number): boolean {
  return text[index] === "@" || (text[index] === "<" && (text[index + 1] === "@" || text[index + 1] === "#"));
}

function addressSpans(text: string, read: MarkdownReader): Map<number, string> {
  const spans = new Map<number, string>();
  for (const found of text.matchAll(LITERAL_URL)) {
    const index = found.index ?? 0;
    const previous = text[index - 1];
    if (previous !== undefined && WORD_CHARACTER.test(previous)) {
      continue;
    }
    const first = read(found[0]).blocks[0];
    const node = first === undefined || first.kind === "codeblock" ? undefined : first.children[0];
    if (node !== undefined && node.kind === "link" && node.masked !== true && found[0].startsWith(node.text)) {
      spans.set(index, node.text);
    }
  }
  return spans;
}

function literalPass(text: string, places: readonly MarkPlace[], spans: ReadonlyMap<number, string>): Literal {
  let content = "";
  let edge = false;
  let named = false;
  const guarded: number[] = [];
  let mark = 0;
  let index = 0;
  while (index < text.length) {
    const character = text[index];
    const address = spans.get(index);
    if (address !== undefined) {
      for (let at = address.indexOf("@"); at !== -1; at = address.indexOf("@", at + 1)) {
        guarded.push(content.length + at);
        mark += 1;
      }
      content += address;
      index += address.length;
      continue;
    }
    if (character === "\\") {
      let end = index;
      while (text[end] === "\\") {
        end += 1;
      }
      const run = text.slice(index, end);
      content += opensMention(text, end) && places[mark] === "text" ? run : run.replace(/\\/g, "\\\\");
      index = end;
      continue;
    }
    if (character === "@" || (character === "#" && text[index - 1] === "<")) {
      const place = places[mark];
      mark += 1;
      index += 1;
      if (place !== "text") {
        content += `\\${character}`;
        continue;
      }
      content += character;
      const before = text[index - 2];
      let run = 0;
      while (text[index - 2 - run] === "\\") {
        run += 1;
      }
      if (character !== "@" || run % 2 === 1 || before === "<" || (run === 0 && before !== undefined && WORD_CHARACTER.test(before))) {
        continue;
      }
      const opening = index - 1;
      let end = index;
      for (let taken = 0; taken < USERNAME_MAX_CHARS; taken += 1) {
        const point = text.codePointAt(end);
        const unit = point === undefined ? "" : String.fromCodePoint(point);
        if (unit === "" || !USERNAME_CHARACTER.test(unit)) {
          break;
        }
        end += unit.length;
      }
      const typed = text.slice(index, end);
      const tail = NAME_TAIL.exec(typed)?.[0] ?? "";
      const name = typed.slice(0, typed.length - tail.length) + tail.replace(/~/g, "\\~");
      content += name;
      named = true;
      edge ||= opening === 0;
      index = end;
      continue;
    }
    content += MARKDOWN_SPECIALS.includes(character) ? `\\${character}` : character;
    index += 1;
  }
  const last = content.at(-1);
  const glued = last !== undefined && USERNAME_CHARACTER.test(last) && content.at(-2) !== "\\";
  return { content, edge: edge || (named && glued), guarded };
}

function linkedMarks(message: string, guarded: readonly number[], read: MarkdownReader): boolean {
  if (guarded.length === 0) {
    return true;
  }
  const places = markPlaces(message, read);
  const ordinals = new Map<number, number>();
  for (const found of message.matchAll(MENTION_MARKS)) {
    ordinals.set(found.index ?? 0, ordinals.size);
  }
  return guarded.every((offset) => places[ordinals.get(offset) ?? -1] === "link");
}

function actionMark(literal: Literal): string {
  return literal.edge || (literal.content.includes("_") && !literal.content.includes("*")) ? "*" : "_";
}

function literalMessage(text: string, read: MarkdownReader, wrapper: (literal: Literal) => string): string {
  const places = markPlaces(text, read);
  const spans = addressSpans(text, read);
  const attempts: ReadonlyMap<number, string>[] = [spans, new Map([...spans].filter(([, address]) => !/[*_~]/.test(address))), new Map()];
  let message = "";
  for (const kept of attempts) {
    const literal = literalPass(text, places, kept);
    const mark = wrapper(literal);
    message = `${mark}${literal.content}${mark}`;
    if (linkedMarks(message, literal.guarded.map((offset) => offset + mark.length), read)) {
      return message;
    }
  }
  return message;
}

export function chatText(name: NativeName, args: string, read: MarkdownReader): { ok: true; content: string } | { ok: false; error: string } {
  const text = args.trim();
  switch (name) {
    case "shrug":
      return { ok: true, content: text === "" ? SHRUG : `${text} ${SHRUG}` };
    case "tableflip":
      return { ok: true, content: text === "" ? TABLEFLIP : `${text} ${TABLEFLIP}` };
    case "unflip":
      return { ok: true, content: text === "" ? UNFLIP : `${text} ${UNFLIP}` };
    case "me":
      return text === "" ? { ok: false, error: "Indiquez une action : /me <action>." } : { ok: true, content: literalMessage(text.replace(/\s+/g, " "), read, actionMark) };
    case "spoiler":
      return text === "" ? { ok: false, error: "Indiquez le texte à masquer : /spoiler <texte>." } : { ok: true, content: literalMessage(text, read, () => "||") };
    default:
      return { ok: false, error: `/${name} n'envoie pas de message.` };
  }
}

export function clipChars(text: string, max: number): string {
  const characters = [...text];
  return characters.length <= max ? text : characters.slice(0, max).join("");
}

export function plainText(text: string): string {
  return text.replace(/[*`|_~]/g, "").replace(/\s+/g, " ").trim();
}

export function parseDuration(raw: string): number | null {
  const compact = raw.trim().toLowerCase();
  if (compact === "") {
    return null;
  }
  let total = 0;
  let consumed = 0;
  for (;;) {
    while (compact[consumed] === " ") {
      consumed += 1;
    }
    if (consumed >= compact.length) {
      break;
    }
    DURATION_PART.lastIndex = consumed;
    const part = DURATION_PART.exec(compact);
    if (part === null) {
      return null;
    }
    total += Number(part[1]) * UNIT_SECS[part[2]];
    consumed = DURATION_PART.lastIndex;
  }
  return total > 0 ? total : null;
}

export function parseClockDuration(raw: string): number | null {
  const text = raw.trim().toLowerCase();
  if (/^\d{1,4}$/.test(text)) {
    return Number(text) * 60;
  }
  const clock = /^(\d{1,2}):(\d{2})(?::(\d{2}))?$/.exec(text);
  if (clock !== null) {
    const [, first, second, third] = clock;
    return third === undefined ? Number(first) * 60 + Number(second) : Number(first) * 3_600 + Number(second) * 60 + Number(third);
  }
  const hours = /^(\d{1,2})h(\d{1,2})$/.exec(text);
  if (hours !== null) {
    return Number(hours[1]) * 3_600 + Number(hours[2]) * 60;
  }
  return parseDuration(text);
}

function durationAt(words: readonly string[], index: number): { secs: number; used: number } | null {
  const first = words[index] ?? "";
  const second = words[index + 1] ?? "";
  if (/^\d{1,6}$/.test(first) && second !== "") {
    const joined = parseDuration(`${first} ${second}`.toLowerCase());
    if (joined !== null) {
      return { secs: joined, used: 2 };
    }
  }
  if (/\d/.test(first) && /[a-z:]/i.test(first)) {
    const single = parseClockDuration(first);
    if (single !== null) {
      return { secs: single, used: 1 };
    }
  }
  return null;
}

export function parseStatus(args: string): { ok: true; status: StatusArgs } | { ok: false; error: string } {
  const text = args.trim().replace(/\s+/g, " ");
  const lowered = text.toLowerCase();
  if (text === "") {
    return { ok: true, status: { kind: "show" } };
  }
  if (CLEAR_WORDS.includes(lowered)) {
    return { ok: true, status: { kind: "clear" } };
  }
  const presence = PRESENCE_WORDS.find(([word]) => word === lowered);
  if (presence !== undefined) {
    return { ok: true, status: { kind: "presence", status: presence[1], label: presence[2] } };
  }
  const words = text.split(" ");
  let durationSecs: number | null = null;
  let kept = words;
  const pair = words.length > 2 ? durationAt(words, words.length - 2) : null;
  const single = durationAt(words, words.length - 1);
  const found = pair !== null && pair.used === 2 ? pair : single;
  if (found !== null && words.length > found.used) {
    durationSecs = found.secs;
    const cut = words.length - found.used;
    const before = (words[cut - 1] ?? "").toLowerCase();
    kept = words.slice(0, before === "pendant" || before === "pour" ? cut - 1 : cut);
  }
  const custom = kept.join(" ");
  if (custom === "") {
    return { ok: false, error: "Indiquez le texte du statut avant sa durée : /status En réunion 1h." };
  }
  if ([...custom].length > STATUS_MAX_CHARS) {
    return { ok: false, error: `Un statut tient en ${STATUS_MAX_CHARS} caractères au plus.` };
  }
  if (durationSecs !== null && (durationSecs < STATUS_MIN_SECS || durationSecs > STATUS_MAX_SECS)) {
    return { ok: false, error: "Un statut temporaire dure de 1 minute à 7 jours." };
  }
  return { ok: true, status: { kind: "custom", text: custom, durationSecs } };
}

export function parseNote(args: string): { ok: true; text: string } | { ok: false; error: string } {
  const text = args.trim();
  if (text === "") {
    return { ok: false, error: "Indiquez le texte de la note : /note acheter du pain." };
  }
  if ([...text].length > NOTE_MAX_CHARS) {
    return { ok: false, error: `Une note tient en ${NOTE_MAX_CHARS} caractères au plus.` };
  }
  return { ok: true, text };
}

export function noteContent(text: string, channelId: string | null): string {
  return channelId === null ? text : `${text}\n-# Noté depuis <#${channelId}>`;
}

export function parsePassword(args: string): { ok: true; length: number; symbols: boolean } | { ok: false; error: string } {
  const words = args.trim().toLowerCase().split(/\s+/).filter((word) => word !== "");
  let length = PASSWORD_DEFAULT;
  let symbols = true;
  for (const word of words) {
    if (/^\d{1,3}$/.test(word)) {
      length = Number(word);
    } else if (word === "simple" || word === "sans-symboles" || word === "alnum") {
      symbols = false;
    } else {
      return { ok: false, error: `Usage : /password [longueur de ${PASSWORD_MIN} à ${PASSWORD_MAX}] [simple].` };
    }
  }
  if (length < PASSWORD_MIN || length > PASSWORD_MAX) {
    return { ok: false, error: `Un mot de passe fait de ${PASSWORD_MIN} à ${PASSWORD_MAX} caractères.` };
  }
  return { ok: true, length, symbols };
}

export function randomIndex(length: number, random: () => number): number {
  return Math.min(length - 1, Math.max(0, Math.floor(random() * length)));
}

function shuffled<T>(list: readonly T[], random: () => number): T[] {
  const copy = [...list];
  for (let index = copy.length - 1; index > 0; index -= 1) {
    const other = randomIndex(index + 1, random);
    [copy[index], copy[other]] = [copy[other], copy[index]];
  }
  return copy;
}

export function makePassword(length: number, symbols: boolean, random: () => number): string {
  const groups = symbols ? [PASSWORD_LETTERS, PASSWORD_DIGITS, PASSWORD_SYMBOLS] : [PASSWORD_LETTERS, PASSWORD_DIGITS];
  const alphabet = groups.join("");
  const characters = groups.map((group) => group[randomIndex(group.length, random)]);
  while (characters.length < length) {
    characters.push(alphabet[randomIndex(alphabet.length, random)]);
  }
  return shuffled(characters, random).join("");
}

export function durationLabel(totalSecs: number): string {
  const secs = Math.max(0, Math.round(totalSecs));
  const days = Math.floor(secs / 86_400);
  const hours = Math.floor((secs % 86_400) / 3_600);
  const minutes = Math.floor((secs % 3_600) / 60);
  const seconds = secs % 60;
  if (days > 0) {
    return hours > 0 ? `${days} j ${hours} h` : `${days} j`;
  }
  if (hours > 0) {
    return minutes > 0 ? `${hours} h ${minutes} min` : `${hours} h`;
  }
  if (minutes > 0) {
    return seconds > 0 ? `${minutes} min ${seconds} s` : `${minutes} min`;
  }
  return `${seconds} s`;
}

export function latencyLabel(ms: number | null): string {
  return ms === null || !Number.isFinite(ms) ? "indisponible" : `${Math.max(0, Math.round(ms))} ms`;
}

function maskIpv6(found: string): string {
  const colons = found.split(":").length - 1;
  return found.includes("::") || colons >= 4 ? "[IP masquée]" : found;
}

export function anonymizeReport(text: string): string {
  return text
    .replace(/\b(cookie|set-cookie)\s*[:=][^\n]*/gi, "$1: [cookies masqués]")
    .replace(/\b(bearer|bot|token|authorization)(\s*[:=]?\s+|\s*[:=]\s*)[^\s,;]+/gi, "$1$2[jeton masqué]")
    .replace(/\beyJ[A-Za-z0-9_-]{4,}\.[A-Za-z0-9_-]{4,}\.[A-Za-z0-9_-]{4,}/g, "[jeton masqué]")
    .replace(/[A-Z0-9._%+-]+@[A-Z0-9-]+(?:\.[A-Z0-9-]+)*\.[A-Z]{2,}/gi, "[email masqué]")
    .replace(/\b(https?|wss?):\/\/[^\s/]+/gi, "$1://[hôte masqué]")
    .replace(/\b([A-Za-z_][A-Za-z0-9_-]{1,40})=([^;\s&]{6,})/g, "$1=[masqué]")
    .replace(/\b[A-Za-z0-9+/_-]{24,}={0,2}/g, "[jeton masqué]")
    .replace(/\b(?:\d{1,3}\.){3}\d{1,3}\b/g, "[IP masquée]")
    .replace(/(?:[0-9a-f]{1,4}:){1,7}:?(?:[0-9a-f]{1,4})?|::(?:[0-9a-f]{1,4})?/gi, maskIpv6)
    .replace(/\b\d{15,20}\b/g, "[id masqué]");
}

export function diagnosticsFields(input: DiagnosticsInput): InfoField[] {
  return [
    { label: "Client rcord", value: input.clientVersion },
    {
      label: "Serveur",
      value: input.serverVersion === null ? "injoignable" : `${input.serverVersion}${input.serverUptimeSecs === null ? "" : `, en ligne depuis ${durationLabel(input.serverUptimeSecs)}`}`,
    },
    { label: "Environnement", value: input.desktop ? `Application de bureau ${input.system ?? "Windows (WebView2)"}` : "Navigateur" },
    { label: "Navigateur", value: input.userAgent.slice(0, 160) },
    { label: "Connexion", value: `${input.online ? "réseau disponible" : "réseau coupé"}, ${GATEWAY_STATES[input.gatewayStatus] ?? "temps réel dans un état inconnu"}` },
    { label: "Latence de l'API", value: latencyLabel(input.restMs) },
    { label: "Latence du gateway", value: latencyLabel(input.gatewayMs) },
    { label: "Latence de la voix", value: input.voiceTransport === null ? "pas d'appel en cours" : latencyLabel(input.voiceMs) },
    {
      label: "Transport vocal",
      value: input.voiceTransport === null ? "aucun appel en cours" : `${input.voiceTransport}${input.voiceMode === null ? "" : ` (${input.voiceMode})`}`,
    },
    { label: "Micro", value: input.microphone },
    { label: "Sortie audio", value: input.speakers },
    { label: "Politique de sécurité (CSP)", value: input.csp },
    { label: "Langue et écran", value: `${input.language}, ${input.screen}` },
  ];
}

export function diagnosticsReport(input: DiagnosticsInput): string {
  const lines = diagnosticsFields({ ...input, userAgent: input.userAgent }).map((field) => `${field.label} : ${field.value}`);
  return anonymizeReport(["Rapport de diagnostic rcord", ...lines].join("\n"));
}

export function purgeLegacyStorage(storage: Pick<Storage, "length" | "key" | "removeItem">): number {
  const doomed: string[] = [];
  for (let index = 0; index < storage.length; index += 1) {
    const key = storage.key(index);
    if (key !== null && key.startsWith("rcord.echo")) {
      doomed.push(key);
    }
  }
  for (const key of doomed) {
    storage.removeItem(key);
  }
  return doomed.length;
}
