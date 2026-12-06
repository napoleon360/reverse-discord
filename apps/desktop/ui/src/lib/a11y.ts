import type { ActionReturn } from "svelte/action";
import { holds } from "./portal";

export type FocusTrapOptions = {
  active?: boolean;
  initial?: () => HTMLElement | null;
  restore?: () => HTMLElement | null;
  extra?: () => HTMLElement[];
};

const FOCUSABLE = [
  "a[href]",
  "area[href]",
  "button:not([disabled])",
  "input:not([disabled]):not([type='hidden'])",
  "select:not([disabled])",
  "textarea:not([disabled])",
  "summary",
  "audio[controls]",
  "video[controls]",
  "iframe",
  "[contenteditable]:not([contenteditable='false'])",
  "[tabindex]",
].join(",");

const stack: HTMLElement[] = [];

export function trapDepth(): number {
  return stack.length;
}

function visible(element: HTMLElement): boolean {
  if (element.getClientRects().length === 0) {
    return false;
  }
  return getComputedStyle(element).visibility !== "hidden";
}

export function focusableWithin(root: HTMLElement): HTMLElement[] {
  return [...root.querySelectorAll<HTMLElement>(FOCUSABLE)].filter(
    (element) => element.tabIndex >= 0 && element.closest("[inert]") === null && visible(element),
  );
}

function byDocumentOrder(left: HTMLElement, right: HTMLElement): number {
  if (left === right) {
    return 0;
  }
  return left.compareDocumentPosition(right) & Node.DOCUMENT_POSITION_FOLLOWING ? -1 : 1;
}

function containersOf(node: HTMLElement, options: FocusTrapOptions): HTMLElement[] {
  const extra = options.extra?.() ?? [];
  return [node, ...extra.filter((element) => element.isConnected && element !== node)];
}

function focusableIn(containers: HTMLElement[]): HTMLElement[] {
  return containers.flatMap((container) => focusableWithin(container)).sort(byDocumentOrder);
}

function inside(containers: HTMLElement[], target: Element | null): boolean {
  return target !== null && containers.some((container) => holds(container, target));
}

export function focusTrap(node: HTMLElement, initialOptions: FocusTrapOptions = {}): ActionReturn<FocusTrapOptions> {
  let options = initialOptions;
  let active = false;
  let origin: HTMLElement | null = null;

  function onKeydown(event: KeyboardEvent): void {
    if (event.key !== "Tab" || stack[stack.length - 1] !== node) {
      return;
    }
    const containers = containersOf(node, options);
    const items = focusableIn(containers);
    if (items.length === 0) {
      event.preventDefault();
      node.focus();
      return;
    }
    const first = items[0];
    const last = items[items.length - 1];
    const current = document.activeElement;
    if (event.shiftKey) {
      if (current === first || !inside(containers, current)) {
        event.preventDefault();
        last.focus();
      }
    } else if (current === last || !inside(containers, current)) {
      event.preventDefault();
      first.focus();
    }
  }

  function placeInitialFocus(): void {
    if (!active) {
      return;
    }
    const containers = containersOf(node, options);
    if (inside(containers, document.activeElement)) {
      return;
    }
    const target = options.initial?.() ?? focusableIn(containers)[0] ?? null;
    if (target !== null) {
      target.focus();
      return;
    }
    if (!node.hasAttribute("tabindex")) {
      node.setAttribute("tabindex", "-1");
    }
    node.focus();
  }

  function activate(): void {
    if (active) {
      return;
    }
    active = true;
    const focused = document.activeElement;
    origin = options.restore?.() ?? (focused instanceof HTMLElement && focused !== document.body ? focused : null);
    stack.push(node);
    document.addEventListener("keydown", onKeydown);
    queueMicrotask(placeInitialFocus);
  }

  function deactivate(): void {
    if (!active) {
      return;
    }
    active = false;
    document.removeEventListener("keydown", onKeydown);
    const index = stack.lastIndexOf(node);
    if (index >= 0) {
      stack.splice(index, 1);
    }
    const focused = document.activeElement;
    const stranded = focused === null || focused === document.body || inside(containersOf(node, options), focused);
    const target = origin;
    origin = null;
    if (stranded && target !== null && target.isConnected) {
      target.focus();
    }
  }

  if (options.active ?? true) {
    activate();
  }

  return {
    update(next: FocusTrapOptions) {
      options = next;
      if (next.active ?? true) {
        activate();
      } else {
        deactivate();
      }
    },
    destroy() {
      deactivate();
    },
  };
}

export function scrollFocus(node: HTMLElement, label: string): ActionReturn<string> {
  let name = label;
  const sync = (): void => {
    if (node.scrollHeight > node.clientHeight + 1) {
      node.tabIndex = 0;
      node.setAttribute("role", "region");
      node.setAttribute("aria-label", name);
    } else {
      node.removeAttribute("tabindex");
      node.removeAttribute("role");
      node.removeAttribute("aria-label");
    }
  };
  const observer = new ResizeObserver(sync);
  observer.observe(node);
  for (const child of node.children) {
    observer.observe(child);
  }
  sync();
  return {
    update(next: string) {
      name = next;
      sync();
    },
    destroy() {
      observer.disconnect();
    },
  };
}
