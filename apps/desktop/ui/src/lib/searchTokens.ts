export type TokenKind = "de" | "dans" | "contient" | "avant" | "après";

export type SearchToken = { kind: TokenKind; value: string; label: string };

export type Suggestion = { kind: TokenKind | null; value: string; label: string; hint: string };

export type TokenContext = {
  members: { id: string; username: string; name: string }[];
  channels: { id: string; name: string }[];
  now: number;
};

export type Draft = { kind: TokenKind | null; partial: string; start: number };

export type TokenFilters = Partial<
  Record<"author_id" | "channel_id" | "before" | "after" | "has", string>
>;

export const TOKEN_HINTS: Readonly<Record<TokenKind, string>> = {
  de: "utilisateur",
  dans: "salon",
  contient: "lien, fichier, image ou intégration",
  avant: "date",
  après: "date",
};

export const TOKEN_ORDER: readonly TokenKind[] = ["de", "dans", "contient", "avant", "après"];

export function distinctHint(label: string, hint: string): boolean {
  const shown = hint.trim();
  return shown !== "" && shown.toLocaleLowerCase("fr") !== label.trim().toLocaleLowerCase("fr");
}

export const HAS_CHOICES: readonly { value: string; label: string }[] = [
  { value: "link", label: "lien" },
  { value: "file", label: "fichier" },
  { value: "image", label: "image" },
  { value: "embed", label: "intégration" },
];

export const SUGGESTION_LIMIT = 8;

const DAY_MS = 86_400_000;

const ALIASES: Readonly<Record<string, TokenKind>> = {
  de: "de",
  from: "de",
  dans: "dans",
  in: "dans",
  contient: "contient",
  has: "contient",
  avant: "avant",
  before: "avant",
  apres: "après",
  after: "après",
};

const HAS_ALIASES: Readonly<Record<string, string>> = {
  lien: "link",
  link: "link",
  fichier: "file",
  file: "file",
  image: "image",
  integration: "embed",
  embed: "embed",
};

const RELATIVE_DAYS: readonly { label: string; days: number }[] = [
  { label: "aujourd'hui", days: 0 },
  { label: "hier", days: 1 },
  { label: "il y a 7 jours", days: 7 },
  { label: "il y a 30 jours", days: 30 },
];

export function fold(text: string): string {
  return text
    .normalize("NFD")
    .replace(/[̀-ͯ]/g, "")
    .toLowerCase();
}

export function tokenKind(raw: string): TokenKind | null {
  return ALIASES[fold(raw)] ?? null;
}

function pad(value: number): string {
  return String(value).padStart(2, "0");
}

function isoOf(date: Date): string {
  return `${date.getFullYear()}-${pad(date.getMonth() + 1)}-${pad(date.getDate())}`;
}

function dayStart(iso: string): number | null {
  const match = /^(\d{4})-(\d{2})-(\d{2})$/.exec(iso);
  if (match === null) {
    return null;
  }
  const [year, month, day] = [Number(match[1]), Number(match[2]), Number(match[3])];
  const date = new Date(year, month - 1, day);
  const valid =
    date.getFullYear() === year && date.getMonth() === month - 1 && date.getDate() === day;
  return valid ? date.getTime() : null;
}

export function parseDate(raw: string, now: number): string | null {
  const text = fold(raw.trim());
  const relative = RELATIVE_DAYS.find((entry) => fold(entry.label) === text);
  if (relative !== undefined) {
    return isoOf(new Date(now - relative.days * DAY_MS));
  }
  const french = /^(\d{1,2})\/(\d{1,2})\/(\d{4})$/.exec(text);
  const iso =
    french === null ? text : `${french[3]}-${pad(Number(french[2]))}-${pad(Number(french[1]))}`;
  return dayStart(iso) === null ? null : iso;
}

export function formatDate(iso: string): string {
  const match = /^(\d{4})-(\d{2})-(\d{2})$/.exec(iso);
  return match === null ? iso : `${match[3]}/${match[2]}/${match[1]}`;
}

export function dateBound(kind: "avant" | "après", iso: string): string | null {
  const start = dayStart(iso);
  if (start === null) {
    return null;
  }
  if (kind === "avant") {
    return String(start);
  }
  const next = new Date(start);
  next.setDate(next.getDate() + 1);
  return String(next.getTime());
}

export function draftAt(text: string): Draft | null {
  const start = text.search(/\S+$/);
  if (start < 0) {
    return null;
  }
  const word = text.slice(start);
  const colon = word.indexOf(":");
  if (colon > 0) {
    const kind = tokenKind(word.slice(0, colon));
    return kind === null ? null : { kind, partial: word.slice(colon + 1), start };
  }
  const prefix = fold(word);
  const known = TOKEN_ORDER.some((kind) => fold(kind).startsWith(prefix));
  return known ? { kind: null, partial: word, start } : null;
}

function dateSuggestions(kind: TokenKind, partial: string, now: number): Suggestion[] {
  const typed = parseDate(partial, now);
  const relative = RELATIVE_DAYS.filter((entry) => fold(entry.label).startsWith(fold(partial))).map(
    (entry): Suggestion => {
      const iso = isoOf(new Date(now - entry.days * DAY_MS));
      return { kind, value: iso, label: entry.label, hint: formatDate(iso) };
    },
  );
  if (typed === null || relative.some((entry) => entry.value === typed)) {
    return relative;
  }
  return [{ kind, value: typed, label: formatDate(typed), hint: "date" }, ...relative];
}

export function suggest(draft: Draft, context: TokenContext): Suggestion[] {
  const wanted = fold(draft.partial);
  if (draft.kind === null) {
    return TOKEN_ORDER.filter((kind) => fold(kind).startsWith(wanted)).map((kind) => ({
      kind: null,
      value: kind,
      label: `${kind}:`,
      hint: TOKEN_HINTS[kind],
    }));
  }
  const kind = draft.kind;
  if (kind === "de") {
    return context.members
      .filter(
        (member) => fold(member.name).includes(wanted) || fold(member.username).includes(wanted),
      )
      .slice(0, SUGGESTION_LIMIT)
      .map((member) => ({ kind, value: member.id, label: member.name, hint: member.username }));
  }
  if (kind === "dans") {
    return context.channels
      .filter((channel) => fold(channel.name).includes(wanted))
      .slice(0, SUGGESTION_LIMIT)
      .map((channel) => ({ kind, value: channel.id, label: channel.name, hint: "salon" }));
  }
  if (kind === "contient") {
    return HAS_CHOICES.filter((choice) => fold(choice.label).startsWith(wanted)).map((choice) => ({
      kind,
      value: choice.value,
      label: choice.label,
      hint: "contenu",
    }));
  }
  return dateSuggestions(kind, draft.partial, context.now);
}

export function resolveToken(
  kind: TokenKind,
  raw: string,
  context: TokenContext,
): SearchToken | null {
  const wanted = fold(raw.trim());
  if (wanted === "") {
    return null;
  }
  if (kind === "de") {
    const member = context.members.find(
      (entry) => fold(entry.username) === wanted || fold(entry.name) === wanted,
    );
    return member === undefined ? null : { kind, value: member.id, label: member.name };
  }
  if (kind === "dans") {
    const name = wanted.replace(/^#/, "");
    const channel = context.channels.find((entry) => fold(entry.name) === name);
    return channel === undefined ? null : { kind, value: channel.id, label: channel.name };
  }
  if (kind === "contient") {
    const value = HAS_ALIASES[wanted];
    const choice = HAS_CHOICES.find((entry) => entry.value === value);
    return choice === undefined ? null : { kind, value: choice.value, label: choice.label };
  }
  const iso = parseDate(raw, context.now);
  return iso === null ? null : { kind, value: iso, label: formatDate(iso) };
}

export function tokenOf(suggestion: Suggestion): SearchToken | null {
  return suggestion.kind === null
    ? null
    : { kind: suggestion.kind, value: suggestion.value, label: suggestion.label };
}

export function addToken(tokens: readonly SearchToken[], token: SearchToken): SearchToken[] {
  const kept = tokens.filter((entry) => entry.kind !== token.kind);
  return [...kept, token].sort(
    (left, right) => TOKEN_ORDER.indexOf(left.kind) - TOKEN_ORDER.indexOf(right.kind),
  );
}

export function parseTyped(
  text: string,
  context: TokenContext,
): { tokens: SearchToken[]; text: string } {
  let tokens: SearchToken[] = [];
  const words: string[] = [];
  for (const word of text.split(/\s+/).filter((entry) => entry !== "")) {
    const colon = word.indexOf(":");
    const kind = colon > 0 ? tokenKind(word.slice(0, colon)) : null;
    const token = kind === null ? null : resolveToken(kind, word.slice(colon + 1), context);
    if (token === null) {
      words.push(word);
    } else {
      tokens = addToken(tokens, token);
    }
  }
  return { tokens, text: words.join(" ") };
}

export function filtersOf(tokens: readonly SearchToken[]): TokenFilters {
  const filters: TokenFilters = {};
  for (const token of tokens) {
    if (token.kind === "de") {
      filters.author_id = token.value;
    } else if (token.kind === "dans") {
      filters.channel_id = token.value;
    } else if (token.kind === "contient") {
      filters.has = token.value;
    } else {
      const bound = dateBound(token.kind, token.value);
      if (bound !== null) {
        filters[token.kind === "avant" ? "before" : "after"] = bound;
      }
    }
  }
  return filters;
}

export function describe(tokens: readonly SearchToken[], text: string): string {
  const parts = tokens.map((token) => `${token.kind}: ${token.label}`);
  const trimmed = text.trim();
  if (trimmed !== "") {
    parts.push(`« ${trimmed} »`);
  }
  return parts.join(" · ");
}
