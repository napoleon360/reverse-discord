import type { Action } from "svelte/action";
import { formatShortcut, literalPastePress, selectionOf } from "./formatKeys";
import type { FieldKind, FormatPress, FormatTarget } from "./formatKeys";

export type FormatFieldOptions = { bio?: boolean; inline?: boolean; title?: boolean } | undefined;

type HostModule = typeof import("./formatHost");

const URL_PASTE = /^\s*https:\/\/\S+\s*$/;
const LITERAL_WINDOW_MS = 1_500;

let hostLoad: Promise<HostModule> | null = null;
let hostReady: HostModule | null = null;

function host(): Promise<HostModule> {
  hostLoad ??= import("./formatHost")
    .then((loaded) => {
      hostReady = loaded;
      return loaded;
    })
    .catch((failure: unknown) => {
      hostLoad = null;
      throw failure;
    });
  return hostLoad;
}

function pressOf(event: KeyboardEvent): FormatPress {
  return { key: event.key, code: event.code, ctrl: event.ctrlKey || event.metaKey, shift: event.shiftKey, alt: event.altKey };
}

function kindOf(options: FormatFieldOptions): FieldKind {
  if (options?.bio === true) {
    return "bio";
  }
  if (options?.title === true) {
    return "title";
  }
  return options?.inline === true ? "inline" : "message";
}

export function previewMarkdown(field: HTMLTextAreaElement): void {
  field.focus({ preventScroll: true });
  void host()
    .then((loaded) => loaded.showPreview(field, "message"))
    .catch(() => undefined);
}

export const formatField: Action<FormatTarget, FormatFieldOptions> = (field, options) => {
  let kind = kindOf(options);
  const node: HTMLElement = field;
  let literalUntil = 0;
  let dragging = false;

  const selected = (): boolean => field.selectionStart !== field.selectionEnd;

  const refresh = (): void => {
    if (document.activeElement !== field || dragging) {
      return;
    }
    if (selected()) {
      void host()
        .then((loaded) => loaded.showBar(field, kind, false))
        .catch(() => undefined);
    } else {
      hostReady?.collapse(field);
    }
  };

  const onPointerDown = (): void => {
    dragging = true;
  };

  const onPointerEnd = (): void => {
    if (dragging) {
      dragging = false;
      refresh();
    }
  };

  const onKeyDown = (event: KeyboardEvent): void => {
    if (event.isComposing) {
      return;
    }
    if (event.key === "F10" && event.altKey) {
      event.preventDefault();
      event.stopPropagation();
      void host()
        .then((loaded) => loaded.showBar(field, kind, true))
        .catch(() => undefined);
      return;
    }
    if (event.key === "Escape" && hostReady?.barOpen(field) === true) {
      event.preventDefault();
      event.stopPropagation();
      hostReady.hideBar(field, true);
      return;
    }
    const press = pressOf(event);
    if (literalPastePress(press)) {
      literalUntil = Date.now() + LITERAL_WINDOW_MS;
      return;
    }
    const shortcut = selected() ? formatShortcut(press, kind) : null;
    if (shortcut === null) {
      return;
    }
    event.preventDefault();
    event.stopPropagation();
    void host()
      .then((loaded) => (shortcut === "link" ? loaded.openLink(field, kind) : loaded.toggle(field, shortcut, kind)))
      .catch(() => undefined);
  };

  const onPaste = (event: ClipboardEvent): void => {
    if (event.defaultPrevented || field.readOnly || field.disabled || kind === "bio") {
      return;
    }
    const text = event.clipboardData?.getData("text/plain") ?? "";
    if (text === "") {
      return;
    }
    const literal = Date.now() < literalUntil;
    literalUntil = 0;
    const { start, end } = selectionOf(field);
    if (literal) {
      event.preventDefault();
      void host()
        .then((loaded) => loaded.pasteLiteral(field, kind, text, start, end))
        .catch(() => undefined);
      return;
    }
    if (start !== end && URL_PASTE.test(text)) {
      event.preventDefault();
      void host()
        .then((loaded) => loaded.pasteLink(field, kind, text, start, end))
        .catch(() => undefined);
    }
  };

  const onBlur = (event: FocusEvent): void => {
    if (hostReady !== null && !hostReady.inBar(event.relatedTarget)) {
      hostReady.hideBar(field, false);
    }
  };

  node.addEventListener("keydown", onKeyDown);
  node.addEventListener("paste", onPaste);
  node.addEventListener("pointerdown", onPointerDown);
  node.addEventListener("keyup", refresh);
  node.addEventListener("select", refresh);
  node.addEventListener("blur", onBlur);
  document.addEventListener("pointerup", onPointerEnd);
  document.addEventListener("pointercancel", onPointerEnd);
  document.addEventListener("selectionchange", refresh);

  return {
    update(next: FormatFieldOptions) {
      kind = kindOf(next);
    },
    destroy() {
      node.removeEventListener("keydown", onKeyDown);
      node.removeEventListener("paste", onPaste);
      node.removeEventListener("pointerdown", onPointerDown);
      node.removeEventListener("keyup", refresh);
      node.removeEventListener("select", refresh);
      node.removeEventListener("blur", onBlur);
      document.removeEventListener("pointerup", onPointerEnd);
      document.removeEventListener("pointercancel", onPointerEnd);
      document.removeEventListener("selectionchange", refresh);
      hostReady?.hideBar(field, false);
    },
  };
};
