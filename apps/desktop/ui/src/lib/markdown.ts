export type InlineNode =
  | { kind: "text"; text: string }
  | { kind: "bold" | "italic" | "underline" | "strike"; children: InlineNode[] }
  | { kind: "spoiler"; id: number; children: InlineNode[] }
  | { kind: "code"; text: string }
  | { kind: "link"; url: string; text: string }
  | { kind: "mention"; name: string; self: boolean };

export type BlockNode =
  | { kind: "paragraph"; children: InlineNode[] }
  | { kind: "quote"; children: InlineNode[] }
  | { kind: "codeblock"; language: string | null; text: string };

export type LinkPreview = {
  url: string;
  host: string;
  path: string;
  image: boolean;
};

export type ParsedMessage = {
  blocks: BlockNode[];
  links: LinkPreview[];
  mentionsSelf: boolean;
  spoilers: number;
};

export type MarkdownContext = {
  mentionable: ReadonlySet<string>;
  self: string | null;
};

type ParseState = {
  context: MarkdownContext;
  links: LinkPreview[];
  mentionsSelf: boolean;
  spoilers: number;
};

type WrapKind = "bold" | "italic" | "underline" | "strike" | "spoiler";

type Delimiter = { mark: string; kind: WrapKind };

type Match = { node: InlineNode; end: number };

const DELIMITERS: readonly Delimiter[] = [
  { mark: "**", kind: "bold" },
  { mark: "__", kind: "underline" },
  { mark: "~~", kind: "strike" },
  { mark: "||", kind: "spoiler" },
  { mark: "*", kind: "italic" },
  { mark: "_", kind: "italic" },
];

const ESCAPABLE = "\\*_~|`>@";
const FENCE = /```(?:([A-Za-z0-9_+#.-]{1,24})\n)?([\s\S]*?)```/g;
const URL_PATTERN = /https?:\/\/[^\s<>"'`|]+/y;
const MENTION_PATTERN = /@([\p{L}\p{N}_.-]{2,32})/uy;
const WORD_CHARACTER = /[\p{L}\p{N}_]/u;
const IMAGE_EXTENSION = /\.(png|jpe?g|gif|webp|avif)$/i;
const TRAILING_PUNCTUATION = /[.,;:!?'")\]]+$/;
const MAX_DEPTH = 6;
const MAX_PREVIEWS = 4;

export function safeHttpUrl(raw: string | null | undefined): string | null {
  if (typeof raw !== "string" || raw.trim() === "") {
    return null;
  }
  try {
    const url = new URL(raw.trim());
    return url.protocol === "http:" || url.protocol === "https:" ? url.href : null;
  } catch {
    return null;
  }
}

function isWordCharacter(character: string | undefined): boolean {
  return character !== undefined && WORD_CHARACTER.test(character);
}

function trimUrl(candidate: string): string {
  const trailing = TRAILING_PUNCTUATION.exec(candidate);
  if (trailing === null) {
    return candidate;
  }
  let url = candidate.slice(0, trailing.index);
  let unbalanced = url.split("(").length - url.split(")").length;
  for (const character of trailing[0]) {
    if (character !== ")" || unbalanced <= 0) {
      break;
    }
    url += character;
    unbalanced -= 1;
  }
  return url;
}

function registerLink(state: ParseState, href: string): void {
  if (state.links.length >= MAX_PREVIEWS || state.links.some((link) => link.url === href)) {
    return;
  }
  const parsed = new URL(href);
  const path = `${parsed.pathname}${parsed.search}`;
  state.links.push({
    url: href,
    host: parsed.host,
    path: path === "/" ? "" : path,
    image: IMAGE_EXTENSION.test(parsed.pathname),
  });
}

function matchLink(source: string, index: number, state: ParseState): Match | null {
  if (isWordCharacter(source[index - 1])) {
    return null;
  }
  URL_PATTERN.lastIndex = index;
  const found = URL_PATTERN.exec(source);
  if (found === null) {
    return null;
  }
  const text = trimUrl(found[0]);
  const href = safeHttpUrl(text);
  if (href === null) {
    return null;
  }
  registerLink(state, href);
  return { node: { kind: "link", url: href, text }, end: index + text.length };
}

function matchMention(source: string, index: number, state: ParseState): Match | null {
  if (isWordCharacter(source[index - 1])) {
    return null;
  }
  MENTION_PATTERN.lastIndex = index;
  const found = MENTION_PATTERN.exec(source);
  if (found === null) {
    return null;
  }
  let name = found[1];
  while (name.length >= 2 && !state.context.mentionable.has(name.toLowerCase())) {
    const last = name[name.length - 1];
    if (last !== "." && last !== "-") {
      return null;
    }
    name = name.slice(0, -1);
  }
  const key = name.toLowerCase();
  if (!state.context.mentionable.has(key)) {
    return null;
  }
  const self = state.context.self !== null && key === state.context.self;
  state.mentionsSelf = state.mentionsSelf || self;
  return { node: { kind: "mention", name, self }, end: index + 1 + name.length };
}

function validSpan(source: string, start: number, close: number, delimiter: Delimiter): boolean {
  const inner = source.slice(start, close);
  if (inner === "") {
    return false;
  }
  if (delimiter.kind !== "italic") {
    return inner.trim() !== "";
  }
  if (/^\s|\s$/.test(inner)) {
    return false;
  }
  if (delimiter.mark === "_") {
    const before = source[start - 2];
    const after = source[close + 1];
    return !isWordCharacter(before) && !isWordCharacter(after);
  }
  return true;
}

function matchDelimiter(
  source: string,
  index: number,
  state: ParseState,
  depth: number,
): Match | null {
  for (const delimiter of DELIMITERS) {
    if (!source.startsWith(delimiter.mark, index)) {
      continue;
    }
    const start = index + delimiter.mark.length;
    const close = source.indexOf(delimiter.mark, start);
    if (close === -1 || !validSpan(source, start, close, delimiter)) {
      continue;
    }
    const children = parseInline(source.slice(start, close), state, depth + 1);
    const end = close + delimiter.mark.length;
    if (delimiter.kind === "spoiler") {
      state.spoilers += 1;
      return { node: { kind: "spoiler", id: state.spoilers, children }, end };
    }
    return { node: { kind: delimiter.kind, children }, end };
  }
  return null;
}

function matchCode(source: string, index: number): Match | null {
  const close = source.indexOf("`", index + 1);
  if (close <= index + 1) {
    return null;
  }
  return { node: { kind: "code", text: source.slice(index + 1, close) }, end: close + 1 };
}

function matchAt(source: string, index: number, state: ParseState, depth: number): Match | null {
  const character = source[index];
  if (character === "`") {
    return matchCode(source, index);
  }
  if (character === "h") {
    return matchLink(source, index, state);
  }
  if (character === "@") {
    return matchMention(source, index, state);
  }
  if (depth < MAX_DEPTH && "*_~|".includes(character)) {
    return matchDelimiter(source, index, state, depth);
  }
  return null;
}

function parseInline(source: string, state: ParseState, depth: number): InlineNode[] {
  const nodes: InlineNode[] = [];
  let buffer = "";
  let index = 0;
  while (index < source.length) {
    const character = source[index];
    const next = source[index + 1];
    if (character === "\\" && next !== undefined && ESCAPABLE.includes(next)) {
      buffer += next;
      index += 2;
      continue;
    }
    const matched = matchAt(source, index, state, depth);
    if (matched === null) {
      buffer += character;
      index += 1;
      continue;
    }
    if (buffer !== "") {
      nodes.push({ kind: "text", text: buffer });
      buffer = "";
    }
    nodes.push(matched.node);
    index = matched.end;
  }
  if (buffer !== "") {
    nodes.push({ kind: "text", text: buffer });
  }
  return nodes;
}

function quotedLine(line: string): string | null {
  if (line === ">") {
    return "";
  }
  return line.startsWith("> ") ? line.slice(2) : null;
}

function pushTextBlocks(text: string, state: ParseState, blocks: BlockNode[]): void {
  const lines = text.replace(/^\n+|\n+$/g, "").split("\n");
  let quote = false;
  let pending: string[] = [];
  const flush = (): void => {
    const joined = pending.join("\n");
    pending = [];
    if (joined.trim() === "") {
      return;
    }
    const children = parseInline(joined, state, 0);
    blocks.push(quote ? { kind: "quote", children } : { kind: "paragraph", children });
  };
  for (const line of lines) {
    const quoted = quotedLine(line);
    const isQuote = quoted !== null;
    if (isQuote !== quote) {
      flush();
      quote = isQuote;
    }
    pending.push(quoted ?? line);
  }
  flush();
}

export function parseMessage(content: string, context: MarkdownContext): ParsedMessage {
  const state: ParseState = { context, links: [], mentionsSelf: false, spoilers: 0 };
  const blocks: BlockNode[] = [];
  const normalized = content.replace(/\r\n?/g, "\n");
  let cursor = 0;
  for (const fence of normalized.matchAll(FENCE)) {
    const start = fence.index ?? 0;
    if (start > cursor) {
      pushTextBlocks(normalized.slice(cursor, start), state, blocks);
    }
    const text = fence[2].replace(/^\n/, "").replace(/\n$/, "");
    blocks.push({ kind: "codeblock", language: fence[1] ?? null, text });
    cursor = start + fence[0].length;
  }
  if (cursor < normalized.length) {
    pushTextBlocks(normalized.slice(cursor), state, blocks);
  }
  return {
    blocks,
    links: state.links,
    mentionsSelf: state.mentionsSelf,
    spoilers: state.spoilers,
  };
}

export function plainExcerpt(content: string, limit = 120): string {
  const flattened = content
    .replace(/```[\s\S]*?```/g, " [code] ")
    .replace(/\|\|[\s\S]*?\|\|/g, " [spoiler] ")
    .replace(/\s+/g, " ")
    .trim();
  const characters = Array.from(flattened);
  return characters.length > limit ? `${characters.slice(0, limit).join("")}…` : flattened;
}
