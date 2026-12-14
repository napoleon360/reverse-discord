import type { ParsedMessage } from "./markdown";

export type PlainReader = (content: string) => ParsedMessage;

export type InlineMark = "bold" | "italic" | "underline" | "strike" | "code" | "spoiler";

export type BlockMark = "codeblock" | "quote" | "heading1" | "heading2" | "heading3" | "subtext";

export type MarkId = InlineMark | BlockMark;

export type TextEdit = { from: number; to: number; insert: string; selectStart: number; selectEnd: number };

export type MarkInfo = { id: MarkId; label: string; icon: string; keys: string | null };

export const LINK_URL_MAX = 2048;

export const LINK_LABEL_MAX = 256;

export const MARK_INFO: Readonly<Record<MarkId, MarkInfo>> = {
  bold: { id: "bold", label: "Gras", icon: "B", keys: "Ctrl+B" },
  italic: { id: "italic", label: "Italique", icon: "I", keys: "Ctrl+I" },
  underline: { id: "underline", label: "Souligné", icon: "U", keys: "Ctrl+U" },
  strike: { id: "strike", label: "Barré", icon: "S", keys: "Ctrl+Maj+X" },
  code: { id: "code", label: "Code en ligne", icon: "</>", keys: "Ctrl+E" },
  spoiler: { id: "spoiler", label: "Spoiler", icon: "▒", keys: "Ctrl+Maj+S" },
  codeblock: { id: "codeblock", label: "Bloc de code", icon: "{ }", keys: "Ctrl+Maj+E" },
  quote: { id: "quote", label: "Citation", icon: "❝", keys: "Ctrl+Maj+." },
  heading1: { id: "heading1", label: "Grand titre H1", icon: "H1", keys: null },
  heading2: { id: "heading2", label: "Titre moyen H2", icon: "H2", keys: null },
  heading3: { id: "heading3", label: "Petit titre H3", icon: "H3", keys: null },
  subtext: { id: "subtext", label: "Sous-texte", icon: "-#", keys: null },
};

export const BIO_MARKS: readonly MarkId[] = ["bold", "italic", "underline", "strike", "code"];

export const TITLE_MARKS: readonly MarkId[] = ["italic", "underline", "strike", "code", "spoiler"];

export const INLINE_MARKS: readonly MarkId[] = ["bold", "italic", "underline", "strike", "code", "spoiler"];

const WRAPS: Readonly<Record<InlineMark, string>> = {
  bold: "**",
  italic: "*",
  underline: "__",
  strike: "~~",
  code: "`",
  spoiler: "||",
};

const LINE_PREFIX: Readonly<Partial<Record<BlockMark, string>>> = {
  quote: "> ",
  heading1: "# ",
  heading2: "## ",
  heading3: "### ",
  subtext: "-# ",
};

const HEADING_LIKE = /^(#{1,3} |-# )/;
const FENCE = "```";
const URL_SHAPE = /^https:\/\/[^\s()<>]+$/;

function isInline(mark: MarkId): mark is InlineMark {
  return mark in WRAPS;
}

function runBefore(value: string, index: number, char: string): number {
  let count = 0;
  while (index - count - 1 >= 0 && value[index - count - 1] === char) {
    count += 1;
  }
  return count;
}

function runAfter(value: string, index: number, char: string): number {
  let count = 0;
  while (index + count < value.length && value[index + count] === char) {
    count += 1;
  }
  return count;
}

function wraps(mark: InlineMark, run: number): number {
  if (mark === "bold") {
    return run >= 2 ? 2 : 0;
  }
  if (mark === "italic") {
    return run % 2 === 1 ? 1 : 0;
  }
  const size = WRAPS[mark].length;
  return run >= size ? size : 0;
}

function trimmed(value: string, start: number, end: number): [number, number] {
  let from = start;
  let to = end;
  while (from < to && /\s/.test(value[from])) {
    from += 1;
  }
  while (to > from && /\s/.test(value[to - 1])) {
    to -= 1;
  }
  return from === to ? [start, end] : [from, to];
}

function outerWrap(value: string, start: number, end: number, mark: InlineMark): number {
  const char = WRAPS[mark][0];
  const run = Math.min(runBefore(value, start, char), runAfter(value, end, char));
  if (mark === "italic" && run === 0) {
    const soft = Math.min(runBefore(value, start, "_"), runAfter(value, end, "_"));
    return soft % 2 === 1 ? -1 : 0;
  }
  return wraps(mark, run);
}

function innerWrap(selected: string, mark: InlineMark): number {
  const char = WRAPS[mark][0];
  const lead = runAfter(selected, 0, char);
  const tail = runBefore(selected, selected.length, char);
  const run = Math.min(lead, tail);
  const size = wraps(mark, run);
  return size > 0 && selected.length >= size * 2 + 1 ? size : 0;
}

export function inlineActive(value: string, start: number, end: number, mark: InlineMark): boolean {
  const [from, to] = trimmed(value, start, end);
  return outerWrap(value, from, to, mark) !== 0 || innerWrap(value.slice(from, to), mark) > 0;
}

function lineSpan(value: string, start: number, end: number): [number, number] {
  const from = value.lastIndexOf("\n", start - 1) + 1;
  const stop = end > start && value[end - 1] === "\n" ? end - 1 : end;
  const next = value.indexOf("\n", stop);
  return [from, next === -1 ? value.length : next];
}

function fenced(block: string): boolean {
  return block.startsWith(`${FENCE}`) && block.endsWith(FENCE) && block.length >= FENCE.length * 2 + 1 && block.includes("\n");
}

export function blockActive(value: string, start: number, end: number, mark: BlockMark): boolean {
  const [from, to] = lineSpan(value, start, end);
  const block = value.slice(from, to);
  if (mark === "codeblock") {
    return fenced(block);
  }
  const prefix = LINE_PREFIX[mark] ?? "";
  const lines = block.split("\n").filter((line) => line.trim() !== "");
  return lines.length > 0 && lines.every((line) => line.startsWith(prefix));
}

export function markActive(value: string, start: number, end: number, mark: MarkId): boolean {
  return isInline(mark) ? inlineActive(value, start, end, mark) : blockActive(value, start, end, mark);
}

function toggleInline(value: string, start: number, end: number, mark: InlineMark): TextEdit {
  const wrap = WRAPS[mark];
  if (start === end) {
    return { from: start, to: end, insert: wrap + wrap, selectStart: start + wrap.length, selectEnd: start + wrap.length };
  }
  const [from, to] = trimmed(value, start, end);
  const selected = value.slice(from, to);
  const outer = outerWrap(value, from, to, mark);
  if (outer !== 0) {
    const size = Math.abs(outer);
    return { from: from - size, to: to + size, insert: selected, selectStart: from - size, selectEnd: to - size };
  }
  const inner = innerWrap(selected, mark);
  if (inner > 0) {
    const kept = selected.slice(inner, selected.length - inner);
    return { from, to, insert: kept, selectStart: from, selectEnd: from + kept.length };
  }
  return {
    from,
    to,
    insert: wrap + selected + wrap,
    selectStart: from + wrap.length,
    selectEnd: to + wrap.length,
  };
}

function toggleFence(value: string, start: number, end: number): TextEdit {
  const [from, to] = lineSpan(value, start, end);
  const block = value.slice(from, to);
  if (fenced(block)) {
    const opening = block.indexOf("\n");
    const inner = block.slice(opening + 1, block.length - FENCE.length).replace(/\n$/, "");
    return { from, to, insert: inner, selectStart: from, selectEnd: from + inner.length };
  }
  const insert = `${FENCE}\n${block}\n${FENCE}`;
  return { from, to, insert, selectStart: from + FENCE.length + 1, selectEnd: from + FENCE.length + 1 + block.length };
}

function togglePrefix(value: string, start: number, end: number, mark: BlockMark): TextEdit {
  const prefix = LINE_PREFIX[mark] ?? "";
  const [from, to] = lineSpan(value, start, end);
  const lines = value.slice(from, to).split("\n");
  const active = blockActive(value, start, end, mark);
  const changed = lines.map((line) => {
    if (line.trim() === "" && lines.length > 1) {
      return line;
    }
    if (active) {
      return line.startsWith(prefix) ? line.slice(prefix.length) : line;
    }
    const bare = mark === "quote" ? line : line.replace(HEADING_LIKE, "");
    return prefix + bare;
  });
  const insert = changed.join("\n");
  return { from, to, insert, selectStart: from, selectEnd: from + insert.length };
}

export function toggleMark(value: string, start: number, end: number, mark: MarkId): TextEdit {
  if (isInline(mark)) {
    return toggleInline(value, start, end, mark);
  }
  return mark === "codeblock" ? toggleFence(value, start, end) : togglePrefix(value, start, end, mark);
}

export function cleanLinkUrl(raw: string): string | null {
  const url = raw.trim();
  if (url.length === 0 || url.length > LINK_URL_MAX || !URL_SHAPE.test(url)) {
    return null;
  }
  try {
    const parsed = new URL(url);
    return parsed.protocol === "https:" && parsed.hostname !== "" ? url : null;
  } catch {
    return null;
  }
}

export function cleanLinkLabel(raw: string): string | null {
  const label = raw.replace(/\s+/g, " ").trim();
  if (label.length === 0 || label.length > LINK_LABEL_MAX || /[[\]]/.test(label)) {
    return null;
  }
  return label;
}

export function linkEdit(start: number, end: number, label: string, url: string): TextEdit | null {
  const text = cleanLinkLabel(label);
  const href = cleanLinkUrl(url);
  if (text === null || href === null) {
    return null;
  }
  const insert = `[${text}](${href})`;
  return { from: start, to: end, insert, selectStart: start + insert.length, selectEnd: start + insert.length };
}

export function pastedLink(value: string, start: number, end: number, pasted: string): TextEdit | null {
  if (start === end || cleanLinkUrl(pasted) === null) {
    return null;
  }
  const selected = value.slice(start, end);
  if (cleanLinkUrl(selected) !== null || selected.includes("\n")) {
    return null;
  }
  return linkEdit(start, end, selected, pasted);
}

const INLINE_SPECIALS = /([\\*_~|`[\]<])/g;
const LINE_SPECIALS = /^(\s*)(>|#|-#)/gm;
const MENTION_OPENING = /\\<@/g;
const OPEN_AT = /(?<!\\)((?:\\\\)*)@/g;
const LITERAL_URL = /https?:\/\/[^\s<>"'`|]+/g;
const WORD_CHARACTER = /^[\p{L}\p{N}_]$/u;

function escapePlain(part: string): string {
  return part.replace(INLINE_SPECIALS, "\\$1").replace(MENTION_OPENING, "<\\@").replace(OPEN_AT, "$1\\@");
}

function literalAddress(before: string, address: string, read: PlainReader): string {
  const previous = before[before.length - 1];
  if (previous !== undefined && WORD_CHARACTER.test(previous)) {
    return escapePlain(address);
  }
  const first = read(address).blocks[0];
  const node = first === undefined || first.kind === "codeblock" ? undefined : first.children[0];
  if (node === undefined || node.kind !== "link" || node.masked === true || !address.startsWith(node.text)) {
    return escapePlain(address);
  }
  return node.text + escapePlain(address.slice(node.text.length));
}

export function literalText(pasted: string, read: PlainReader): string {
  const text = pasted.replace(/\r\n?/g, "\n");
  let out = "";
  let cursor = 0;
  for (const found of text.matchAll(LITERAL_URL)) {
    const index = found.index ?? 0;
    out += escapePlain(text.slice(cursor, index));
    out += literalAddress(out, found[0], read);
    cursor = index + found[0].length;
  }
  out += escapePlain(text.slice(cursor));
  return out.replace(LINE_SPECIALS, "$1\\$2");
}

export function literalEdit(start: number, end: number, pasted: string, read: PlainReader): TextEdit {
  const insert = literalText(pasted, read);
  return { from: start, to: end, insert, selectStart: start + insert.length, selectEnd: start + insert.length };
}
