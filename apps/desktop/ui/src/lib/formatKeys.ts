export type FormatShortcut = "bold" | "italic" | "underline" | "strike" | "code" | "spoiler" | "codeblock" | "quote" | "link";

export type FormatPress = { key: string; code: string; ctrl: boolean; shift: boolean; alt: boolean };

export type FieldKind = "message" | "bio" | "inline" | "title";

export type FormatTarget = HTMLTextAreaElement | HTMLInputElement;

const PLAIN_KEYS: Readonly<Record<string, FormatShortcut>> = { b: "bold", i: "italic", u: "underline", e: "code", k: "link" };
const SHIFT_KEYS: Readonly<Record<string, FormatShortcut>> = { x: "strike", s: "spoiler", e: "codeblock", ".": "quote", ">": "quote" };
const KIND_SHORTCUTS: Readonly<Record<Exclude<FieldKind, "message">, readonly FormatShortcut[]>> = {
  bio: ["bold", "italic", "underline", "strike", "code"],
  inline: ["bold", "italic", "underline", "strike", "code", "spoiler", "link"],
  title: ["italic", "underline", "strike", "code", "spoiler", "link"],
};

export function selectionOf(field: FormatTarget): { start: number; end: number } {
  return { start: field.selectionStart ?? 0, end: field.selectionEnd ?? 0 };
}

export function formatShortcut(press: FormatPress, kind: FieldKind): FormatShortcut | null {
  if (!press.ctrl || press.alt) {
    return null;
  }
  const typed = press.key.length === 1 ? press.key.toLowerCase() : press.key;
  const key = press.shift && press.code === "Period" ? "." : typed;
  const found = (press.shift ? SHIFT_KEYS : PLAIN_KEYS)[key] ?? null;
  return found !== null && kind !== "message" && !KIND_SHORTCUTS[kind].includes(found) ? null : found;
}

export function literalPastePress(press: FormatPress): boolean {
  return press.ctrl && press.shift && !press.alt && (press.key.toLowerCase() === "v" || press.code === "KeyV");
}

export function shortcutText(keys: string, mac: boolean): string {
  return mac ? keys.replace("Ctrl+", "⌘").replace("Maj+", "⇧") : keys;
}
