import type { ForwardedMessage, Id } from "./api";

export type MentionTarget = "user" | "role" | "everyone";

export type InlineNode =
  | { kind: "text"; text: string }
  | { kind: "bold" | "italic" | "underline" | "strike"; children: InlineNode[] }
  | { kind: "spoiler"; id: number; children: InlineNode[] }
  | { kind: "code"; text: string }
  | { kind: "link"; url: string; text: string; masked?: boolean }
  | {
      kind: "mention";
      target: MentionTarget;
      id: Id | null;
      label: string;
      color: string | null;
      self: boolean;
    }
  | { kind: "channel"; id: Id; name: string; hidden?: boolean }
  | { kind: "emoji"; id: Id; name: string; animated: boolean }
  | { kind: "timestamp"; seconds: number; style: StampStyle };

export type StampStyle = "t" | "T" | "d" | "D" | "f" | "F" | "R";

export type BlockNode =
  | { kind: "paragraph"; children: InlineNode[] }
  | { kind: "quote"; children: InlineNode[] }
  | { kind: "heading"; level: 1 | 2 | 3; children: InlineNode[] }
  | { kind: "subtext"; children: InlineNode[] }
  | { kind: "codeblock"; language: string | null; text: string };

export type LinkPreview = {
  url: string;
  host: string;
  path: string;
};

export type ParsedMessage = {
  blocks: BlockNode[];
  links: LinkPreview[];
  mentionsSelf: boolean;
  spoilers: number;
  emojiOnly: boolean;
};

export type MentionLabel = { label: string; color: string | null };

export type MarkdownContext = {
  users: ReadonlyMap<Id, MentionLabel>;
  roles: ReadonlyMap<Id, MentionLabel>;
  channels: ReadonlyMap<Id, string>;
  everyone: boolean;
  selfId: Id | null;
  selfRoleIds: ReadonlySet<Id>;
};

export type TokenLabels = {
  user: (id: Id) => string | null;
  role: (id: Id) => string | null;
  channel: (id: Id) => string | null;
};

export type DirectoryUser = { id: Id; username: string; label: string };

export type DirectoryRole = { id: Id; name: string; color: string | null };

export type DirectoryChannel = { id: Id; name: string };

export type MentionDirectory = {
  users: DirectoryUser[];
  roles: DirectoryRole[];
  channels: DirectoryChannel[];
  everyone: boolean;
};

export type MentionQuery = { trigger: "@" | "#"; start: number; query: string };

type ParseState = {
  context: MarkdownContext;
  links: LinkPreview[];
  mentionsSelf: boolean;
  spoilers: number;
};

type WrapKind = "bold" | "italic" | "underline" | "strike" | "spoiler";

type Delimiter = { mark: string; kind: WrapKind };

type Match = { node: InlineNode; end: number };

type Replacement = { token: string; end: number };

const STAR_ITALIC: Delimiter = { mark: "*", kind: "italic" };

const DELIMITERS: readonly Delimiter[] = [
  { mark: "**", kind: "bold" },
  { mark: "__", kind: "underline" },
  { mark: "~~", kind: "strike" },
  { mark: "||", kind: "spoiler" },
  STAR_ITALIC,
  { mark: "_", kind: "italic" },
];

const ESCAPABLE = "\\*_~|`>@<#[]-";
const MASKED_LINK = /\[([^[\]\n]{1,256})\]\((https:\/\/[^\s()<>]{1,2048})\)/y;
const BRACKETED_URL = /<(https?:\/\/[^\s<>]{1,2048})>/y;
const HEADING_LINE = /^(#{1,3}) (.*\S.*)$/;
const SUBTEXT_LINE = /^-# (.*\S.*)$/;
const FENCE = /```(?:([A-Za-z0-9_+#.-]{1,24})\n)?([\s\S]*?)```/g;
const CODE_SPAN = /```[\s\S]*?```|`[^`\n]+`/g;
const URL_HEAD = /https?:\/\/[^\s<>"'`|]/y;
const URL_RUN = /[^\s<>"'`|]*/y;
const CONTROL_TAIL = /[\u0000-\u001f]$/;
const USER_TOKEN = /<@(\d{1,20})>/y;
const ROLE_TOKEN = /<@&(\d{1,20})>/y;
const CHANNEL_TOKEN = /<#(\d{1,20})>/y;
const ANY_TOKEN = /<(@&|@|#)(\d{1,20})>/g;
const EMOJI_TOKEN = /<(a?):([A-Za-z0-9_]{2,32}):(\d{1,20})>/y;
const STAMP_TOKEN = /<t:(-?\d{1,13})(?::([tTdDfFR]))?>/y;
const ANY_STAMP = /<t:(-?\d{1,13})(?::([tTdDfFR]))?>/g;
const STAMP_LIMIT = 8_640_000_000_000;
const ANY_EMOJI = /<a?:([A-Za-z0-9_]{2,32}):\d{1,20}>/g;
const SHORTCODE = /<a?:[A-Za-z0-9_]{2,32}:\d{1,20}>|:([A-Za-z0-9_+-]{2,32}):/g;
const PICTOGRAPHS = /^[\s\p{Extended_Pictographic}\u200d\ufe0f\u20e3\u{1F3FB}-\u{1F3FF}\u{1F1E6}-\u{1F1FF}]+$/u;
const PICTOGRAPH = /\p{Extended_Pictographic}|[\u{1F1E6}-\u{1F1FF}]{2}/gu;
const JUMBO_LIMIT = 27;
const BROADCAST = /@(everyone|here)(?![\p{L}\p{N}_])/uy;
const USERNAME_RUN = /[\p{L}\p{N}_.~-]{2,32}/uy;
const QUERY_PATTERN = /^[\p{L}\p{N}_.~-]{0,32}$/u;
const WORD_CHARACTER = /[\p{L}\p{N}_]/u;
const SPACE = /\s/;
const MENTION_SHIELD = /[`\\<[]|https?:\/\//;
const TRAILING = ".,;:!?'\")]";
const BROADCAST_NAMES: readonly string[] = ["everyone", "here"];
const MAX_DEPTH = 6;
const MAX_PREVIEWS = 4;
const QUERY_LOOKBEHIND = 33;

export const PLAIN_CONTEXT: MarkdownContext = {
  users: new Map(),
  roles: new Map(),
  channels: new Map(),
  everyone: false,
  selfId: null,
  selfRoleIds: new Set(),
};

export const NO_LABELS: TokenLabels = {
  user: () => null,
  role: () => null,
  channel: () => null,
};

export const EMPTY_DIRECTORY: MentionDirectory = {
  users: [],
  roles: [],
  channels: [],
  everyone: false,
};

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
  });
}

function urlRun(source: string, index: number, memo: Memo): UrlRun {
  const known = memo.run;
  if (known !== null && index > known.start && index < known.tail) {
    return known;
  }
  URL_RUN.lastIndex = index;
  URL_RUN.test(source);
  const end = URL_RUN.lastIndex;
  let tail = end;
  while (tail > index && TRAILING.includes(source[tail - 1])) {
    tail -= 1;
  }
  let closers = 0;
  while (tail + closers < end && source[tail + closers] === ")") {
    closers += 1;
  }
  const balance = [0];
  for (let at = index; closers > 0 && at < tail; at += 1) {
    balance.push(balance[balance.length - 1] + (source[at] === "(" ? 1 : source[at] === ")" ? -1 : 0));
  }
  const run = { start: index, tail, closers, balance };
  memo.run = run;
  return run;
}

function linkHref(text: string): string | null {
  let start = text.indexOf("//") + 2;
  while (start < text.length && "/\\".includes(text[start])) {
    start += 1;
  }
  let end = start;
  while (end < text.length && !"/\\?#".includes(text[end])) {
    end += 1;
  }
  const authority = text.slice(0, end);
  if (end < text.length && !CONTROL_TAIL.test(authority) && safeHttpUrl(authority) === null) {
    return null;
  }
  return safeHttpUrl(text);
}

function matchLink(source: string, index: number, state: ParseState, memo: Memo): Match | null {
  if (isWordCharacter(source[index - 1])) {
    return null;
  }
  URL_HEAD.lastIndex = index;
  if (!URL_HEAD.test(source)) {
    return null;
  }
  const run = urlRun(source, index, memo);
  const unbalanced = run.closers && run.balance[run.tail - run.start] - run.balance[index - run.start];
  const text = source.slice(index, run.tail + Math.min(run.closers, Math.max(unbalanced, 0)));
  const href = linkHref(text);
  if (href === null) {
    return null;
  }
  registerLink(state, href);
  return { node: { kind: "link", url: href, text }, end: index + text.length };
}

function matchMasked(source: string, index: number, state: ParseState): Match | null {
  MASKED_LINK.lastIndex = index;
  const found = MASKED_LINK.exec(source);
  const href = found === null ? null : safeHttpUrl(found[2]);
  if (found === null || href === null || found[1].trim() === "") {
    return null;
  }
  registerLink(state, href);
  return { node: { kind: "link", url: href, text: found[1].trim(), masked: true }, end: index + found[0].length };
}

function matchBracketed(source: string, index: number): Match | null {
  BRACKETED_URL.lastIndex = index;
  const found = BRACKETED_URL.exec(source);
  const href = found === null ? null : safeHttpUrl(found[1]);
  if (found === null || href === null) {
    return null;
  }
  return { node: { kind: "link", url: href, text: found[1] }, end: index + found[0].length };
}

function matchStamp(source: string, index: number): Match | null {
  STAMP_TOKEN.lastIndex = index;
  const found = STAMP_TOKEN.exec(source);
  if (found === null) {
    return null;
  }
  const seconds = Number(found[1]);
  if (!Number.isSafeInteger(seconds) || Math.abs(seconds) > STAMP_LIMIT) {
    return null;
  }
  return {
    node: { kind: "timestamp", seconds, style: (found[2] as StampStyle | undefined) ?? "f" },
    end: index + found[0].length,
  };
}

function matchToken(source: string, index: number, state: ParseState): Match | null {
  const { context } = state;
  if (source[index + 1] === "t") {
    return matchStamp(source, index);
  }
  if (source[index + 1] === "h") {
    return matchBracketed(source, index);
  }
  EMOJI_TOKEN.lastIndex = index;
  const emoji = EMOJI_TOKEN.exec(source);
  if (emoji !== null) {
    return {
      node: { kind: "emoji", id: emoji[3], name: emoji[2], animated: emoji[1] === "a" },
      end: index + emoji[0].length,
    };
  }
  USER_TOKEN.lastIndex = index;
  const user = USER_TOKEN.exec(source);
  if (user !== null) {
    const known = context.users.get(user[1]);
    if (known === undefined) {
      return null;
    }
    const self = context.selfId !== null && user[1] === context.selfId;
    state.mentionsSelf = state.mentionsSelf || self;
    return {
      node: {
        kind: "mention",
        target: "user",
        id: user[1],
        label: known.label,
        color: known.color,
        self,
      },
      end: index + user[0].length,
    };
  }
  ROLE_TOKEN.lastIndex = index;
  const role = ROLE_TOKEN.exec(source);
  if (role !== null) {
    const known = context.roles.get(role[1]);
    if (known === undefined) {
      return null;
    }
    const self = context.selfRoleIds.has(role[1]);
    state.mentionsSelf = state.mentionsSelf || self;
    return {
      node: {
        kind: "mention",
        target: "role",
        id: role[1],
        label: known.label,
        color: known.color,
        self,
      },
      end: index + role[0].length,
    };
  }
  CHANNEL_TOKEN.lastIndex = index;
  const channel = CHANNEL_TOKEN.exec(source);
  if (channel === null) {
    return null;
  }
  const name = context.channels.get(channel[1]);
  if (name === undefined) {
    return {
      node: { kind: "channel", id: channel[1], name: "salon inaccessible", hidden: true },
      end: index + channel[0].length,
    };
  }
  return { node: { kind: "channel", id: channel[1], name }, end: index + channel[0].length };
}

function matchBroadcast(source: string, index: number, state: ParseState): Match | null {
  if (!state.context.everyone || isWordCharacter(source[index - 1])) {
    return null;
  }
  BROADCAST.lastIndex = index;
  const found = BROADCAST.exec(source);
  if (found === null) {
    return null;
  }
  state.mentionsSelf = true;
  return {
    node: {
      kind: "mention",
      target: "everyone",
      id: null,
      label: found[1],
      color: null,
      self: true,
    },
    end: index + found[0].length,
  };
}

type UrlRun = { start: number; tail: number; closers: number; balance: number[] };

type Memo = { known: Map<number, number>; run: UrlRun | null };

function isSpace(character: string | undefined): boolean {
  return character !== undefined && SPACE.test(character);
}

function blank(source: string, start: number, end: number): boolean {
  for (let index = start; index < end; index += 1) {
    if (!isSpace(source[index])) {
      return false;
    }
  }
  return true;
}

function validSpan(source: string, start: number, close: number, delimiter: Delimiter): boolean {
  if (close <= start) {
    return false;
  }
  if (delimiter.kind !== "italic") {
    return !blank(source, start, close);
  }
  if (isSpace(source[start]) || isSpace(source[close - 1])) {
    return false;
  }
  if (delimiter.mark === "_") {
    return !isWordCharacter(source[start - 2]) && !isWordCharacter(source[close + 1]);
  }
  return true;
}

function trialParse(source: string, start: number, end: number, state: ParseState, depth: number): InlineNode[] {
  return parseInline(source.slice(start, end), { ...state, links: [], spoilers: 0 }, depth + 1);
}

function boldClose(source: string, start: number, state: ParseState, depth: number, memo: Memo, base: number): number {
  const key = start * 2 + depth - base;
  const known = memo.known.get(key);
  if (known !== undefined) {
    return known;
  }
  let close = source.indexOf("**", start);
  if (close !== -1 && source[close + 2] === "*" && source[close + 3] !== "*" && depth + 1 < MAX_DEPTH) {
    const trial = trialParse(source, start, close + 1, state, depth);
    close = trial[trial.length - 1]?.kind === "italic" ? close + 1 : close;
  }
  memo.known.set(key, close);
  return close;
}

function leavesStar(source: string, start: number, close: number, state: ParseState, depth: number): boolean {
  const first = trialParse(source, start, close, state, depth)[0];
  return first?.kind === "text" && first.text.startsWith("*");
}

function boldChain(source: string, from: number, state: ParseState, depth: number, memo: Memo): number {
  const walked: number[] = [];
  let found = -1;
  let at = from;
  for (;;) {
    const known = memo.known.get(-1 - at);
    if (known !== undefined) {
      found = known;
      break;
    }
    walked.push(at);
    if (!source.startsWith("**", at)) {
      found = at;
      break;
    }
    const close = boldClose(source, at + 2, state, depth + 1, memo, depth);
    const next = close === -1 || blank(source, at + 2, close) ? -1 : source.indexOf("*", close + 2);
    if (next === -1) {
      break;
    }
    at = next;
  }
  for (const position of walked) {
    memo.known.set(-1 - position, found);
  }
  return found;
}

function italicClose(source: string, start: number, state: ParseState, depth: number, memo: Memo): number {
  const naive = source.indexOf("*", start);
  if (naive === -1 || source[naive + 1] !== "*" || validSpan(source, start, naive, STAR_ITALIC)) {
    return naive;
  }
  const chained = boldChain(source, naive, state, depth, memo);
  return chained === -1 ? naive : chained;
}

function closingIndex(source: string, start: number, delimiter: Delimiter, state: ParseState, depth: number, memo: Memo): number {
  if (delimiter.mark === "**") {
    return boldClose(source, start, state, depth, memo, depth);
  }
  if (delimiter === STAR_ITALIC) {
    return italicClose(source, start, state, depth, memo);
  }
  return source.indexOf(delimiter.mark, start);
}

function wrapped(delimiter: Delimiter, source: string, start: number, close: number, state: ParseState, depth: number): Match {
  const children = parseInline(source.slice(start, close), state, depth + 1);
  const end = close + delimiter.mark.length;
  if (delimiter.kind === "spoiler") {
    state.spoilers += 1;
    return { node: { kind: "spoiler", id: state.spoilers, children }, end };
  }
  return { node: { kind: delimiter.kind, children }, end };
}

function italicOverBold(source: string, index: number, boldEnd: number, state: ParseState, depth: number, memo: Memo): Match | null {
  const start = index + 1;
  const close = italicClose(source, start, state, depth, memo);
  if (close === -1 || close + 1 <= boldEnd || !validSpan(source, start, close, STAR_ITALIC)) {
    return null;
  }
  return wrapped(STAR_ITALIC, source, start, close, state, depth);
}

function matchDelimiter(
  source: string,
  index: number,
  state: ParseState,
  depth: number,
  memo: Memo,
): Match | null {
  for (const delimiter of DELIMITERS) {
    if (!source.startsWith(delimiter.mark, index)) {
      continue;
    }
    const start = index + delimiter.mark.length;
    const close = closingIndex(source, start, delimiter, state, depth, memo);
    if (close === -1 || !validSpan(source, start, close, delimiter)) {
      continue;
    }
    if (delimiter.mark === "**" && source[start] === "*" && leavesStar(source, start, close, state, depth)) {
      const wider = italicOverBold(source, index, close + 2, state, depth, memo);
      if (wider !== null) {
        return wider;
      }
    }
    return wrapped(delimiter, source, start, close, state, depth);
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

function matchAt(source: string, index: number, state: ParseState, depth: number, memo: Memo): Match | null {
  const character = source[index];
  if (character === "`") {
    return matchCode(source, index);
  }
  if (character === "h") {
    return matchLink(source, index, state, memo);
  }
  if (character === "<") {
    return matchToken(source, index, state);
  }
  if (character === "[") {
    return matchMasked(source, index, state);
  }
  if (character === "@") {
    return matchBroadcast(source, index, state);
  }
  if (depth < MAX_DEPTH && "*_~|".includes(character)) {
    return matchDelimiter(source, index, state, depth, memo);
  }
  return null;
}

function parseInline(source: string, state: ParseState, depth: number): InlineNode[] {
  const nodes: InlineNode[] = [];
  const memo: Memo = { known: new Map(), run: null };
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
    const matched = matchAt(source, index, state, depth, memo);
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

function withoutOuterBreaks(text: string): string {
  let start = 0;
  let end = text.length;
  while (start < end && text[start] === "\n") {
    start += 1;
  }
  while (end > start && text[end - 1] === "\n") {
    end -= 1;
  }
  return text.slice(start, end);
}

function pushTextBlocks(text: string, state: ParseState, blocks: BlockNode[]): void {
  const lines = withoutOuterBreaks(text).split("\n");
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
    const heading = HEADING_LINE.exec(line);
    const subtext = heading === null ? SUBTEXT_LINE.exec(line) : null;
    if (heading !== null || subtext !== null) {
      flush();
      quote = false;
      blocks.push(
        heading !== null
          ? {
              kind: "heading",
              level: heading[1].length as 1 | 2 | 3,
              children: parseInline(heading[2], state, 0),
            }
          : { kind: "subtext", children: parseInline(subtext?.[1] ?? "", state, 0) },
      );
      continue;
    }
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
    emojiOnly: onlyEmojis(blocks),
  };
}

export function veiledExcerpt(content: string, hidden: boolean, limit: number): string {
  return hidden ? "Spoiler" : plainExcerpt(content, limit);
}

export function forwardPreview(
  content: string,
  veiled: boolean,
  forwarded: ForwardedMessage | null | undefined,
  max = 160,
  channels?: ReadonlyMap<Id, string>,
): string | null {
  if (content !== "" || veiled || forwarded === null || forwarded === undefined) {
    return null;
  }
  return forwarded.spoiler === true
    ? "Spoiler"
    : plainExcerpt(forwarded.content, max, { ...NO_LABELS, channel: (id) => channels?.get(id) ?? "salon inaccessible" });
}

export function veiledBlocks(content: string, hidden: boolean, channels = PLAIN_CONTEXT.channels): BlockNode[] {
  return hidden || content === "" ? [] : parseMessage(content, { ...PLAIN_CONTEXT, channels }).blocks;
}

function onlyEmojis(blocks: BlockNode[]): boolean {
  if (blocks.length !== 1 || blocks[0].kind !== "paragraph") {
    return false;
  }
  let total = 0;
  for (const node of blocks[0].children) {
    if (node.kind === "emoji") {
      total += 1;
    } else if (node.kind === "text" && PICTOGRAPHS.test(node.text)) {
      total += node.text.match(PICTOGRAPH)?.length ?? 0;
    } else if (node.kind !== "text" || node.text.trim() !== "") {
      return false;
    }
  }
  return total > 0 && total <= JUMBO_LIMIT;
}

function mapOutsideCode(content: string, transform: (segment: string) => string): string {
  let result = "";
  let cursor = 0;
  for (const span of content.matchAll(CODE_SPAN)) {
    const start = span.index ?? 0;
    result += transform(content.slice(cursor, start)) + span[0];
    cursor = start + span[0].length;
  }
  return result + transform(content.slice(cursor));
}

export function stampText(seconds: number, style: StampStyle): string {
  if (!Number.isSafeInteger(seconds) || Math.abs(seconds) > STAMP_LIMIT) {
    return `<t:${seconds}>`;
  }
  const date = new Date(seconds * 1000);
  if (style === "t" || style === "T") {
    return date.toLocaleTimeString(undefined, { hour: "2-digit", minute: "2-digit" });
  }
  if (style === "d" || style === "D") {
    return date.toLocaleDateString();
  }
  return date.toLocaleString(undefined, { dateStyle: "medium", timeStyle: "short" });
}

function readableSegment(segment: string, labels: TokenLabels): string {
  const dated = segment.replace(ANY_STAMP, (_token: string, seconds: string, style: string | undefined) =>
    stampText(Number(seconds), (style as StampStyle | undefined) ?? "f"),
  );
  const named = dated.replace(ANY_EMOJI, (_token: string, name: string) => `:${name}:`);
  return named.replace(ANY_TOKEN, (token: string, sigil: string, id: string) => {
    if (sigil === "#") {
      const channel = labels.channel(id);
      return channel === null ? token : `#${channel}`;
    }
    const name = sigil === "@" ? labels.user(id) : labels.role(id);
    return name === null ? token : `@${name}`;
  });
}

export function readableText(content: string, labels: TokenLabels): string {
  return mapOutsideCode(content, (segment) => readableSegment(segment, labels));
}

const PAIRED_MARKS = /(\*\*|__|~~)(?=\S)([^\n]*?\S)\1/g;

function unpaired(text: string): string {
  let flat = text;
  for (let pass = 0; pass < MAX_DEPTH; pass += 1) {
    const next = flat.replace(PAIRED_MARKS, "$2");
    if (next === flat) {
      break;
    }
    flat = next;
  }
  return flat;
}

export function stripMarkdown(text: string): string {
  return unpaired(text.replace(/\[([^\]\n]+)\]\(<?https?:\/\/[^)\s>]+>?\)/g, "$1"))
    .replace(/(^|[\s(«"'])\*(?=\S)([^*\n]*?\S)\*(?=$|[\s).,;:!?»"'])/g, "$1$2")
    .replace(/(^|[\s(«"'])_(?=\S)([^_\n]*?\S)_(?=$|[\s).,;:!?»"'])/g, "$1$2")
    .replace(/`([^`\n]+)`/g, "$1")
    .replace(/^(?:#{1,3}|-#|>{1,3})[ \t]+/gm, "");
}

const INVITE_ADDRESS =
  /(?:https?:\/\/[^\s/<>"'`|()[\]]+\/invite|rcord:\/\/invite)\/[A-Za-z0-9_%-]{1,64}\/?(?![A-Za-z0-9_%/-])(?:[?#][^\s<>()]*)?/gi;

export function plainExcerpt(content: string, limit = 120, labels: TokenLabels = NO_LABELS): string {
  const flattened = readableSegment(
    stripMarkdown(
      content
        .replace(/```[\s\S]*?```/g, " [code] ")
        .replace(/\|\|[\s\S]*?\|\|/g, " [spoiler] ")
        .replace(/rcord:\/\/activity\/\d{1,20}/g, "Invitation à une activité"),
    ).replace(INVITE_ADDRESS, "Invitation à un serveur"),
    labels,
  )
    .replace(/\s+/g, " ")
    .trim();
  const characters = Array.from(flattened);
  return characters.length > limit ? `${characters.slice(0, limit).join("")}…` : flattened;
}

export function filesExcerpt(files: readonly { filename: string; spoiler?: boolean; sensitive?: boolean }[]): string {
  if (files.length === 0) {
    return "";
  }
  if (files.length > 1) {
    return `📎 ${files.length} fichiers`;
  }
  const [file] = files;
  return `📎 ${file.spoiler === true ? "Spoiler" : file.sensitive === true ? "Média sensible" : file.filename}`;
}

function startsWithName(rest: string, name: string): boolean {
  if (name === "" || rest.length < name.length) {
    return false;
  }
  const head = rest.slice(0, name.length);
  const next = rest[name.length];
  return head.toLowerCase() === name.toLowerCase() && !isWordCharacter(next) && next !== "~";
}

function byLongestName<T extends { name: string }>(entries: T[]): T[] {
  return [...entries].sort((left, right) => right.name.length - left.name.length);
}

function namedMention(
  segment: string,
  index: number,
  roles: DirectoryRole[],
  users: ReadonlyMap<string, Id>,
): Replacement | null {
  const rest = segment.slice(index + 1);
  if (BROADCAST_NAMES.some((name) => startsWithName(rest, name))) {
    return null;
  }
  for (const role of roles) {
    if (startsWithName(rest, role.name)) {
      return { token: `<@&${role.id}>`, end: index + 1 + role.name.length };
    }
  }
  USERNAME_RUN.lastIndex = index + 1;
  const found = USERNAME_RUN.exec(segment);
  if (found === null) {
    return null;
  }
  let name = found[0];
  while (name.length >= 2) {
    const id = users.get(name.toLowerCase());
    if (id !== undefined) {
      return { token: `<@${id}>`, end: index + 1 + name.length };
    }
    const last = name[name.length - 1];
    if (last !== "." && last !== "-" && last !== "~") {
      return null;
    }
    name = name.slice(0, -1);
  }
  return null;
}

function namedChannel(
  segment: string,
  index: number,
  channels: DirectoryChannel[],
): Replacement | null {
  const rest = segment.slice(index + 1);
  for (const channel of channels) {
    if (startsWithName(rest, channel.name)) {
      return { token: `<#${channel.id}>`, end: index + 1 + channel.name.length };
    }
  }
  return null;
}

export function tokenizeMentions(text: string, directory: MentionDirectory): string {
  const roles = byLongestName(directory.roles);
  const channels = byLongestName(directory.channels);
  const users = new Map(directory.users.map((user) => [user.username.toLowerCase(), user.id]));
  if (roles.length === 0 && channels.length === 0 && users.size === 0) {
    return text;
  }
  const names = !MENTION_SHIELD.test(text);
  return mapOutsideCode(text, (segment) => {
    let output = "";
    let index = 0;
    while (index < segment.length) {
      const character = segment[index];
      const previous = segment[index - 1];
      const free = previous !== "\\" && !isWordCharacter(previous);
      const replaced =
        free && names && character === "@"
          ? namedMention(segment, index, roles, users)
          : free && character === "#"
            ? namedChannel(segment, index, channels)
            : null;
      if (replaced === null) {
        output += character;
        index += 1;
      } else {
        output += replaced.token;
        index = replaced.end;
      }
    }
    return output;
  });
}

export function tokenizeEmojis(text: string, resolve: (name: string) => string | null): string {
  return mapOutsideCode(text, (segment) =>
    segment.replace(SHORTCODE, (found: string, name: string | undefined) =>
      name === undefined ? found : (resolve(name) ?? found),
    ),
  );
}

export function mentionQuery(text: string, caret: number): MentionQuery | null {
  const floor = Math.max(caret - QUERY_LOOKBEHIND, 0);
  for (let index = caret - 1; index >= floor; index -= 1) {
    const character = text[index];
    if (character === "@" || character === "#") {
      const query = text.slice(index + 1, caret);
      if (isWordCharacter(text[index - 1]) || !QUERY_PATTERN.test(query)) {
        return null;
      }
      return { trigger: character, start: index, query };
    }
    if (/\s/.test(character)) {
      return null;
    }
  }
  return null;
}
