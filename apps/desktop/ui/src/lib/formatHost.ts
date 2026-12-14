import { mount, unmount } from "svelte";
import FormatBar from "../components/FormatBar.svelte";
import { escapeLayer } from "./escapeStack";
import { portal } from "./portal";
import { selectionOf } from "./formatKeys";
import type { FieldKind, FormatTarget } from "./formatKeys";
import { literalEdit, pastedLink, toggleMark } from "./formatMarks";
import { PLAIN_CONTEXT, parseMessage } from "./markdown";
import type { MarkId, TextEdit } from "./formatMarks";

type BarControl = {
  focusFirst: () => void;
  openLink: () => void;
  openPreview: () => void;
  previewing: () => boolean;
  escape: () => void;
  warn: (text: string) => void;
};

type Release = { destroy?: () => void };

type Shown = {
  field: FormatTarget;
  kind: FieldKind;
  container: HTMLElement;
  instance: ReturnType<typeof mount>;
  control: BarControl | null;
  layers: Release[];
};

type Dismissed = { field: FormatTarget; start: number; end: number; value: string };

let shown: Shown | null = null;
let dismissed: Dismissed | null = null;

function controlOf(instance: Record<string, unknown>): BarControl | null {
  const { focusFirst, openLink, openPreview, previewing, escape, warn } = instance;
  if (
    typeof focusFirst !== "function" ||
    typeof openLink !== "function" ||
    typeof openPreview !== "function" ||
    typeof previewing !== "function" ||
    typeof escape !== "function" ||
    typeof warn !== "function"
  ) {
    return null;
  }
  return {
    focusFirst: () => focusFirst(),
    openLink: () => openLink(),
    openPreview: () => openPreview(),
    previewing: () => previewing() === true,
    escape: () => escape(),
    warn: (text: string) => warn(text),
  };
}

export function overLimitText(field: FormatTarget): string {
  return `Cette mise en forme dépasserait la limite de ${field.maxLength.toLocaleString("fr-FR")} caractères du champ : raccourcissez le texte d'abord.`;
}

function fits(field: FormatTarget, edit: TextEdit): boolean {
  const limit = field.maxLength;
  return limit < 0 || field.value.length - (edit.to - edit.from) + edit.insert.length <= limit;
}

export function applyEdit(field: FormatTarget, edit: TextEdit): boolean {
  if (!fits(field, edit)) {
    return false;
  }
  if (document.activeElement !== field) {
    field.focus({ preventScroll: true });
  }
  field.setSelectionRange(edit.from, edit.to);
  const done =
    edit.insert === "" ? document.execCommand("delete") : document.execCommand("insertText", false, edit.insert);
  if (!done) {
    field.setRangeText(edit.insert, edit.from, edit.to, "end");
    field.dispatchEvent(new Event("input", { bubbles: true }));
  }
  field.setSelectionRange(edit.selectStart, edit.selectEnd);
  return true;
}

export function hideBar(field: FormatTarget | undefined, dismiss: boolean): void {
  if (shown === null || (field !== undefined && shown.field !== field)) {
    return;
  }
  const leaving = shown;
  shown = null;
  dismissed = dismiss ? { field: leaving.field, ...selectionOf(leaving.field), value: leaving.field.value } : null;
  for (const layer of leaving.layers) {
    layer.destroy?.();
  }
  void unmount(leaving.instance);
}

function stillDismissed(field: FormatTarget): boolean {
  const { start, end } = selectionOf(field);
  return (
    dismissed !== null &&
    dismissed.field === field &&
    dismissed.start === start &&
    dismissed.end === end &&
    dismissed.value === field.value
  );
}

export function showBar(field: FormatTarget, kind: FieldKind, focus: boolean): void {
  if (!focus && stillDismissed(field)) {
    return;
  }
  dismissed = null;
  if (shown !== null && (shown.field !== field || shown.kind !== kind)) {
    hideBar(undefined, false);
  }
  if (shown === null) {
    const container = document.createElement("div");
    container.className = "format-bar-host";
    const placed = portal(container, () => field);
    const instance = mount(FormatBar, {
      target: container,
      props: { field, kind, onclose: (dismiss: boolean) => hideBar(field, dismiss) },
    });
    const control = controlOf(instance);
    const escaping = escapeLayer(container, () => control?.escape());
    shown = { field, kind, container, instance, control, layers: [escaping, placed] };
  }
  if (focus) {
    shown.control?.focusFirst();
  }
}

export function collapse(field: FormatTarget): void {
  if (shown?.field === field && shown.control?.previewing() !== true) {
    hideBar(field, false);
  }
}

export function showPreview(field: FormatTarget, kind: FieldKind): void {
  dismissed = null;
  showBar(field, kind, false);
  shown?.control?.openPreview();
}

export function barOpen(field: FormatTarget): boolean {
  return shown?.field === field;
}

export function inBar(node: EventTarget | null): boolean {
  return shown !== null && node instanceof Node && shown.container.contains(node);
}

function refuse(field: FormatTarget, kind: FieldKind): void {
  showBar(field, kind, false);
  shown?.control?.warn(overLimitText(field));
}

export function toggle(field: FormatTarget, mark: MarkId, kind: FieldKind): void {
  const { start, end } = selectionOf(field);
  if (!applyEdit(field, toggleMark(field.value, start, end, mark))) {
    refuse(field, kind);
  }
}

export function openLink(field: FormatTarget, kind: FieldKind): void {
  if (kind === "bio") {
    return;
  }
  showBar(field, kind, false);
  shown?.control?.openLink();
}

export function pasteLink(field: FormatTarget, kind: FieldKind, text: string, start: number, end: number): void {
  const edit =
    pastedLink(field.value, start, end, text) ??
    ({ from: start, to: end, insert: text, selectStart: start + text.length, selectEnd: start + text.length } satisfies TextEdit);
  if (!applyEdit(field, edit)) {
    refuse(field, kind);
    return;
  }
  hideBar(field, false);
}

export function pasteLiteral(field: FormatTarget, kind: FieldKind, text: string, start: number, end: number): void {
  if (!applyEdit(field, literalEdit(start, end, text, (content) => parseMessage(content, PLAIN_CONTEXT)))) {
    refuse(field, kind);
    return;
  }
  hideBar(field, false);
}
